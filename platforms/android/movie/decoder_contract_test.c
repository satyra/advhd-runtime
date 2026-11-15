/* Exercise the production converter against FFmpeg 8's four-slot copy.
 * Windows host, with the LLVM MinGW ASan runtime on PATH:
 * clang -std=c11 -O1 -g -fno-inline -fsanitize=address -DJNIEXPORT= \
 *   -Wall -Wextra -Werror -Wno-unused-function -I<FFmpeg source> \
 *   -I<JDK include> -I<JDK include/win32> decoder_contract_test.c -o decoder_contract_test.exe
 * No media or FFmpeg libraries are needed.
 */
#include <assert.h>
#include <stddef.h>
#include <stdint.h>
#include <jni.h>

/* Keep the unused entry points out of this isolated converter test. */
typedef struct MovieDecoder MovieDecoder;
static void advhd_movie_close(MovieDecoder *movie);
static int advhd_movie_open(const char *path, MovieDecoder **out, int info[4]);
static int advhd_movie_next(MovieDecoder *movie, uint8_t *rgba, size_t rgba_size,
    uint8_t *pcm, size_t pcm_size, int64_t output[2]);
static jlong JNICALL Java_org_advhd_probe_MoviePlayback_open(JNIEnv *env, jobject instance,
    jstring path);
static jint JNICALL Java_org_advhd_probe_MoviePlayback_next(JNIEnv *env, jobject instance,
    jlong handle, jobject rgba, jobject pcm, jlongArray info);
static void JNICALL Java_org_advhd_probe_MoviePlayback_close(JNIEnv *env, jobject instance,
    jlong handle);

#include "decoder.c"

int sws_scale(SwsContext *context, const uint8_t *const src[], const int src_stride[],
        int y, int height, uint8_t *const dst[], const int dst_stride[]) {
    (void)context;
    (void)src;
    (void)src_stride;
    assert(y == 0);
    uint8_t *planes[4];
    int strides[4];
    memcpy(planes, dst, sizeof(planes));
    memcpy(strides, dst_stride, sizeof(strides));
    assert(strides[0] == 1280 * 4);
    for (int i = 1; i < 4; i++) {
        assert(planes[i] == NULL);
        assert(strides[i] == 0);
    }
    planes[0][0] = 42;
    return height;
}

int swr_get_out_samples(SwrContext *context, int samples) {
    (void)context;
    (void)samples;
    abort();
}

int swr_convert(SwrContext *context, uint8_t *const *out, int out_count,
        const uint8_t *const *in, int in_count) {
    (void)context;
    (void)out;
    (void)out_count;
    (void)in;
    (void)in_count;
    abort();
}

int64_t av_rescale_q(int64_t value, AVRational input, AVRational output) {
    assert(input.num == output.num && input.den == output.den);
    return value;
}

int main(void) {
    AVFrame frame = {.width = 1280, .height = 720, .format = AV_PIX_FMT_YUV420P,
        .best_effort_timestamp = 1000};
    AVCodecContext codec = {.width = 1280, .height = 720, .pix_fmt = AV_PIX_FMT_YUV420P};
    AVStream stream = {.time_base = AV_TIME_BASE_Q};
    AVStream *streams[] = {&stream};
    AVFormatContext format = {.streams = streams};
    MovieDecoder movie = {.format = &format, .codec = {&codec}, .frame = &frame,
        .decoding = VIDEO};
    static uint8_t rgba[1280 * 720 * 4];
    int64_t output[2];
    assert(emit_frame(&movie, rgba, sizeof(rgba), NULL, 0, output) == VIDEO + 1);
    assert(rgba[0] == 42 && output[0] == 1000 && output[1] == sizeof(rgba));
    return 0;
}
