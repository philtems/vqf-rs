/*
 * twinvq.h - C API for the twinvq VQF encoder/decoder.
 *
 * Copyright (c) 2026 Philippe TEMESI - https://www.tems.be
 * SPDX-License-Identifier: LGPL-2.1-or-later
 *
 * Link with the import library (MinGW):
 *     gcc app.c -Iinclude -Llib -ltwinvq -o app.exe
 * and distribute twinvq.dll next to app.exe.
 *
 * All strings are UTF-8.  Buffers returned through TwinVqBuffer and audio
 * handles returned through TwinVqAudio are owned by the DLL and must be
 * released with twinvq_buffer_free() / twinvq_audio_free().
 */

#ifndef TWINVQ_H
#define TWINVQ_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define TWINVQ_API_VERSION 1

#if defined(_WIN32) && !defined(TWINVQ_STATIC)
#  ifdef TWINVQ_EXPORTS
#    define TWINVQ_API __declspec(dllexport)
#  else
#    define TWINVQ_API __declspec(dllimport)
#  endif
#else
#  define TWINVQ_API
#endif

typedef int32_t TwinVqStatus;

#define TWINVQ_OK                     ((TwinVqStatus)0)
#define TWINVQ_ERR_INVALID_ARGUMENT   ((TwinVqStatus)1)
#define TWINVQ_ERR_INVALID_DATA       ((TwinVqStatus)2)
#define TWINVQ_ERR_UNSUPPORTED_MODE   ((TwinVqStatus)3)
#define TWINVQ_ERR_IO                 ((TwinVqStatus)4)
#define TWINVQ_ERR_PACKET_TOO_SMALL   ((TwinVqStatus)5)
#define TWINVQ_ERR_OUTPUT_TOO_SMALL   ((TwinVqStatus)6)
#define TWINVQ_ERR_TRUNCATED          ((TwinVqStatus)7)
#define TWINVQ_ERR_PANIC              ((TwinVqStatus)8)
#define TWINVQ_ERR_INTERNAL           ((TwinVqStatus)9)

typedef struct TwinVqEncoder TwinVqEncoder;
typedef struct TwinVqDecoder TwinVqDecoder;
typedef struct TwinVqReader  TwinVqReader;
typedef struct TwinVqAudio   TwinVqAudio;

/* Version and errors. */

TWINVQ_API uint32_t twinvq_api_version(void);
TWINVQ_API const char *twinvq_version_string(void);

/* Last error on the calling thread.  The message pointer is valid until the
 * next API call on the same thread that changes the error state. */
TWINVQ_API int32_t twinvq_last_error_code(void);
TWINVQ_API const char *twinvq_last_error_message(void);

/* Sets the Rayon worker count used by the encoder.  Call before the first
 * encode.  Without this call the default is max(1, logical_cores - 2). */
TWINVQ_API TwinVqStatus twinvq_set_threads(uint32_t threads);

/* Shared structures. */

typedef struct TwinVqInfo {
    uint8_t  channels;
    uint32_t sample_rate;
    uint32_t bit_rate;              /* total bitrate, bits/s */
    uint32_t bit_rate_per_channel;  /* kbit/s/channel */
    uint32_t rate_flag;
    uint64_t frame_bits;
    size_t   frame_size;
    uint8_t  extradata[12];
} TwinVqInfo;

typedef struct TwinVqEncoderConfig {
    uint32_t sample_rate;
    uint8_t  channels;
    uint32_t bit_rate_per_channel;  /* kbit/s/channel */
} TwinVqEncoderConfig;

typedef struct TwinVqBuffer {
    uint8_t *data;
    size_t   size;
} TwinVqBuffer;

typedef struct TwinVqEncodeProgress {
    /* 0 = preparing, 1 = encoding, 2 = finalizing. */
    int32_t  phase;
    size_t   frames_done;
    size_t   frames_total;
    size_t   audio_frames_done;
    size_t   audio_frames_total;
    size_t   frame_size;
    uint64_t input_samples;
    double   fraction;
    double   audio_fraction;
    uint64_t samples_done;
} TwinVqEncodeProgress;

typedef struct TwinVqDecodeProgress {
    uint64_t bytes_done;
    uint64_t bytes_total;    /* 0 when unknown */
    uint64_t packets_done;
    uint64_t packets_total;  /* estimated, 0 when unknown */
    uint64_t samples_done;   /* audible samples per channel */
    double   fraction;       /* [0, 1], or -1.0 when unknown */
} TwinVqDecodeProgress;

typedef void (*TwinVqEncodeProgressCallback)(
    void *user, const TwinVqEncodeProgress *progress);

typedef void (*TwinVqDecodeProgressCallback)(
    void *user, const TwinVqDecodeProgress *progress);

/* `planes` and its sample pointers are only valid for the duration of the
 * callback.  Priming frames are not reported. */
typedef void (*TwinVqFrameCallback)(
    void *user,
    const float *const *planes,
    size_t samples,
    size_t channels,
    const TwinVqDecodeProgress *progress);

/* Buffer ownership. */

TWINVQ_API void twinvq_buffer_free(TwinVqBuffer *buffer);

/* Encoder. */

TWINVQ_API TwinVqEncoder *twinvq_encoder_new(
    uint32_t sample_rate, uint8_t channels, uint32_t bit_rate_per_channel);
TWINVQ_API void twinvq_encoder_free(TwinVqEncoder *encoder);

TWINVQ_API TwinVqStatus twinvq_encoder_config(
    const TwinVqEncoder *encoder, TwinVqEncoderConfig *out);
TWINVQ_API TwinVqStatus twinvq_encoder_info(
    const TwinVqEncoder *encoder, TwinVqInfo *out);
TWINVQ_API size_t twinvq_encoder_frame_size(const TwinVqEncoder *encoder);
TWINVQ_API size_t twinvq_encoder_channels(const TwinVqEncoder *encoder);

/* Metadata pointers are owned by the handle and stay valid until the next
 * metadata mutation or until the handle is freed.  An invalid metadata key is
 * reported by the next encode operation. */
TWINVQ_API size_t twinvq_encoder_metadata_count(const TwinVqEncoder *encoder);
TWINVQ_API TwinVqStatus twinvq_encoder_metadata_at(
    const TwinVqEncoder *encoder, size_t index,
    const char **out_key, const char **out_value);
TWINVQ_API TwinVqStatus twinvq_encoder_metadata_get(
    const TwinVqEncoder *encoder, const char *key, const char **out_value);
TWINVQ_API TwinVqStatus twinvq_encoder_metadata_set(
    TwinVqEncoder *encoder, const char *key, const char *value);
TWINVQ_API TwinVqStatus twinvq_encoder_metadata_clear(TwinVqEncoder *encoder);

TWINVQ_API TwinVqStatus twinvq_encoder_set_input_gain(
    TwinVqEncoder *encoder, float gain);
TWINVQ_API TwinVqStatus twinvq_encoder_set_headroom_db(
    TwinVqEncoder *encoder, float db);
TWINVQ_API TwinVqStatus twinvq_encoder_set_force_short_frames(
    TwinVqEncoder *encoder, int32_t enable);
TWINVQ_API TwinVqStatus twinvq_encoder_set_force_medium_frames(
    TwinVqEncoder *encoder, int32_t enable);
TWINVQ_API TwinVqStatus twinvq_encoder_set_auto_medium(
    TwinVqEncoder *encoder, int32_t enable);
TWINVQ_API TwinVqStatus twinvq_encoder_set_auto_window_switching(
    TwinVqEncoder *encoder, int32_t enable);
TWINVQ_API TwinVqStatus twinvq_encoder_set_window_hangover(
    TwinVqEncoder *encoder, uint8_t frames);

/* Copies the window types of the last encoded stream.  Pass out = NULL to
 * query the count.  Returns TWINVQ_ERR_OUTPUT_TOO_SMALL if capacity is too
 * small. */
TWINVQ_API TwinVqStatus twinvq_encoder_window_types(
    const TwinVqEncoder *encoder, uint8_t *out, size_t capacity, size_t *count);

/* `frames` is the number of samples per channel.  Interleaved input is
 * L, R, L, R, ... for stereo.  `out` must be zero-initialized or already
 * freed; on success it owns a buffer released with twinvq_buffer_free(). */
TWINVQ_API TwinVqStatus twinvq_encoder_encode_interleaved(
    TwinVqEncoder *encoder, const float *samples, size_t frames,
    TwinVqEncodeProgressCallback progress, void *user, TwinVqBuffer *out);

TWINVQ_API TwinVqStatus twinvq_encoder_encode_planar(
    TwinVqEncoder *encoder, const float *const *planes, size_t frames,
    TwinVqEncodeProgressCallback progress, void *user, TwinVqBuffer *out);

TWINVQ_API TwinVqStatus twinvq_encoder_encode_interleaved_to_file(
    TwinVqEncoder *encoder, const float *samples, size_t frames,
    TwinVqEncodeProgressCallback progress, void *user, const char *path);

/* One-shot encoder helpers (no metadata, default options). */

TWINVQ_API TwinVqStatus twinvq_encode_interleaved(
    uint32_t sample_rate, uint8_t channels, uint32_t bit_rate_per_channel,
    const float *samples, size_t frames,
    TwinVqEncodeProgressCallback progress, void *user, TwinVqBuffer *out);

TWINVQ_API TwinVqStatus twinvq_encode_planar(
    uint32_t sample_rate, uint8_t channels, uint32_t bit_rate_per_channel,
    const float *const *planes, size_t frames,
    TwinVqEncodeProgressCallback progress, void *user, TwinVqBuffer *out);

/* Low-level packet decoder. */

TWINVQ_API TwinVqDecoder *twinvq_decoder_new(
    uint32_t sample_rate, uint8_t channels, uint32_t total_bit_rate);
TWINVQ_API void twinvq_decoder_free(TwinVqDecoder *decoder);
TWINVQ_API uint32_t twinvq_decoder_sample_rate(const TwinVqDecoder *decoder);
TWINVQ_API size_t twinvq_decoder_channels(const TwinVqDecoder *decoder);
TWINVQ_API size_t twinvq_decoder_frame_size(const TwinVqDecoder *decoder);
TWINVQ_API size_t twinvq_decoder_block_align(const TwinVqDecoder *decoder);
TWINVQ_API size_t twinvq_decoder_frames_per_packet(const TwinVqDecoder *decoder);

/* Decodes one packet into a planar buffer of channels * frame_size floats.
 * `packet` uses the same framing as the reader: a one-byte initial skip count,
 * a one-byte carry from the previous frame, then the packed frame bits.
 * `samples_out` is set to 0 for a priming packet. */
TWINVQ_API TwinVqStatus twinvq_decoder_decode_packet(
    TwinVqDecoder *decoder, const uint8_t *packet, size_t packet_size,
    float *planar_out, size_t out_len, size_t *samples_out);

/* Streaming container reader. */

/* The file API opens the path immediately.  new_memory copies the input so
 * the caller may release it after this call. */
TWINVQ_API TwinVqReader *twinvq_reader_new_file(const char *path);
TWINVQ_API TwinVqReader *twinvq_reader_new_memory(
    const uint8_t *data, size_t size);
TWINVQ_API void twinvq_reader_free(TwinVqReader *reader);

TWINVQ_API TwinVqStatus twinvq_reader_info(
    const TwinVqReader *reader, TwinVqInfo *out);
TWINVQ_API size_t twinvq_reader_metadata_count(const TwinVqReader *reader);
TWINVQ_API TwinVqStatus twinvq_reader_metadata_at(
    const TwinVqReader *reader, size_t index,
    const char **out_key, const char **out_value);
TWINVQ_API TwinVqStatus twinvq_reader_metadata_get(
    const TwinVqReader *reader, const char *key, const char **out_value);

TWINVQ_API size_t twinvq_reader_max_packet_size(const TwinVqReader *reader);

/* Returns one packet (2-byte prefix + payload).  `has_packet` is set to 0 at
 * end of stream.  If capacity is too small the packet has already been
 * consumed; use twinvq_reader_max_packet_size() or the _alloc variant. */
TWINVQ_API TwinVqStatus twinvq_reader_read_packet(
    TwinVqReader *reader, uint8_t *packet, size_t capacity,
    size_t *size, int32_t *has_packet);

TWINVQ_API TwinVqStatus twinvq_reader_read_packet_alloc(
    TwinVqReader *reader, TwinVqBuffer *out, int32_t *has_packet);

/* Decodes the rest of the stream, invoking frame_callback for each audible
 * frame.  The reader is consumed.  Use a fresh reader: do not mix this (or
 * twinvq_reader_decode_all) with twinvq_reader_read_packet, because a fresh
 * decoder needs the two priming packets. */
TWINVQ_API TwinVqStatus twinvq_reader_decode_frames(
    TwinVqReader *reader,
    TwinVqFrameCallback frame_callback,
    TwinVqDecodeProgressCallback progress_callback,
    void *user);

TWINVQ_API TwinVqStatus twinvq_reader_decode_all(
    TwinVqReader *reader,
    TwinVqDecodeProgressCallback progress_callback,
    void *user,
    TwinVqAudio **out);

/* One-shot whole-file decoding. */

TWINVQ_API TwinVqStatus twinvq_decode_file(
    const char *path,
    TwinVqDecodeProgressCallback progress_callback,
    void *user,
    TwinVqAudio **out);

TWINVQ_API TwinVqStatus twinvq_decode_memory(
    const uint8_t *data, size_t size,
    TwinVqDecodeProgressCallback progress_callback,
    void *user,
    TwinVqAudio **out);

/* Decoded audio. */

TWINVQ_API void twinvq_audio_free(TwinVqAudio *audio);
TWINVQ_API TwinVqStatus twinvq_audio_info(
    const TwinVqAudio *audio, TwinVqInfo *out);
TWINVQ_API size_t twinvq_audio_channels(const TwinVqAudio *audio);
TWINVQ_API size_t twinvq_audio_sample_count(const TwinVqAudio *audio);
TWINVQ_API uint32_t twinvq_audio_sample_rate(const TwinVqAudio *audio);

TWINVQ_API size_t twinvq_audio_metadata_count(const TwinVqAudio *audio);
TWINVQ_API TwinVqStatus twinvq_audio_metadata_at(
    const TwinVqAudio *audio, size_t index,
    const char **out_key, const char **out_value);
TWINVQ_API TwinVqStatus twinvq_audio_metadata_get(
    const TwinVqAudio *audio, const char *key, const char **out_value);

/* Planar access: the pointer is valid until twinvq_audio_free(). */
TWINVQ_API const float *twinvq_audio_plane(
    const TwinVqAudio *audio, size_t channel);

/* Copies interleaved L, R, L, R, ... samples into out.  `written` receives
 * the required number of floats.  Returns TWINVQ_ERR_OUTPUT_TOO_SMALL when
 * out_len is too small. */
TWINVQ_API TwinVqStatus twinvq_audio_interleaved(
    const TwinVqAudio *audio, float *out, size_t out_len, size_t *written);

#ifdef __cplusplus
}
#endif

#endif /* TWINVQ_H */
