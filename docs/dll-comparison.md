# Comparison with the NTT encoder `tvqenc.dll`

This document summarizes the comparison between `decompile/tvqenc.dll.c` (Hex-Rays
decompilation of `decompile/tvqenc.dll`) and our Rust encoder.  The archive
`original/libtvqe.a` contains the same objects with their C++ symbols: it
serves as a table of contents for locating the DLL functions.

The DLL is the NTT VQF encoder "ENC2.3.1.02".  It accepts two stream
versions:

* `TWIN97012000` (version 0), compatible with our crate and FFmpeg;
* `TWIN00052200` (version 1), which enables an additional chain
  (`fb_categorize`, `enc_fg_envelope`, `fbc_count_bits`, `fb_extract_bg_part`,
  `re_enc_fg_envelope`, `post_process`) and different stereo processing.
  This is not the same bitstream as the standard VQF modes: our decoder
  (FFmpeg port) does not read these additional fields.  We therefore did not
  attempt to reproduce it.

## Function correspondence

| DLL / `libtvqe.a` | Role | Our encoder |
|---|---|---|
| `TvqEncodeFrame` | entry point, M/S, orchestration | `encode_planes_with_progress` |
| `tf_pre_process` / `mchkat48` / `get_wty` | attack detection and windowing | `AttackDetector`, `WindowSelector` |
| `tf_time2freq` | analysis MDCT | `FastMdct`, `analyze_*_frame` |
| `enc_lpc_spectrum` / `getalf` / `lsp_encw` / `relspwed` | LPC/LSP | `lpc_lsf_from_spectrum_mode`, `quantize_lsp` |
| `enc_pitch` / `wvq_pitch` | PPC: comb, shape, gain | PPC step of `analyze_frame` |
| `enc_bark_env` / `fwpred` / `fwclvq` / `fw_sear` | bark envelope: normalization, weights, VQ, `use_hist` bit | `choose_bark` |
| `enc_gain_t` / `enc_gain` / `enc_gaim` | global gain and sub-gains | gain codes + sub-gains |
| `tf_perceptual_model` | perceptual weighting | `long_perceptual_weight` (measured approximation) |
| `tf_quantize_spectrum` / `vq_pn*` / `sear_ch` / `sear_x` / `opt_gain` / `enc_gair` | main VQ, prescreening, gain requantization | `quantize_subvectors_preselect`, gain requantization after VQ |
| `fb_categorize` & co. | version 1 extensions | not applicable to the standard bitstream |

## What the DLL does differently

### Bark envelope

The DLL's `enc_lpc_spectrum` chain first computes a time-domain LPC
(MDCT windowing, autocorrelation, cepstrum/`cep2alf`, `lsp_encw`), whereas
our encoder uses LPC from the MDCT power spectrum.  The
measurements already present in `docs/encoder-improvements.txt` (§2.11) show
that our spectral choice is clearly better on our tests; we have kept it.

However, `enc_bark_env` contains two directly reusable ideas that are
compatible with the standard bitstream:

1. **Weighting bark bands by LPC rather than by target energy.**
   The DLL computes `pwt = 1/sqrt(lpc_spectrum)`, then a per-band average `bwt`,
   and raises this weight in `fwvq` (`prcpt = 0.4`).  Since its `lpc_spectrum`
   is the inverse of our envelope, this corresponds to a gentle power of
   our `lpc_env`.  An exhaustive tuning over the 44,1 kHz modes gave an
   optimum around `lpc_env^0.15` (band averages), with no energy floor.
   This is what produced the main gain below.
2. **Searching for the `use_hist` bit on long frames.**  `fwclvq` tries
   `use_hist = 0` and `use_hist = 1` (prediction `0,72 * raw + 0,28 * hist + 1`
   in the decoder) and keeps the better of the two.  Our encoder always wrote
   `0` on long frames.  The catch is the ordering of the decoder's history:
   `dec_bark_env` stores raw values in interleaved band order
   (`i * bark_n_coef + j`), with history initialized to zero
   (unlike the three `0.1` values on the short path).  By reproducing this
   state exactly, the bit search works and improves the results; the
   bit is now actually written in `write_frame` for long
   frames.

### Other differences noted, not yet adopted

* **PPC**: the DLL normalizes the shape target in the spectral domain and
  couples the shape VQ to the PPC gain using the LPC weights; our PPC step
  uses a comb weighted by `(lpc_env + 0.001)^0.1` and an unweighted shape
  VQ.  Previous weighting trials had not produced a net
  gain, but a faithful reproduction of `wvq_pitch` + `opt_gain_p` remains
  a lead if we want to rework low/bass sounds and voice.
* **LSP**: `lsp_encw`/`relspwed` minimize a weighted LSF distance
  (`dist_lsp`) and check the minimum spacing (`check_lsp`), whereas our
  exhaustive search minimizes the squared LSF error and then reorders.  A
  weighting of the LSFs (spectrum edges and split boundaries) is a low-risk
  lead.
* **Main VQ**: `vq_pn` preselects `N_CAN` candidates (16 by default
  in the DLL, configurable) with a score incorporating `OFFSET_GAIN = 1.3` and
  the added PPC signal, then requantizes the gain (`opt_gain`/`enc_gair`).  We
  already do gain requantization after VQ and keep 48/64
  candidates per sign; our prescreening is more generous.  What remains is to
  compare the exact score and CPU cost on the extended modes.
* **Short / Medium frames**: the DLL applies the same `enc_bark_env`
  machinery (prediction `0.4` / `0.35`, LPC weights) to all frame
  types.  Our short and Medium paths were tuned separately
  (`target scale 1.2`, floors, etc.) and were not modified here; a
  generalization of LPC weighting and `use_hist` to Medium is a
  natural lead.
* **Perceptual model**: DLL version 1 changes the constants
  (`pow(..., 0.5)` instead of `3.0` in some paths) but remains tied to
  the entire preprocessing and normalization chain; partial porting
  trials (§2.17 f) were negative, to be revisited only as a whole.

## Measurements after adopting the bark ideas

A/B on the 4 stereo 44,1 kHz FLAC files from the `validate_long_quality.py`
corpus, 8 s excerpt at 35 %, long-only, our internal decoder (identical to
FFmpeg on the same stream).  Baseline = version 2026.1.04 before the change.

| bitrate/channel | segSNR | overall SNR | HF 2-4 kHz | HF 4-8 kHz | side | LSD |
|---|---:|---:|---:|---:|---:|---:|
| 40 kb/s | 21,53 → **22,02** (+0,49) | 20,54 → **20,98** (+0,44) | 12,65 → **12,97** | 7,59 → **7,86** | 15,98 → **16,25** | 9,445 → **8,939** |
| 48 kb/s | 23,07 → **23,56** (+0,49) | 22,03 → **22,49** (+0,46) | 14,19 → **14,46** | 9,44 → **9,55** | 17,43 → **17,70** | 9,167 → **8,650** |
| 64 kb/s | 25,78 → **26,34** (+0,56) | 24,67 → **25,21** (+0,54) | 16,82 → **17,11** | 11,60 → **11,65** | 19,14 → **19,37** | 8,296 → **8,018** |
| 80 kb/s | 27,82 → **28,43** (+0,61) | 26,58 → **27,34** (+0,76) | 19,10 → **19,43** | 14,31 → **14,41** | 21,01 → **21,19** | 7,510 → **7,289** |

All indicators improve; the multi-tone synthetic test
`long_music_lpc_at_44khz` remains above its thresholds, and the
`cargo test --release` tests (including extended modes and transitions)
pass.
