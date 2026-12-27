# Development notes

twinvq 2026.1.04 — Philippe TEMESI, 2026 — <https://www.tems.be>

## Layout

| Path | Purpose |
|------|---------|
| `src/vqf.rs` | VQF container reader and packet framing |
| `src/decoder.rs` | TwinVQ decoder, mode tables, LSP/bark/PPC/windowing |
| `src/encoder.rs` | TwinVQ/VQF encoder, analysis and bitstream writer |
| `src/mdct.rs` | Inverse MDCT and forward DCT-IV based on `rustfft` |
| `src/bitreader.rs` | MSB-first bit reader |
| `src/bitwriter.rs` | MSB-first bit writer |
| `src/tables.rs` | Codebooks and tables generated from FFmpeg headers |
| `src/error.rs` | Error and result types |
| `examples/vqf2wav.rs` | VQF → WAV example |
| `examples/dump_f32.rs` | VQF → raw interleaved `f32` example |
| `examples/bench_encoder.rs` | 44.1 kHz encoder wall-time benchmark |
| `tools/gen_tables.c` | Table generator |
| `tests/vqf.rs` | Container, packet and decoder tests |
| `tests/quality.rs` | Encoder quality, stereo separation and transition tests |
| `capi/` | Optional C ABI and Windows DLL (not built by default) |

The crate contains no `unsafe` code.

## Build and test

Run these from the crate root:

```console
cargo build --release
cargo test
cargo clippy --all-targets
cargo doc --no-deps
```

The test suite does not need FFmpeg or external sample files.  It builds
synthetic VQF headers, packets and encoded files in memory.  The exhaustive
all-mode encoder sweep is ignored by default because a full encode is slow in
debug builds:

```console
cargo test -- --ignored
```

Encoder validation is round-trip based: the tests encode PCM, decode it with
this crate, and check lengths, finiteness and a minimum correlation for a
synthetic tone.  `tests/quality.rs` adds stricter checks: short-frame level
and SNR, decorrelated stereo (no channel swap), left-only leakage, forced
long/start/short/stop transitions, impulse position and rejection of
unimplemented window types.

The encoder implements long, long-start, short, long-stop, Medium and the
experimental Medium transition windows.  Long-start has its own analysis
transform; do not route it through the plain long analysis, or the encoder
and decoder windows disagree.

Long frames derive their LPC from the MDCT power spectrum with a
0.02 lag window and a 0.95 bandwidth-expansion gamma.  The old time-domain
LPC is gone from the default path: on a 44.1 kHz multi-tone it was 2.5-12 dB
worse, with the largest gain at the constrained 80 kb/s total mode.  Real-music validation
(4 FLAC excerpts, 80/96/128/160 total) confirms +2.5 to +5.8 dB segSNR and
+6 to +7 dB HF SNR at 80/96 kb/s; the same corpus is exercised by
`tools/validate_encoder.py`.

The legacy time-domain LPC remains available through
`set_legacy_long_lpc(true)` for A/B tests only; it is hidden and not used by
default.

Short frames use a lifting analysis, not a plain MDCT.  The decoder's short
synthesis applies a half-length window only to the block head, copies the
middle, and reuses the tail as the next block's overlap; a normal 256-sample
MDCT is not its inverse.  `tests/quality.rs` guards the resulting short-frame
SNR at 44.1 kHz and 8 kHz.  If you change the short synthesis in the decoder,
update the lifting analysis in `analyze_short_frame` at the same time.

Short frames also use bark history (`use_hist`), a residual target scale of
1.2, a bark floor of 0.6 and a 10% LPC blend toward the flat envelope.  These
are measured trade-offs for the reduced main-codebook budget, not arbitrary
constants: `docs/encoder-improvements.txt` records the 8 kHz investigation.

Medium frames (`wtype` 8, `ONLY_MEDIUM`) are implemented as a standard
half-length MDCT per medium sub-block.  They are the preferred path at
8 kHz/8 kb/s: ~40 dB versus ~29 dB for short frames in the same mode.
`set_force_medium_frames(true)` forces the path;
`set_auto_medium(true)` selects it automatically for modes at or below
16 kHz with at most 16 kb/s/channel.

The medium transition types 4/5/6/7 are written and decodable, but the
FFmpeg-derived decoder reconstructs an isolated transition frame poorly
(one transition frame around 13-20 dB).  They are therefore experimental and
are not used by the automatic choice; auto Medium encodes the whole stream as
Medium to avoid a transition.

## Encoder performance

The encoder has a small self-contained benchmark:

```console
cargo run --release --example bench_encoder -- 2 40 48 64 80
```

It encodes the same deterministic 44.1 kHz stereo signal at each bitrate and
prints the best wall time out of two runs.  `RAYON_NUM_THREADS` controls the
parallel division search.  On the development machine (release + LTO), a
2-second stereo encode at 48 kbit/s/channel went from about 1.0 s to about
0.6 s wall time; 40/64/80 kbit/s/channel show a similar 1.5-1.7x gain.

The hot path is **not** the long-frame MDCT: long-only frames use
`target_time_buffer` plus the FFT-backed `Dct4`.  LONG_START, LONG_STOP and
LONG_MEDIUM use `TransitionAnalyzer` with `FastMdct` (folding plus two
DCT-IVs), so every window path uses FFT-backed transforms; the naive O(N^2)
MDCT only remains as a test reference.

Three performance areas changed:

- **VQ**: the per-frame-type division plan is cached, codebooks are converted
  from `i16` to `f32` once, and Rayon workers reuse scratch buffers.  Long
  frames use a reference-style `N_CAN` preselection of 48 candidates per sign
  before the exhaustive pair search (`VQ_PRESELECT_PER_SIGN` in
  `src/encoder.rs`).  Short, Medium and PPC frames stay exhaustive because
  they are not on the 44.1 kHz long-only hot path.  The long-frame trade-off
  on four real FLAC excerpts is about 0.1-0.16 dB segSNR and 0.1 dB HF/side at
  40/48/64/80 kbit/s/channel.  Set the constant to 64 to keep every sign
  variant and recover the exact exhaustive search (the
  `quantize_subvectors_preselect` test path does this).
- **LPC**: the autocorrelation and the LPC-to-LSF root search use rotation
  recurrences instead of a libm `cos`/`sin` call per bin or coefficient.
  The calculations stay in `f64`, so the LSF target precision is unchanged.
- **PPC and transitions**: the PPC shape sampling positions and gain table are
  precomputed per period code, and `TransitionAnalyzer` reuses precomputed
  windows and scratch buffers for LONG_START, LONG_STOP and LONG_MEDIUM.  The
  encoder no longer calls `ppc_extract_shape` for every candidate period on
  every frame.

Quality validation still uses `tools/validate_encoder.py`; speed changes must
not be merged without a before/after CSV and a listening pass.

## Next encoder work

The encoder state and planned work are documented in
`docs/encoder-improvements.txt` (section 10.1).  Lots 1-5 and 7 are complete:
VQ/LPC/PPC performance work, the fast transition MDCT, long-frame 44.1 kHz
quality improvements and the faithful `ntt_mchkat48` window-switching port.
Remaining items include:

- **Lot 6**: broader validation of the non-standard 128/160 kbit/s stereo
  modes (more tracks, mono, listening tests); there is no FFmpeg reference.
- Further real-music validation of the long LPC and listening tests at
  128/160 kbit/s stereo.
- Experimental Medium transition frames (4/5/6/7) still need a better
  reconstruction strategy.

## Regenerating `src/tables.rs`

`src/tables.rs` is generated from two FFmpeg headers:

* `libavcodec/twinvq_data.h`
* `libavcodec/metasound_twinvq_data.h`

From an FFmpeg source tree, compile the generator and run it:

```console
gcc -O2 -I. tools/gen_tables.c -o /tmp/gen_tables -lm
/tmp/gen_tables > src/tables.rs
```

Then prepend the inner attributes:

```rust
#![allow(non_upper_case_globals)]
#![allow(clippy::excessive_precision)]
```

The generated file also carries a provenance comment and an
`SPDX-License-Identifier: LGPL-2.1-or-later` line.

## Validation against FFmpeg

The decoder has been compared with FFmpeg's TwinVQ decoder for all nine
standard modes, in mono and stereo.  Encoder output has also been decoded by
FFmpeg: a forced-short 44.1 kHz stream reaches the same short-frame SNR as
with this crate's decoder, confirming that the lifting analysis produces a
compatible bitstream.  The test streams were synthetic
continuous bitstreams wrapped in valid VQF headers, with valid window-type
nibbles at every frame boundary.  For each mode the output length matched
exactly and the maximum absolute sample difference was about `1e-5` or less
(typically below `1e-6` RMS).  The remaining difference comes from using a
different floating-point FFT for the MDCT.

The non-standard 44.1 kHz/64 and 80 kbit/s/channel extensions have no FFmpeg
equivalent, so they are validated by encode/decode round-trips instead.  They
reuse the 44.1 kHz/48 kbit/s mode tables and must not be used as a reference
for standard VQF compatibility.

## Numeric compatibility

The decoder follows FFmpeg's algorithm, including some unusual details:

* the exact LSP rearrangement and nearly-sorted insertion sort,
* the `very_broken_op` period calculation used by the PPC,
* the `twinvq_mulawinv` expansion,
* the two-part LPC envelope interpolation,
* the half-length IMDCT scaling
  `-sqrt(norm / block_size) / 2^15`,
* the initialisation of only the first three bark-history floats to `0.1`.

These choices matter for compatibility.  When changing the decoder, compare
the output against FFmpeg rather than only checking that it sounds plausible.

## License

This crate is a derived work of FFmpeg and is distributed under
**LGPL-2.1-or-later**.  See [`COPYING.LGPLv2.1`](../COPYING.LGPLv2.1).
