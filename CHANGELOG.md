# Changelog

## Unreleased

### Encoder quality (from the NTT `tvqenc.dll` comparison)

- Weight long-frame bark-envelope bands by a mild power of the LPC envelope
  (band mean of `lpc_env^0.15`, mirroring the reference `enc_bark_env`
  `pwt`/`bwt` weighting) instead of target energy plus the energy floor.
- Search the long-frame `use_hist` bark bit like the reference `fwclvq`
  (`use_hist = 0/1`, prediction factor 0.28), tracking the decoder's
  interleaved bark history and writing the selected bit in long frames.
- Real-music A/B (4 FLAC, 44.1 kHz stereo, 8 s, long-only, 4 files):
  segSNR +0.49 to +0.61 dB, SNR +0.44 to +0.76 dB, HF 2-4 kHz +0.27 to
  +0.33 dB, side +0.18 to +0.27 dB, LSD improved at 40/48/64/80 kbit/s.
- Add `docs/dll-comparison.md` with the function mapping between the
  decompiled Windows DLL and this encoder, plus the remaining candidate
  ideas (weighted LSP distance, PPC weighting, short/Medium bark weights).

## 2026.1.04 — 2026-12-09

Product version 2026.1.04.  The Cargo manifest uses `2026.1.4` because
SemVer forbids a leading zero in the patch component.

### C API and Windows DLL

- Add the optional `capi` workspace member with a C ABI for the encoder,
  decoder, container reader, metadata and progress callbacks.  It is not
  built by default; use `cargo build -p twinvq-capi`.
- Add `capi/build-dll.sh`, which cross-compiles `twinvq.dll`, compiles the C
  demo with MinGW, and stages a zip package containing the DLL, import
  library, header, demo, pkg-config file, license and source tarball.
- Add `VqfMetadata::clear` for the C encoder metadata API.

### Standard 44.1 kHz modes

- Add a perceptual side/HF weighting for the standard 44.1 kHz / 40 and
  48 kbit/s/channel modes: VQ weight ×1.5 on the side channel and ×1.5 above
  2 kHz.  The same factor is used when re-quantising the global gain.
- Measured on 4 FLAC, 8 s excerpts, long-only: at 80/96 kbit/s total, HF
  2-4 kHz improves by ~0.44 dB, HF 4-8 kHz by ~0.19-0.29 dB and side SNR by
  ~0.56-0.58 dB, at the cost of ~0.08-0.09 dB segSNR.  Other modes keep the
  reference weighting.
- Add `set_input_gain` and `set_headroom_db` for optional pre-encode
  attenuation.  The default remains 1.0, so levels are unchanged.  A
  full-scale tone at 48 kbit/s/channel now decodes at ~0.50 peak with
  `set_headroom_db(6.0)` instead of ~1.01.
- No bitstream change: standard files remain decodable by this crate and
  FFmpeg.

## 2026.1.03 — 2026-12-09

Product version 2026.1.03.  The Cargo manifest uses `2026.1.3` because
SemVer forbids a leading zero in the patch component.

### Extended 44.1 kHz modes

- Tune the non-standard 64 and 80 kbit/s/channel modes: exhaustive long-frame
  VQ search (64 candidates per sign), long-frame LPC gamma 0.90 and long-frame
  bark floor 0.40.  Standard modes keep the previous 48-candidate search,
  gamma 0.95 and bark floor 0.30.
- Real-music A/B (4 FLAC, 44.1 kHz stereo, 8 s excerpts, long-only):
  +0.28 to +0.29 dB segSNR and SNR, +0.2 to +0.3 dB in the 2-8 kHz bands,
  +0.28 to +0.31 dB side SNR and better LSD at 64/80 kbit/s/channel.
- Investigated a hierarchical "48 kbit/s base + refinement" layout (5/10
  refinement bits per division, 32/1024-entry codebooks).  It reached
  25.41/27.44 dB segSNR and was slower (about 1.8/2.4 s for 2 s stereo), so
  the existing stretched 48 kbit/s layout was kept.  The experiment is
  documented in `docs/encoder-improvements.txt` §2.18.
- Standard VQF modes and FFmpeg compatibility are unchanged.

## 2026.1.02 — 2026-12-08

Product version 2026.1.02.  The Cargo manifest uses `2026.1.2` because
SemVer forbids a leading zero in the patch component.

### Encoder quality

- Port `ntt_mchkat48` from the MPEG-4 reference software as `AttackDetector`
  and drive `WindowSelector` (a faithful `ntt_get_wty`) from it.  The
  detector analyses the current block plus a 5/8-block lookahead, works on
  reconstructed L/R for stereo, and scales the input to the reference's
  16-bit working range.  The reference's tonal (`ref > 0.95`) and
  late-attack (`sum_i/sum_d < 0.25`) vetoes are preserved.
- `set_auto_window_switching(true)` now produces long-start / short /
  long-stop sequences around transients.  Measured on real 44.1 kHz music, it
  is neutral (segSNR/HF/side within 0.03 dB) but rarely active; it stays off
  by default.
- Add `set_window_hangover(n)` (0 = reference behaviour) and
  `window_types()` to inspect the window sequence chosen for the last
  encode.
- Extend `examples/vqf_validate` with `auto` and `hangover=N` options for
  A/B measurements.
- Re-quantise the long-frame global gain after the VQ against the residual
  that was actually coded (reference "requntize gain"), keeping the bark
  codes and only re-selecting one of the 256 gain codes.
- Weight the PPC pitch comb by `(lpc_env + 0.001)^0.1`, as the reference
  does, and raise the long-frame bark floor from 0.20 to 0.30.
- Real-music A/B (4 FLAC, 44.1 kHz stereo, long-only): +0.23 to +0.28 dB
  segSNR and +0.29 to +0.57 dB SNR at 80/96/128/160 kbit/s total, with
  better side SNR and LSD; FFmpeg decoding is unchanged.
- Measured and rejected: bark history for long frames (segSNR 21.7 -> 16.0
  dB at 96 kbit/s), the faithful long-frame perceptual weight (-14.4 dB),
  PPC shape/gain perceptual weighting, and bark floors other than 0.30.

### Validation

- Add `tools/validate_long_quality.py`, a reproducible long-frame A/B
  harness (JSON metrics per excerpt, `--compare` between two runs).

### Encoder performance

- Replace the naive O(N^2) transition MDCT with `FastMdct`: the 2N windowed
  samples are folded into two length-N vectors and transformed with two
  DCT-IVs (same coefficients to ~1.7e-8 relative error, ~3700x faster per
  transform at 44.1 kHz).  Transition frames no longer dominate the encode
  time, which unblocks window switching work.

## 2026.1.01 — 2026-12-08

Product version 2026.1.01.  The Cargo manifest uses `2026.1.1` because
SemVer forbids a leading zero in the patch component.

### Encoder performance

- Cache the per-frame-type VQ division plan and convert codebooks to `f32`
  once at encoder construction.
- Reuse VQ scratch buffers across Rayon workers and preselect 48 candidates
  per sign for long frames before the exhaustive pair search.  Short, Medium
  and PPC frames stay exhaustive.  The long-frame measured cost on real music
  is about 0.1-0.16 dB segSNR at 40/48/64/80 kbit/s per channel; the exact
  exhaustive path remains available in tests.
- Replace libm cosine/sine calls in the LPC autocorrelation and LPC-to-LSF
  root search with rotation recurrences.
- Precompute the PPC shape sampling positions per period code, avoiding the
  per-frame `ppc_extract_shape` loop, and precompute the PPC gain table.
- Precompute transition windows and reuse scratch buffers for LONG_START,
  LONG_STOP and LONG_MEDIUM.
- Add `examples/bench_encoder.rs` for repeatable 44.1 kHz encoder timing.
- Measured result: roughly 1.5-1.7x faster wall time at 40/48/64/80
  kbit/s per channel on the development machine.

## 1.0.0 — 2026-12-07

First stable release.

### Decoder and container

- Complete VQF container reader, metadata handling and packet framing.
- TwinVQ decoder for all nine standard modes, validated against FFmpeg.
- Non-standard 44.1 kHz / 64 and 80 kbit/s per channel extensions.

### Encoder

- Long, long-start, short, long-stop and only-medium frames.
- Reference-style long LPC from the MDCT power spectrum (lag window 0.02,
  gamma 0.95), reference-inspired short lifting analysis and Medium frames.
- Bark history for short frames and automatic Medium selection for low-rate
  modes (`set_auto_medium`).
- Experimental medium transition window types 4/5/6/7.
- Experimental legacy long LPC switch for real-music A/B validation.

### Validation

- Round-trip tests across all modes, mono and stereo.
- Quality tests for short, Medium, stereo separation and transitions.
- Real-music validation harness: `tools/validate_encoder.py`.

### Documentation

- Project author and website metadata.
- Updated usage guide, development notes and encoder improvement roadmap.

### Known limitations

- The reference perceptual quantiser is not ported yet.
- Medium transition windows are experimental.
- The 64 and 80 kbit/s/channel extensions are non-standard and not decodable
  by FFmpeg; they are kept for compatibility but are not the development
  focus.
- No optional headroom/limiter yet; hot material can still decode slightly
  above 1.0.
