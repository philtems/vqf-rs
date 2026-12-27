/*
 * twinvq_demo.c - small C API smoke test.
 *
 * Build (MinGW):
 *   gcc twinvq_demo.c -I../include -L../lib -ltwinvq -o twinvq_demo.exe
 *
 * The DLL must be next to the executable (or on PATH).
 */

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "twinvq.h"

#ifndef M_PI
#define M_PI 3.14159265358979323846
#endif

static void on_encode_progress(void *user, const TwinVqEncodeProgress *progress)
{
    (void)user;
    printf("\rEncoder: %5.1f%%", progress->fraction * 100.0);
    fflush(stdout);
}

static void on_decode_progress(void *user, const TwinVqDecodeProgress *progress)
{
    (void)user;
    if (progress->fraction >= 0.0) {
        printf("\rDecoder: %5.1f%%", progress->fraction * 100.0);
    } else {
        printf("\rDecoder: %llu samples", (unsigned long long)progress->samples_done);
    }
    fflush(stdout);
}

static int fail(const char *what)
{
    fprintf(stderr, "\n%s failed: %s\n", what, twinvq_last_error_message());
    return 1;
}

int main(void)
{
    const uint32_t sample_rate = 8000;
    const uint8_t channels = 1;
    const uint32_t bitrate_per_channel = 8;
    const size_t frames = 4000;
    const size_t sample_count = frames * (size_t)channels;
    const double two_pi = 2.0 * M_PI;

    printf("twinvq C API %s (ABI %u)\n",
           twinvq_version_string(), twinvq_api_version());

    float *pcm = (float *)malloc(sample_count * sizeof(float));
    if (pcm == NULL) {
        fprintf(stderr, "out of memory\n");
        return 1;
    }
    for (size_t i = 0; i < frames; ++i) {
        pcm[i] = (float)(0.25 * sin(two_pi * 440.0 * (double)i / (double)sample_rate));
    }

    TwinVqEncoder *encoder =
        twinvq_encoder_new(sample_rate, channels, bitrate_per_channel);
    if (encoder == NULL) {
        free(pcm);
        return fail("twinvq_encoder_new");
    }

    if (twinvq_encoder_metadata_set(encoder, "title", "TwinVQ C API demo") !=
        TWINVQ_OK) {
        twinvq_encoder_free(encoder);
        free(pcm);
        return fail("twinvq_encoder_metadata_set");
    }

    TwinVqBuffer encoded;
    memset(&encoded, 0, sizeof(encoded));
    TwinVqStatus status = twinvq_encoder_encode_interleaved(
        encoder, pcm, frames, on_encode_progress, NULL, &encoded);
    printf("\n");
    if (status != TWINVQ_OK) {
        twinvq_encoder_free(encoder);
        free(pcm);
        return fail("twinvq_encoder_encode_interleaved");
    }

    printf("Encoded: %zu bytes (frame size %zu, %zu channel(s))\n",
           encoded.size,
           twinvq_encoder_frame_size(encoder),
           twinvq_encoder_channels(encoder));

    twinvq_encoder_free(encoder);

    FILE *file = fopen("twinvq_demo.vqf", "wb");
    if (file != NULL) {
        fwrite(encoded.data, 1, encoded.size, file);
        fclose(file);
        printf("Wrote twinvq_demo.vqf\n");
    }

    TwinVqAudio *audio = NULL;
    status = twinvq_decode_memory(
        encoded.data, encoded.size, on_decode_progress, NULL, &audio);
    printf("\n");
    if (status != TWINVQ_OK) {
        twinvq_buffer_free(&encoded);
        free(pcm);
        return fail("twinvq_decode_memory");
    }

    TwinVqInfo info;
    memset(&info, 0, sizeof(info));
    if (twinvq_audio_info(audio, &info) != TWINVQ_OK) {
        twinvq_audio_free(audio);
        twinvq_buffer_free(&encoded);
        free(pcm);
        return fail("twinvq_audio_info");
    }

    const char *title = NULL;
    if (twinvq_audio_metadata_get(audio, "title", &title) == TWINVQ_OK &&
        title != NULL) {
        printf("Title: %s\n", title);
    }

    const size_t decoded_samples = twinvq_audio_sample_count(audio);
    const size_t decoded_channels = twinvq_audio_channels(audio);
    printf("Decoded: %zu samples/channel, %zu channel(s), %u Hz, %u kbit/s total\n",
           decoded_samples,
           decoded_channels,
           twinvq_audio_sample_rate(audio),
           info.bit_rate / 1000);

    const size_t interleaved_count = decoded_samples * decoded_channels;
    float *interleaved = (float *)malloc(interleaved_count * sizeof(float));
    if (interleaved == NULL) {
        fprintf(stderr, "out of memory\n");
        twinvq_audio_free(audio);
        twinvq_buffer_free(&encoded);
        free(pcm);
        return 1;
    }

    size_t written = 0;
    status = twinvq_audio_interleaved(
        audio, interleaved, interleaved_count, &written);
    if (status != TWINVQ_OK) {
        free(interleaved);
        twinvq_audio_free(audio);
        twinvq_buffer_free(&encoded);
        free(pcm);
        return fail("twinvq_audio_interleaved");
    }

    float peak = 0.0f;
    for (size_t i = 0; i < written; ++i) {
        float value = fabsf(interleaved[i]);
        if (value > peak) {
            peak = value;
        }
    }
    printf("Interleaved floats: %zu, peak: %.4f\n", written, (double)peak);

    free(interleaved);
    twinvq_audio_free(audio);
    twinvq_buffer_free(&encoded);
    free(pcm);

    printf("OK\n");
    return 0;
}
