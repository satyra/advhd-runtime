/* Decode through the production movie library, independent of playback pacing.
 * Usage: decoder_eof_test input_movie final_rgba_output
 * Link against libadvhd_movie and its FFmpeg libraries for the tested ABI.
 */
#include <assert.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct MovieDecoder MovieDecoder;
int advhd_movie_open(const char *path, MovieDecoder **out, int info[4]);
int advhd_movie_next(MovieDecoder *movie, uint8_t *rgba, size_t rgba_size,
    uint8_t *pcm, size_t pcm_size, int64_t output[2]);
void advhd_movie_close(MovieDecoder *movie);

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    MovieDecoder *movie = NULL;
    int info[4];
    int result = advhd_movie_open(argv[1], &movie, info);
    if (result < 0) { fprintf(stderr, "open: %d\n", result); return 1; }
    size_t video_size = (size_t)info[0] * (size_t)info[1] * 4;
    size_t audio_size = (size_t)info[2] * (size_t)info[3] * 2;
    uint8_t *video = malloc(video_size), *audio = malloc(audio_size);
    assert(video && audio);
    int frames = 0, packets = 0;
    int64_t audio_bytes = 0, video_pts = -1, audio_pts = -1, output[2];
    while ((result = advhd_movie_next(movie, video, video_size, audio, audio_size, output)) > 0) {
        if (result == 1) {
            assert(output[1] == (int64_t)video_size && output[0] >= video_pts);
            video_pts = output[0];
            frames++;
        } else {
            assert(result == 2 && output[1] >= 0 && output[1] <= (int64_t)audio_size);
            assert(output[0] >= audio_pts && output[1] % (info[3] * 2) == 0);
            audio_pts = output[0];
            audio_bytes += output[1];
            packets++;
        }
    }
    advhd_movie_close(movie);
    if (result < 0) { fprintf(stderr, "decode: %d\n", result); free(video); free(audio); return 1; }
    assert(frames > 0 && packets > 0);
    FILE *file = fopen(argv[2], "wb");
    assert(file && fwrite(video, 1, video_size, file) == video_size && fclose(file) == 0);
    printf("{\"video_frames\":%d,\"pcm_frames\":%" PRId64
        ",\"audio_packets\":%d,\"last_video_us\":%" PRId64
        ",\"last_audio_us\":%" PRId64 ",\"natural_decoder_eof\":true}\n",
        frames, audio_bytes / (info[3] * 2), packets, video_pts, audio_pts);
    free(video);
    free(audio);
    return 0;
}
