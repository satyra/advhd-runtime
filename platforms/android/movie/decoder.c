#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "libavcodec/avcodec.h"
#include "libavformat/avformat.h"
#include "libswresample/swresample.h"
#include "libswscale/swscale.h"

enum { VIDEO = 0, AUDIO = 1 };

typedef struct MovieDecoder {
    AVFormatContext *format;
    AVCodecContext *codec[2];
    int stream[2];
    AVPacket *packet;
    AVFrame *frame;
    SwsContext *scale;
    SwrContext *resample;
    int decoding;
    int drain_index;
    int eof;
    int64_t audio_frames;
} MovieDecoder;

void advhd_movie_close(MovieDecoder *movie) {
    if (!movie) return;
    swr_free(&movie->resample);
    sws_freeContext(movie->scale);
    av_frame_free(&movie->frame);
    av_packet_free(&movie->packet);
    for (int i = 0; i < 2; i++) avcodec_free_context(&movie->codec[i]);
    avformat_close_input(&movie->format);
    free(movie);
}

int advhd_movie_open(const char *path, MovieDecoder **out, int info[4]) {
    MovieDecoder *movie = calloc(1, sizeof(*movie));
    if (!movie) return AVERROR(ENOMEM);
    movie->decoding = -1;
    int result = avformat_open_input(&movie->format, path, NULL, NULL);
    if (result < 0) goto failure;
    result = avformat_find_stream_info(movie->format, NULL);
    if (result < 0) goto failure;

    for (int i = 0; i < 2; i++) {
        const AVCodec *codec = NULL;
        enum AVMediaType type = i == VIDEO ? AVMEDIA_TYPE_VIDEO : AVMEDIA_TYPE_AUDIO;
        result = av_find_best_stream(movie->format, type, -1, -1, &codec, 0);
        if (result < 0) goto failure;
        movie->stream[i] = result;
        movie->codec[i] = avcodec_alloc_context3(codec);
        if (!movie->codec[i]) {
            result = AVERROR(ENOMEM);
            goto failure;
        }
        result = avcodec_parameters_to_context(movie->codec[i],
            movie->format->streams[movie->stream[i]]->codecpar);
        if (result < 0) goto failure;
        result = avcodec_open2(movie->codec[i], codec, NULL);
        if (result < 0) goto failure;
    }

    AVCodecContext *video = movie->codec[VIDEO];
    AVCodecContext *audio = movie->codec[AUDIO];
    if (video->width != 1280 || video->height != 720 ||
        audio->sample_rate != 48000 || audio->ch_layout.nb_channels != 2) {
        result = AVERROR(ENOSYS);
        goto failure;
    }
    movie->scale = sws_getContext(video->width, video->height, video->pix_fmt,
        video->width, video->height, AV_PIX_FMT_RGBA, SWS_BILINEAR, NULL, NULL, NULL);
    movie->frame = av_frame_alloc();
    movie->packet = av_packet_alloc();
    if (!movie->scale || !movie->frame || !movie->packet) {
        result = AVERROR(ENOMEM);
        goto failure;
    }
    AVChannelLayout stereo = AV_CHANNEL_LAYOUT_STEREO;
    result = swr_alloc_set_opts2(&movie->resample, &stereo, AV_SAMPLE_FMT_S16,
        audio->sample_rate, &audio->ch_layout, audio->sample_fmt, audio->sample_rate, 0, NULL);
    if (result < 0) goto failure;
    result = swr_init(movie->resample);
    if (result < 0) goto failure;
    info[0] = video->width;
    info[1] = video->height;
    info[2] = audio->sample_rate;
    info[3] = audio->ch_layout.nb_channels;
    *out = movie;
    return 0;

failure:
    advhd_movie_close(movie);
    return result;
}

static int emit_frame(MovieDecoder *movie, uint8_t *rgba, size_t rgba_size,
        uint8_t *pcm, size_t pcm_size, int64_t output[2]) {
    AVFrame *frame = movie->frame;
    int i = movie->decoding;
    int result;
    if (i == VIDEO) {
        const int stride = movie->codec[VIDEO]->width * 4;
        const int height = movie->codec[VIDEO]->height;
        if (rgba_size < (size_t)stride * height) return AVERROR(ENOSPC);
        if (frame->width != stride / 4 || frame->height != height ||
            frame->format != movie->codec[VIDEO]->pix_fmt) return AVERROR_INVALIDDATA;
        // sws_scale copies four plane entries even for packed RGBA.
        uint8_t *data[4] = {rgba};
        const int strides[4] = {stride};
        result = sws_scale(movie->scale, (const uint8_t * const *)frame->data,
            frame->linesize, 0, height, data, strides);
        if (result < 0) return result;
        if (frame->best_effort_timestamp == AV_NOPTS_VALUE) return AVERROR_INVALIDDATA;
        output[0] = av_rescale_q(frame->best_effort_timestamp,
            movie->format->streams[movie->stream[VIDEO]]->time_base, AV_TIME_BASE_Q);
        output[1] = stride * height;
        return VIDEO + 1;
    }

    const int bytes_per_frame = 2 * sizeof(int16_t);
    const int capacity = (int)(pcm_size / bytes_per_frame);
    if (swr_get_out_samples(movie->resample, frame->nb_samples) > capacity) return AVERROR(ENOSPC);
    result = swr_convert(movie->resample, &pcm, capacity,
        (const uint8_t **)frame->extended_data, frame->nb_samples);
    if (result < 0) return result;
    output[0] = av_rescale_q(movie->audio_frames,
        (AVRational){1, movie->codec[AUDIO]->sample_rate}, AV_TIME_BASE_Q);
    output[1] = result * bytes_per_frame;
    movie->audio_frames += result;
    return AUDIO + 1;
}

// Returns 1 for RGBA, 2 for PCM, zero on real EOF, or a negative AVERROR.
int advhd_movie_next(MovieDecoder *movie, uint8_t *rgba, size_t rgba_size,
        uint8_t *pcm, size_t pcm_size, int64_t output[2]) {
    for (;;) {
        if (movie->decoding >= 0) {
            int result = avcodec_receive_frame(movie->codec[movie->decoding], movie->frame);
            if (result >= 0) {
                result = emit_frame(movie, rgba, rgba_size, pcm, pcm_size, output);
                av_frame_unref(movie->frame);
                return result;
            }
            if (result != AVERROR(EAGAIN) && result != AVERROR_EOF) return result;
            movie->decoding = -1;
        }

        if (movie->eof) {
            if (movie->drain_index == 2) return 0;
            movie->decoding = movie->drain_index++;
            int result = avcodec_send_packet(movie->codec[movie->decoding], NULL);
            if (result < 0) return result;
            continue;
        }

        int result = av_read_frame(movie->format, movie->packet);
        if (result == AVERROR_EOF) {
            movie->eof = 1;
            continue;
        }
        if (result < 0) return result;
        for (int i = 0; i < 2; i++) {
            if (movie->packet->stream_index == movie->stream[i]) {
                movie->decoding = i;
                result = avcodec_send_packet(movie->codec[i], movie->packet);
                break;
            }
        }
        av_packet_unref(movie->packet);
        if (result < 0) return result;
    }
}

#include <jni.h>

JNIEXPORT jlong JNICALL Java_org_advhd_probe_MoviePlayback_open(
        JNIEnv *env, jobject instance, jstring path) {
    (void)instance;
    const char *filename = (*env)->GetStringUTFChars(env, path, NULL);
    if (!filename) return AVERROR(ENOMEM);
    MovieDecoder *movie = NULL;
    int info[4];
    int result = advhd_movie_open(filename, &movie, info);
    (*env)->ReleaseStringUTFChars(env, path, filename);
    return result < 0 ? result : (jlong)(intptr_t)movie;
}

JNIEXPORT jint JNICALL Java_org_advhd_probe_MoviePlayback_next(
        JNIEnv *env, jobject instance, jlong handle, jobject rgba, jobject pcm, jlongArray info) {
    (void)instance;
    uint8_t *video = (*env)->GetDirectBufferAddress(env, rgba);
    uint8_t *audio = (*env)->GetDirectBufferAddress(env, pcm);
    if (!video || !audio) return AVERROR(EINVAL);
    int64_t output[2];
    int result = advhd_movie_next((MovieDecoder *)(intptr_t)handle, video,
        (*env)->GetDirectBufferCapacity(env, rgba), audio,
        (*env)->GetDirectBufferCapacity(env, pcm), output);
    if (result > 0) {
        jlong values[] = {output[0], output[1]};
        (*env)->SetLongArrayRegion(env, info, 0, 2, values);
    }
    return result;
}

JNIEXPORT void JNICALL Java_org_advhd_probe_MoviePlayback_close(
        JNIEnv *env, jobject instance, jlong handle) {
    (void)env;
    (void)instance;
    advhd_movie_close((MovieDecoder *)(intptr_t)handle);
}
