# twinvq

**Version 2026.1.04** — Philippe TEMESI, 2026 — <https://www.tems.be>

A pure Rust implementation of the **VQF (TwinVQ)** audio container, decoder
and encoder.  The crate reads and writes complete `.vqf`, `.vql` and `.vqe`
streams, decodes them to floating-point PCM and encodes PCM back to standard
VQF files.

* Complete VQF container support: header, `COMM` chunk, metadata chunks,
  `DSIZ` chunk, `DATA` marker and continuous packet framing.
* Complete TwinVQ decoder for all nine standard VQF sample-rate/bitrate
  modes, in mono and stereo, plus crate-specific 44.1 kHz / 64 and
  80 kbit/s per channel extensions.
* From-scratch TwinVQ encoder using the same codebooks and mode tables as the
  decoder, supporting long, long-start, short, long-stop and Medium frames.
* The original FFmpeg codebooks and tables.
* No `unsafe` code in the core crate (`#![forbid(unsafe_code)]`).
* Optional C ABI and Windows DLL in the `capi` workspace member.

The only mandatory dependency is [`rustfft`](https://crates.io/crates/rustfft),
used for the FFT-backed MDCT/DCT-IV transforms.  The encoder additionally uses
[`rayon`](https://crates.io/crates/rayon) to parallelise the codebook search;
Rayon is only compiled in when the `encode` feature is enabled.

## Table of contents

- [Quick start](#quick-start)
- [Supported modes](#supported-modes)
- [Cargo features](#cargo-features)
- [The VQF format](#the-vqf-format)
- [Crate layout and public API](#crate-layout-and-public-api)
- [Decoding algorithm](#decoding-algorithm)
- [Encoding algorithm](#encoding-algorithm)
- [Performance](#performance)
- [C API and Windows DLL](#c-api-and-windows-dll)
- [Command-line examples](#command-line-examples)
- [Building and testing](#building-and-testing)
- [Encoder quality and limitations](#encoder-quality-and-limitations)
- [Errors](#errors)
- [License and attribution](#license-and-attribution)

## Quick start

Add the crate to your project:

```toml
[dependencies]
twinvq = "2026.1"
```

### Decode a whole file

```rust
use std::fs::File;
use twinvq::VqfReader;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut reader = VqfReader::new(File::open("audio.vqf")?)?;
    println!("{}", reader.info());

    let audio = reader.decode_all()?;
    println!(
        "{} samples/channel, {} Hz, {} channel(s)",
        audio.sample_count(),
        audio.sample_rate,
        audio.channels
    );
    let interleaved = audio.interleaved();
    let _ = interleaved;
    Ok(())
}
```

`decode_vqf` is a shorthand for the same operation:

```rust
use std::fs::File;
use twinvq::decode_vqf;

let audio = decode_vqf(File::open("audio.vqf")?)?;
```

`VqfReader` only needs `std::io::Read`; the input does not have to be
seekable.

### Encode floating-point PCM

```rust
use twinvq::{VqfEncoder, VqfEncoderConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 44.1 kHz stereo at 48 kbit/s per channel.
    let mut encoder = VqfEncoder::new(VqfEncoderConfig::new(44_100, 2, 48))?;
    let interleaved = vec![0.0f32; 44_100 * 2]; // L, R, L, R, ...
    let file = encoder.encode_interleaved(&interleaved)?;
    std::fs::write("audio.vqf", file)?;
    Ok(())
}
```

`encode_vqf` and `encode_vqf_planar` are one-shot convenience functions.  The
input is zero-padded to a whole frame, and two silent priming frames are
written automatically.

### Decode packet by packet

```rust
use std::fs::File;
use twinvq::VqfReader;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut reader = VqfReader::new(File::open("audio.vqf")?)?;
    let mut decoder = reader.decoder()?;
    let mut packet = Vec::new();

    while reader.read_packet(&mut packet)? {
        if let Some(frame) = decoder.decode_packet(&packet)? {
            // `None` is returned for the two priming packets.
            for ch in 0..frame.channels {
                let samples = frame.channel(ch).unwrap();
                let _ = samples;
            }
        }
    }
    Ok(())
}
```

A more detailed usage guide is available in [`docs/usage.md`](docs/usage.md).

## Supported modes

All nine standard VQF modes implemented by FFmpeg are supported, plus two
crate-specific extensions at 44.1 kHz:

| Sample rate | Bitrate/channel | Samples per frame |
|------------:|----------------:|------------------:|
| 8 kHz       | 8 kbit/s        | 512               |
| 11.025 kHz  | 8 kbit/s        | 512               |
| 11.025 kHz  | 10 kbit/s       | 512               |
| 16 kHz      | 16 kbit/s       | 1024              |
| 22.05 kHz   | 20 kbit/s       | 1024              |
| 22.05 kHz   | 24 kbit/s       | 1024              |
| 22.05 kHz   | 32 kbit/s       | 512               |
| 44.1 kHz    | 40 kbit/s       | 2048              |
| 44.1 kHz    | 48 kbit/s       | 2048              |
| 44.1 kHz    | 64 kbit/s *     | 2048              |
| 44.1 kHz    | 80 kbit/s *     | 2048              |

Mono and stereo streams are supported.

\* The 64 and 80 kbit/s/channel modes are an extension specific to this
crate.  They reuse the 44.1 kHz / 48 kbit/s mode tables and codebooks, with a
bit allocation that creates more, shorter spectral divisions, plus tuned
encoder parameters (exhaustive long-frame VQ search, flatter long LPC and a
higher bark floor).  The resulting files are **not** standard VQF: FFmpeg and
other VQF players reject them.  The nine standard modes remain fully
compatible in both directions.

## Cargo features

| Feature | Contents |
|---------|----------|
| `full` *(default)* | `decode` + `encode` |
| `decode` | container reader, `TwinVqDecoder`, `decode_vqf` |
| `encode` | `VqfEncoder`, `encode_vqf`, `encode_vqf_planar` (enables Rayon) |

To build only one direction:

```toml
[dependencies]
twinvq = { version = "2026.1", default-features = false, features = ["decode"] }
```

```toml
[dependencies]
twinvq = { version = "2026.1", default-features = false, features = ["encode"] }
```

With no feature enabled the crate fails to compile with a clear
`compile_error!`.

## The VQF format

The full implementation notes are in [`docs/vqf-format.md`](docs/vqf-format.md).
The main points are summarised below.

### File header

A VQF file starts with a 16-byte fixed header:

| Offset | Size | Meaning |
|-------:|-----:|---------|
| 0      | 4    | ASCII `TWIN` |
| 4      | 8    | Version / encoder identification, for example `97012000` |
| 12     | 4    | Header size, big-endian `u32` |
| 16     | ...  | Chunks until the `DATA` marker |

The reader requires only the `TWIN` signature; the eight-byte version string
is preserved by the format but not interpreted.  The header size counts the
chunk headers and payloads before `DATA`; the `DATA` tag itself is not
counted.

### Chunks

Each chunk has a four-byte tag followed by a big-endian `u32` payload length:

```text
tag[4] length_be32 payload[length]
```

The `DATA` marker is special: it is only a four-byte tag, with no length
field.  Audio bytes start immediately after it.

#### `COMM`

The `COMM` chunk is mandatory and contains at least 12 bytes:

| Offset | Size | Meaning |
|-------:|-----:|---------|
| 0      | 4    | Channel count minus one, big-endian |
| 4      | 4    | Total bitrate in kbit/s, big-endian |
| 8      | 4    | Sample-rate flag, big-endian |

The sample-rate flag is normally 8, 11, 16, 22 or 44:

| Flag | Sample rate |
|-----:|------------:|
| 8    | 8 kHz |
| 11   | 11.025 kHz |
| 16   | 16 kHz |
| 22   | 22.05 kHz |
| 44   | 44.1 kHz |

The bitrate per channel, used to select the TwinVQ mode, is
`total_kbit_s / channels` (integer division), exactly as in FFmpeg.  The
12-byte `COMM` payload is also what FFmpeg calls the TwinVQ `extradata`.

#### Metadata

Other chunks are exposed through `VqfMetadata`.  Known tags use FFmpeg's
friendly keys:

| Tag | Key | Tag | Key |
|-----|-----|-----|-----|
| `(c) ` | `copyright` | `MUSC` | `composer` |
| `ARNG` | `arranger` | `NAME` | `title` |
| `AUTH` | `author` | `NOTE` | `note` |
| `BAND` | `band` | `PROD` | `producer` |
| `CDCT` | `conductor` | `PRSN` | `personnel` |
| `COMT` | `comment` | `REMX` | `remixer` |
| `FILE` | `filename` | `SING` | `singer` |
| `GENR` | `genre` | `TRCK` | `track` |
| `LABL` | `publisher` | `WORD` | `words` |

`DSIZ` (compressed data size) is exposed as `size`.  `YEAR`, `ENCD`, `EXTR`,
`_YMH`, `_NTT` and `_ID3` are skipped.  Unknown tags are kept with their
original four-character key.  The encoder maps friendly keys back to their
four-character tags; unknown keys must be exactly four ASCII characters.

### Packet framing

VQF audio is a continuous bitstream.  Frame `n` starts at bit
`n * frame_bits`, where:

```text
frame_bits = total_bit_rate * samples_per_frame / sample_rate
```

`frame_bits` is **not** byte-aligned, so a frame can begin in the middle of a
byte.  `VqfReader::read_packet` emits one packet per frame in the exact
format expected by `TwinVqDecoder` and FFmpeg's VQF demuxer:

```text
byte 0:  8 - remaining_bits
byte 1:  last_frame_bits (the carry byte from the previous packet)
byte 2:  payload
```

* `remaining_bits` is the number of unused bits at the end of the previous
  frame, in the range 0..7.
* `last_frame_bits` is the last payload byte of the previous packet.  It is
  repeated so the decoder can read the first bits of the new frame from it.
* The payload length is
  `ceil((frame_bits - remaining_bits) / 8)` bytes.

The decoder reads byte 0, skips that many bits starting at byte 1, and then
reads the frame.  The first packet uses `8, 0` and the frame starts at byte 2
of the packet.  A bare TwinVQ frame without the two-byte prefix is not
accepted.

### Frame types and window types

The first four bits of each frame are the window type, which selects the
TwinVQ frame type:

| Window type | Frame type |
|------------:|------------|
| 0, 1, 3, 5, 6 | long |
| 4, 7, 8 | medium |
| 2 | short |

Long frames carry a periodic peak component (PPC) in addition to the
spectrum.  Short frames are split into sub-blocks with their own bark
envelope, `use_hist` flag and sub-block gain.  Medium frames use two or four
medium sub-blocks.  The encoder implements window types 0 (long), 1
(long-start), 2 (short), 3 (long-stop), 4/7 (Medium transitions), 5/6
(long/Medium transitions) and 8 (only-Medium).

### Priming

The decoder needs two frames of history for overlap-add and LPC/bark
history.  FFmpeg discards the first two decoded packets; this crate does the
same.  `TwinVqDecoder::decode_packet` returns `Ok(None)` (and
`decode_packet_into` returns `DecodeStatus::Priming`) for those two packets.
`VqfReader::decode_all` removes them transparently.  The encoder writes two
silent priming frames before the first input block, so a round trip returns
`ceil(input_samples / frame_size) * frame_size` samples per channel.

### Encoder output layout

`VqfEncoder` writes the header described above, an optional `DSIZ` chunk and
the metadata chunks, then the `DATA` marker and the continuous audio
bitstream.  Each frame is emitted in the same field order as
`TwinVqDecoder::read_bitstream`:

1. 4-bit window type,
2. main codebook indices,
3. bark-envelope indices and the per-subblock history bits,
4. global gain (and sub-block gains for non-long frames),
5. LSP history/base/split indices,
6. PPC shape indices, period and gain.

Frames are appended at `n * frame_bits` without byte alignment.  The last
byte is zero-padded.  `VqfReader` therefore extracts exactly the packets that
the decoder expects, even though `frame_bits` is usually not a multiple of
eight.  The `DSIZ` chunk contains the compressed audio byte count; the
decoder does not use it.

### Non-standard high-bitrate extension

This crate also accepts 64 and 80 kbit/s per channel at 44.1 kHz.  In stereo
these are stored as 128 and 160 kbit/s in the `COMM` bitrate field.  The
bitstream keeps the standard framing and reuses the 44.1 kHz / 48 kbit/s mode
tables: the larger frame budget simply produces more spectral divisions, each
covering a shorter vector.  No new codebooks are involved.  FFmpeg and other
standard VQF decoders reject these `COMM` bitrates because they only
implement the nine standard modes.

## Crate layout and public API

### Modules and files

| Path | Purpose |
|------|---------|
| `src/lib.rs` | Public exports, crate documentation and feature gates |
| `src/vqf.rs` | VQF container reader, metadata, packet framing, `decode_vqf` |
| `src/decoder.rs` | TwinVQ decoder, mode tables, LSP/bark/PPC/windowing |
| `src/encoder.rs` | TwinVQ/VQF encoder, analysis, quantisation, bitstream writer |
| `src/attack.rs` | Transient detector (port of `ntt_mchkat48`) |
| `src/window_analysis.rs` | Transition analysis and fast MDCT |
| `src/mdct.rs` | FFT-backed inverse MDCT and forward DCT-IV (`rustfft`) |
| `src/bitreader.rs` | MSB-first bit reader |
| `src/bitwriter.rs` | MSB-first bit writer |
| `src/tables.rs` | Codebooks and tables generated from FFmpeg headers |
| `src/error.rs` | `Error` and `Result` types |
| `capi/` | Optional C ABI and Windows DLL workspace member |
| `examples/` | `vqf2wav`, `dump_f32`, `tone2vqf`, `bench_encoder`, `vqf_validate` |
| `tests/` | Container/packet tests, encode tests, quality tests |
| `tools/` | Table generator and Python validation harnesses |

### Container and metadata API (`decode` feature)

* **`VqfReader<R: Read>`** — streaming container reader.
  * `new(reader) -> Result<Self>` parses the header and leaves the reader at
    the first audio byte.
  * `info() -> &VqfInfo` returns parsed stream parameters.
  * `metadata() -> &VqfMetadata` returns header metadata.
  * `decoder() -> Result<TwinVqDecoder>` builds a matching decoder.
  * `read_packet(&mut Vec<u8>) -> Result<bool>` emits the next FFmpeg-framed
    packet; returns `Ok(false)` at a clean end of stream.
  * `decode_all() -> Result<DecodedAudio>` decodes the rest of the stream to
    planar PCM and discards priming frames.
* **`VqfInfo`** — `channels`, `sample_rate`, `bit_rate` (bits/s),
  `bit_rate_per_channel` (kbit/s), `rate_flag`, `frame_bits`, `frame_size`,
  `extradata: [u8; 12]`, and `config() -> TwinVqConfig`.
* **`VqfMetadata`** — ordered key/value metadata with `insert`, `clear`,
  `get` (case-insensitive), `iter`, `as_slice`, `len`, `is_empty` and
  `IntoIterator` for `&VqfMetadata`.
* **`DecodedAudio`** — `sample_rate`, `channels`, `planes: Vec<Vec<f32>>`,
  `sample_count()`, `is_empty()`, `interleaved() -> Vec<f32>`.
* **`decode_vqf(reader) -> Result<DecodedAudio>`** — one-shot decode of a
  complete stream.

### Decoder API (`decode` feature)

* **`TwinVqConfig::new(sample_rate, channels, bit_rate)`** — `bit_rate` is
  the total bitrate in bits per second (not per channel).
* **`TwinVqDecoder`**:
  * `new(config) -> Result<Self>` validates the mode and allocates history
    and transform state.
  * `decode_packet(&mut self, packet: &[u8]) -> Result<Option<DecodedFrame>>`
    allocates a planar frame; returns `Ok(None)` for priming packets.
  * `decode_packet_into(&mut self, packet: &[u8], output: &mut [f32]) ->
    Result<DecodeStatus>` decodes into a caller-provided buffer of
    `channels * frame_size` floats (planar layout) and returns
    `DecodeStatus::Priming` or `DecodeStatus::Decoded { samples }`.
  * `sample_rate()`, `channels()`, `frame_size()`, `block_align()`,
    `frames_per_packet()` (always 1 for VQF).
* **`DecodedFrame`** — `channels`, `samples`, planar `data`, and
  `channel(ch) -> Option<&[f32]>`.
* **`DecodeStatus`** — `Priming` or `Decoded { samples }`.

Decoded frames are planar `f32`: for stereo, `data[0..samples]` is left and
`data[samples..2*samples]` is right.  Values are normally in `[-1, 1]`;
corrupt or synthetic streams can exceed that range.

### Encoder API (`encode` feature)

* **`VqfEncoderConfig::new(sample_rate, channels, bit_rate_per_channel)`** —
  bitrate is per channel, matching the `COMM` field and mode selection.
  `total_bit_rate()` returns the total in bits/s and `rate_flag()` returns the
  value stored in `COMM`.
* **`VqfEncoder`**:
  * `new(config) -> Result<Self>` builds reusable analysis state, codebooks
    and division plans for the mode.
  * `config()`, `info()`, `metadata()`, `metadata_mut()`, `frame_size()`,
    `channels()`.
  * `encode_interleaved(&[f32]) -> Result<Vec<u8>>`,
    `encode_planar(&[&[f32]]) -> Result<Vec<u8>>`,
    `encode_interleaved_to(writer)` and progress-callback variants
    (`encode_interleaved_with_progress`,
    `encode_planar_with_progress`,
    `encode_interleaved_to_with_progress`).
  * `set_input_gain(gain)` and `set_headroom_db(db)` — optional pre-encode
    attenuation for hot material; the decoder does not restore the level.
  * `set_force_short_frames(bool)`, `set_force_medium_frames(bool)`,
    `set_auto_medium(bool)` — frame-type controls.
  * `set_auto_window_switching(bool)`, `set_window_hangover(frames)`,
    `window_types() -> &[u8]` — transient-driven long/start/short/stop
    switching.
  * `set_forced_wtypes(Vec<u8>)` — force window types 0..8 per packet
    (experimental helper for transition calibration).
  * `set_perceptual_weights(side_weight, hf_weight, hf_start_hz)` —
    experimental long-frame VQ weighting (also sets the defaults for standard
    44.1 kHz / 40 and 48 kbit/s/channel modes).
  * `set_legacy_long_lpc(bool)` — hidden validation switch to restore the
    legacy time-domain long-frame LPC for A/B tests.
* **`EncodeProgress`** — `phase`, `frames_done` / `frames_total` (including
  the two priming frames), `audio_frames_done` / `audio_frames_total`,
  `frame_size`, `input_samples`, `fraction()` (monotonic overall progress in
  `[0, 1]`), `audio_fraction()`, and `samples_done()` (clamped to the real
  input length).
* **`EncodePhase`** — `Preparing`, `Encoding`, `Finalizing`.
* **`encode_vqf(config, &samples)`** and
  **`encode_vqf_planar(config, &planes)`** — one-shot helpers.

The progress callback runs on the encoding thread after every frame (and at
phase changes), never on Rayon workers.  It is always invoked from the thread
that called the encoder; keep it cheap.

### Errors

All fallible operations return `twinvq::Result<T>` (`twinvq::Error`):

* `Error::Io` — I/O failure while reading or writing,
* `Error::InvalidData` — malformed container or packet, or invalid input,
* `Error::UnsupportedMode` — unsupported sample-rate/bitrate combination,
* `Error::PacketTooSmall` — the packet is shorter than the decoder's block
  alignment,
* `Error::OutputBufferTooSmall` — caller-provided buffer is too small,
* `Error::Truncated` — unexpected end of the stream.

## Decoding algorithm

The decoder is a direct port of FFmpeg's `libavformat/vqf.c` and
`libavcodec/twinvq*.c`.  For each packet it:

1. Reads the two-byte framing prefix (initial bit skip and previous-frame
   carry byte) and extracts the frame's bit fields with the MSB-first
   bit reader.
2. Resolves the window type to a frame type (long, short, medium or PPC)
   and selects the corresponding mode subtables, bit allocations and
   permutations from the static `ModeTab` matching the sample rate and
   per-channel bitrate.
3. Decodes the global gain (µ-law expansion, `TwinVqDecoder::long_gain_from_bits`
   / `short_gain_from_bits`) and per-sub-block gains for non-long frames
   (`sub_gain_from_bits`).
4. Decodes the LSP indices from split codebooks and reconstructs the line
   spectral frequencies, applying the same rearrangement and
   nearly-sorted insertion sort as FFmpeg.
5. Decodes the bark-band envelope codebooks with the per-subblock history
   prediction (`use_hist`) and reconstructs the LPC envelope through the
   `lpc_envelope` / `dec_lpc_spectrum_inv` path.
6. Dequantises the spectral coefficients from the main codebooks applied to
   the mode-specific permutation and division plan, scales them by the
   gain and bark/LPC envelopes.
7. For long frames, synthesises the periodic peak component (PPC):
   period code, shape code and PPC gain are decoded into a weighted harmonic
   comb using `ppc_shape_indices` (the exact mirror of the encoder's shape
   sampling), `ppc_gain_from_bits` and `add_peak`.
8. Applies the inverse MDCT (a half-length transform computed with
   `rustfft`, `src/mdct.rs`) and the window/overlap-add logic
   (`imdct_and_window`) with the frame-type-specific sine windows and
   `last_block_pos` bookkeeping.  Short frames use the decoder's special
   half-windowed synthesis and Medium frames synthesise sub-blocks.
9. Converts stereo mid/side back to left/right with the standard M/S
   butterflies.
10. For the first two packets, keeps the history but produces no output
    (`DecodeStatus::Priming` / `None`).

Numeric compatibility details preserved from FFmpeg include the exact LSP
rearrangement and nearly-sorted insertion sort, the `very_broken_op` period
calculation used by the PPC, the `twinvq_mulawinv` expansion, the two-part
LPC envelope interpolation, the half-length IMDCT scaling
`-sqrt(norm / block_size) / 2^15`, and the initialisation of only the first
three bark-history floats to `0.1`.  Output has been compared with FFmpeg for
all nine standard modes in mono and stereo, with maximum absolute sample
differences around `1e-5` or less (remaining differences come from the
floating-point FFT choice).

## Encoding algorithm

The encoder is a self-contained implementation that reuses the decoder's own
mode tables, permutations and codebooks so analysis and synthesis always
agree.

### Input handling and stereo

* Interleaved input (`L, R, L, R, ...`) is split into planar channels;
  planar input is accepted directly.
* Input is validated (finite samples, equal plane lengths, matching channel
  count), zero-padded to a whole frame, and optionally attenuated by the
  static input gain / headroom setting.
* Stereo is converted to mid/side before analysis (`mid_side`), matching the
  decoder's M/S synthesis.

### Window selection

* **Long-only** (`wtype` 0) is the default: long frames are valid in every
  mode and keep the analysis path uniform.
* **Forced short** (`set_force_short_frames`), **forced Medium**
  (`set_force_medium_frames`) and **auto Medium** (`set_auto_medium`) select
  their frame types explicitly.  Auto Medium picks whole-stream Medium
  frames for modes at or below 16 kHz / 16 kbit/s per channel, avoiding
  experimental transitions.
* **Automatic transient switching** (`set_auto_window_switching(true)`) runs
  `AttackDetector` (`src/attack.rs`), a faithful port of the reference
  `ntt_mchkat48`, and feeds its flag into `WindowSelector`, a port of
  `ntt_get_wty`.  The detector analyses the current block plus a 5/8-block
  lookahead, splits the analysis into eight sub-blocks, computes a first-order
  residual (Hamming-windowed autocorrelation with a 0.02 lag window), and
  combines per-sub-block powers into product / reciprocal / sum / ratio
  features with the reference thresholds, tonal veto and timing veto.  The
  resulting long → long-start → short → long-stop sequence is produced ahead
  of attacks.  `set_window_hangover` optionally extends short runs.
* **Forced window types** (`set_forced_wtypes`) and **Medium transitions**
  (wtypes 4/5/6/7) are available for calibration; Medium transition frames
  are still experimental because the FFmpeg-derived decoder reconstructs an
  isolated transition poorly.

### Analysis transforms

* **Long frames** use a lapped MDCT-like analysis expressed as the inverse of
  the decoder's synthesis (`target_time_buffer` plus the FFT-backed `Dct4`,
  i.e. two O(N log N) transforms).  LONG_START, LONG_STOP and LONG_MEDIUM use
  `TransitionAnalyzer` with `FastMdct` in `src/window_analysis.rs`: the 2N
  windowed samples are folded and combined with two DCT-IVs via the exact
  identity

  ```text
  out[k] = (cos B_k * C[k] - sin B_k * S[k]) / N,  B_k = pi/4 (2k+1)
  ```

  replacing the naive O(N²) MDCT while keeping the same coefficients.
* **Short frames** use a lifting analysis (`analyze_short_frame`) that
  inverts the decoder's non-standard short synthesis: the head and tail of
  each short block come from a 2×2 window rotation and the middle is copied,
  then a forward DCT-IV produces the coefficients.  A plain MDCT is *not* the
  inverse of the decoder's short synthesis.
* **Medium frames** use a standard half-length MDCT per medium sub-block
  (`analyze_medium_frame`).

### LPC / LSP stage

* Long-frame LPC is derived from the MDCT power spectrum (summed over
  sub-frames), with a 0.02 lag window, Levinson recursion and bandwidth
  expansion `gamma` (0.95 for standard modes, 0.90 for the 64/80 kbit/s
  extensions).  The legacy time-domain LPC is kept only behind the hidden
  `set_legacy_long_lpc` switch for A/B tests.
* Short and Medium frames also derive their LPC from the MDCT spectrum; short
  frames blend 10% toward the flat envelope as a light regulariser.
* LPC coefficients are converted to line spectral frequencies by P/Q root
  finding (`lpc_to_lsf`), then quantised exhaustively over the mode's LSP
  codebooks (`quantize_lsp`).  The autocorrelation and LPC-to-LSF root
  searches use rotation recurrences in `f64` instead of per-bin libm calls.

### Bark envelope, gain and PPC

* The bark-band envelope is fitted in the decoder's bark domain
  (`choose_bark`), with a target floor (0.30 for long, 0.60 for short in the
  current tuning), target normalisation by the codebook residual reference,
  and history search (`use_hist`) matching the decoder's history layout.
  The long-frame band fit uses a mild LPC-envelope weighting
  (`lpc_env^0.15`) following the NTT DLL comparison.
* Global gain and non-long sub-block gains are quantised through the same
  µ-law gain tables as the decoder.  After the main VQ pass, the long-frame
  global gain is re-quantised against the actual coded residual
  (`requantise gain`), weighted by the LPC envelope and the optional
  perceptual weights, so the new gain code can only reduce the weighted error.
* Long frames run a periodic-component (PPC) stage: harmonic comb search over
  all representable period codes with an LPC-weighted comb
  (`(lpc_env + 0.001)^0.1`), shape extraction and placement using a
  precomputed sampling table per period code (`ppc_shape_indices`), and gain
  selection over the PPC gain table.

### Main vector quantisation

* Spectral division plans and codebooks are built once per frame type at
  encoder creation (`FrameCodebooks`), with codebooks stored as `f32`.
* Each spectral division is matched against the mode's two codebooks.  Long
  frames use a reference-inspired preselection of 48 candidates per sign
  (64 for the non-standard 64/80 kbit/s extensions) before the exhaustive
  pair search; Short, Medium and PPC divisions remain exhaustive because they
  are not on the 44.1 kHz long-only hot path.
* The search runs in parallel with Rayon using `map_init` per-thread scratch
  buffers; `RAYON_NUM_THREADS` controls the worker count.
* Standard 44.1 kHz / 40 and 48 kbit/s/channel modes apply a mild side/HF
  perceptual weight (×1.5 on the side channel and ×1.5 above 2 kHz) to the
  VQ weights and the final gain re-quantisation.  The weighting is
  configurable through the experimental `set_perceptual_weights` API.
* Global spectral errors are accumulated in `global_residual` /
  `global_weight` buffers reused across frames.

### Bitstream writing and priming

Frames are written bit by bit with `BitWriter` in the decoder's field order.
The encoder checks that each frame writes exactly `frame_bits` bits.  Two
silent priming frames are prepended, the `DSIZ` chunk is filled with the
compressed audio byte count, metadata chunks are emitted, and the assembled
file is returned (or written to the supplied writer).

## Performance

* The hot path uses FFT-backed MDCT/DCT-IV transforms; the naive O(N²) MDCT
  is only used as a test reference.  Transition analysis uses `FastMdct`
  (folding + two DCT-IVs), about 3700× faster than the naive sum at N=2048.
* Codebook division plans are cached per frame type, codebooks are converted
  from `i16` to `f32` once, and Rayon workers reuse scratch buffers.
* PPC sampling positions and gain tables are precomputed per period code.
* LPC autocorrelation and LPC→LSF searches use rotation recurrences in
  `f64`; long-frame VQ uses the 48/64-candidate preselection described above.
* Measured on the development machine (release + LTO, 8 threads) a 2-second
  44.1 kHz stereo encode at 48 kbit/s/channel takes roughly 0.6–0.7 s wall
  time; `examples/bench_encoder` prints wall time and realtime factor for each
  bitrate.

Validation harnesses:

* `tools/validate_encoder.py` — real-music FLAC excerpts across bitrates,
  LPC modes, CSV + WAV output.
* `tools/validate_long_quality.py` — long-only baseline/after comparison
  (segSNR, SNR, HF bands, side, LSD).
* `tools/gen_tables.c` — regenerates `src/tables.rs` from FFmpeg's
  `twinvq_data.h` and `metasound_twinvq_data.h`.

## C API and Windows DLL

The optional `capi` workspace member provides a C ABI and can produce a
Windows DLL with the encoder, decoder, container reader, metadata and progress
callbacks.  It is **not built by default** because the workspace uses
`default-members = ["."]`; the core crate keeps `#![forbid(unsafe_code)]` and
all pointer handling lives in `capi`.

```console
cargo build -p twinvq-capi --release --target x86_64-pc-windows-gnu
./capi/build-dll.sh
```

The build script stages a package containing `twinvq.dll`, the import
library, `twinvq.h`, `twinvq_demo.c`, a pkg-config file, license, README and
source tarball under `dist/twinvq-<version>-<target>/` and creates a zip and
SHA-256 checksum.  See [`capi/README.md`](capi/README.md) for the full API,
build options and ownership rules.

## Command-line examples

Run these from the crate root:

```console
cargo run --release --example vqf2wav -- input.vqf output.wav
cargo run --release --example dump_f32 -- input.vqf output.f32
cargo run --release --example tone2vqf -- tone.vqf
cargo run --release --example bench_encoder -- 2 40 48 64 80
cargo run --release --example vqf_validate -- in.f32 out.vqf decoded.f32 48 auto hangover=2
```

`vqf2wav` converts decoded audio to 16-bit PCM RIFF/WAVE.  `dump_f32` writes
raw interleaved little-endian `f32`.  `tone2vqf` generates a synthetic test
tone and encodes it.  `bench_encoder` benchmarks 44.1 kHz stereo encoding.
`vqf_validate` is the raw-`f32` encode/decode validation helper used by the
quality harnesses.

## Building and testing

```console
cargo build --release
cargo test
cargo clippy --all-targets
cargo doc --no-deps
```

The test suite does not need FFmpeg or external sample files: it builds
synthetic VQF headers, packets and encoded files in memory.  The exhaustive
all-mode encoder sweep is ignored by default because a full encode is slow in
debug builds:

```console
cargo test -- --ignored
```

For the C API:

```console
cargo test -p twinvq-capi
cargo clippy -p twinvq-capi --all-targets -- -D warnings
```

See [`docs/development.md`](docs/development.md) for module notes, validation
details, encoder performance history and table regeneration instructions.

## Encoder quality and limitations

* Supports long, long-start, short, long-stop and only-medium frames;
  Medium transitions (4/5/6/7) are written and decodable but experimental
  (~13–20 dB on an isolated transition frame).
* Uses the decoder's own mode tables, permutations and codebooks.
* Long frames use an LPC envelope from the MDCT power spectrum (0.02 lag
  window, gamma 0.95), converted to LSFs.
* Short frames use a lifting analysis that inverts the decoder's short
  synthesis; Medium frames use a half-length MDCT per sub-block.
* Applies a bark-band envelope, a bark history for short frames, and a
  periodic-component (PPC) stage on long frames.
* The main-codebook search is exhaustive (with preselection on long frames),
  but the outer analysis is not rate-distortion optimised; the reference
  perceptual quantiser is not fully ported.
* Files are valid and decode correctly.  The encoder is not bit-identical to
  the original NTT VQF encoder.  All nine standard VQF modes are supported in
  mono and stereo, plus the non-standard 64 and 80 kbit/s/channel modes.
* `set_auto_medium(true)` selects Medium automatically for modes at or below
  16 kHz / 16 kbit/s per channel; encoding the whole stream as Medium avoids
  the experimental transitions.
* Decoded peaks can exceed full scale on hot material unless input headroom
  is applied; `set_headroom_db` / `set_input_gain` are optional and disabled
  by default.
* FFmpeg's VQF demuxer requests one packet past the end of the file and may
  log `Error during demuxing: Input/output error` after the final packet.
  This is an FFmpeg demuxer quirk, not a malformed file: all audio frames are
  decoded and the process exits successfully.

Historical design notes and measurements are in
[`docs/encoder-improvements.txt`](docs/encoder-improvements.txt), and the
comparison with the NTT `tvqenc.dll` encoder is in
[`docs/dll-comparison.md`](docs/dll-comparison.md).  The release history is
in [`CHANGELOG.md`](CHANGELOG.md), and the detailed format and usage notes are
in [`docs/vqf-format.md`](docs/vqf-format.md) and
[`docs/usage.md`](docs/usage.md).

## License

Copyright (c) 2026 Philippe TEMESI — <https://www.tems.be>.

This crate is a derived work of FFmpeg and is distributed under the
**GNU Lesser General Public License, version 2.1 or later**.  See
[`COPYING.LGPLv2.1`](COPYING.LGPLv2.1).

The codec implementation, tables and container logic are based on:

* `libavformat/vqf.c` — VQF demuxer, Copyright (c) 2009 Vitor Sessak
* `libavcodec/twinvq.c`, `twinvq.h`, `twinvqdec.c` — TwinVQ decoder,
  Copyright (c) 2009 Vitor Sessak
* `libavcodec/twinvq_data.h` and `libavcodec/metasound_twinvq_data.h` —
  codebooks and tables
