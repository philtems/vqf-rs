#!/usr/bin/env python3
"""Real-music validation harness for the 44.1 kHz VQF encoder.

It extracts short excerpts from a FLAC corpus, encodes them at 40/48/64/80
kbit/s per channel (80/96/128/160 total stereo), compares the new spectral
long LPC with the legacy time-domain LPC, and writes a CSV report plus WAV
files for listening.

The 40/48 kbit/s modes are standard VQF and are also decoded with FFmpeg.
The 64/80 kbit/s modes are crate-specific extensions and are decoded only by
this crate.
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import os
import shutil
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

import numpy as np

RATE = 44_100
CHANNELS = 2
BANDS = [
    (20, 250),
    (250, 500),
    (500, 1_000),
    (1_000, 2_000),
    (2_000, 4_000),
    (4_000, 8_000),
    (8_000, 16_000),
    (16_000, 22_050),
]


def run(cmd: list[str], *, check: bool = True) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, check=check, stdout=subprocess.PIPE, stderr=subprocess.PIPE)


def load_f32(path: Path) -> np.ndarray:
    data = np.fromfile(path, dtype="<f4")
    if data.size % CHANNELS:
        data = data[: data.size - (data.size % CHANNELS)]
    return data.reshape(-1, CHANNELS).astype(np.float64)


def signal_energy(x: np.ndarray) -> float:
    return float(np.sum(x * x))


def snr_db(reference: np.ndarray, decoded: np.ndarray) -> float:
    n = min(len(reference), len(decoded))
    r = reference[:n]
    d = decoded[:n]
    return 10.0 * math.log10((signal_energy(r) + 1e-30) / (signal_energy(r - d) + 1e-30))


def segmental_snr(reference: np.ndarray, decoded: np.ndarray, frame_ms: float = 20.0,
                  floor_db: float = -60.0) -> float:
    n = min(len(reference), len(decoded))
    r = reference[:n]
    d = decoded[:n]
    frame = max(1, int(RATE * frame_ms / 1000.0))
    values = []
    floor = 10.0 ** (floor_db / 20.0)
    for start in range(0, n - frame + 1, frame):
        rr = r[start:start + frame]
        dd = d[start:start + frame]
        if np.sqrt(float(np.mean(rr * rr))) < floor:
            continue
        values.append(10.0 * math.log10((signal_energy(rr) + 1e-30) / (signal_energy(rr - dd) + 1e-30)))
    return float(np.mean(values)) if values else float("nan")


def log_spectral_distance(reference: np.ndarray, decoded: np.ndarray,
                          size: int = 2048, hop: int = 512) -> float:
    n = min(len(reference), len(decoded))
    window = np.hanning(size)
    distances = []
    for ch in range(CHANNELS):
        r = reference[:n, ch]
        d = decoded[:n, ch]
        for start in range(0, n - size + 1, hop):
            rr = np.fft.rfft(r[start:start + size] * window)
            dd = np.fft.rfft(d[start:start + size] * window)
            if np.sum(np.abs(rr) ** 2) < 1e-12:
                continue
            ratio = (np.abs(rr) + 1e-12) / (np.abs(dd) + 1e-12)
            distances.append(float(np.sqrt(np.mean((20.0 * np.log10(ratio)) ** 2))))
    return float(np.mean(distances)) if distances else float("nan")


def band_snr(reference: np.ndarray, decoded: np.ndarray, low: float, high: float) -> float:
    n = min(len(reference), len(decoded))
    r = reference[:n]
    d = decoded[:n]
    size = 4096
    window = np.hanning(size)
    signal = 0.0
    noise = 0.0
    freqs = np.fft.rfftfreq(size, 1.0 / RATE)
    mask = (freqs >= low) & (freqs < high)
    for ch in range(CHANNELS):
        for start in range(0, n - size + 1, size // 2):
            rr = np.fft.rfft(r[start:start + size, ch] * window)[mask]
            dd = np.fft.rfft(d[start:start + size, ch] * window)[mask]
            signal += float(np.sum(np.abs(rr) ** 2))
            noise += float(np.sum(np.abs(rr - dd) ** 2))
    return 10.0 * math.log10((signal + 1e-30) / (noise + 1e-30))


def stereo_metrics(reference: np.ndarray, decoded: np.ndarray) -> tuple[float, float, float]:
    n = min(len(reference), len(decoded))
    r = reference[:n]
    d = decoded[:n]
    r_mid = (r[:, 0] + r[:, 1]) * 0.5
    r_side = (r[:, 0] - r[:, 1]) * 0.5
    d_mid = (d[:, 0] + d[:, 1]) * 0.5
    d_side = (d[:, 0] - d[:, 1]) * 0.5
    mid = 10.0 * math.log10((signal_energy(r_mid) + 1e-30) / (signal_energy(r_mid - d_mid) + 1e-30))
    side = 10.0 * math.log10((signal_energy(r_side) + 1e-30) / (signal_energy(r_side - d_side) + 1e-30))
    correlation = float(np.corrcoef(r[:, 0], d[:, 0])[0, 1])
    return mid, side, correlation


@dataclass
class Metrics:
    snr: float
    seg_snr: float
    lsd: float
    band_snr: list[float]
    peak: float
    clipped: int
    mid_snr: float
    side_snr: float
    correlation: float


def compute_metrics(reference: np.ndarray, decoded: np.ndarray) -> Metrics:
    n = min(len(reference), len(decoded))
    r = reference[:n]
    d = decoded[:n]
    bands = [band_snr(r, d, low, high) for low, high in BANDS]
    mid, side, corr = stereo_metrics(r, d)
    return Metrics(
        snr=snr_db(r, d),
        seg_snr=segmental_snr(r, d),
        lsd=log_spectral_distance(r, d),
        band_snr=bands,
        peak=float(np.max(np.abs(d))) if d.size else 0.0,
        clipped=int(np.sum(np.abs(d) > 1.0)),
        mid_snr=mid,
        side_snr=side,
        correlation=corr,
    )


def write_wav(path: Path, samples: np.ndarray) -> None:
    from scipy.io import wavfile

    path.parent.mkdir(parents=True, exist_ok=True)
    # 32-bit float WAV: no clipping of hot legacy decodes, which keeps the
    # A/B listening comparison fair.
    wavfile.write(path, RATE, samples.astype(np.float32))


def ffprobe_duration(path: Path) -> float:
    proc = run([
        "ffprobe", "-v", "error", "-show_entries", "format=duration",
        "-of", "json", str(path),
    ])
    return float(json.loads(proc.stdout)["format"]["duration"])


def extract_excerpt(source: Path, start: float, duration: float, target: Path) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    run([
        "ffmpeg", "-v", "error", "-y",
        "-ss", f"{start:.3f}", "-t", f"{duration:.3f}", "-i", str(source),
        "-ac", str(CHANNELS), "-ar", str(RATE),
        "-f", "f32le", "-acodec", "pcm_f32le", str(target),
    ])


def ffmpeg_decode(vqf: Path, target: Path) -> bool:
    proc = subprocess.run([
        "ffmpeg", "-v", "error", "-y", "-i", str(vqf),
        "-f", "f32le", "-acodec", "pcm_f32le", str(target),
    ], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    return target.exists() and target.stat().st_size > 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--corpus", type=Path, default=Path("/home/tems/Musique/vqf-validation"))
    parser.add_argument("--out", type=Path, default=Path("/tmp/opencode/vqf-validation"))
    parser.add_argument("--duration", type=float, default=15.0)
    parser.add_argument("--positions", type=str, default="0.25,0.65")
    parser.add_argument("--bitrates", type=str, default="40,48,64,80")
    parser.add_argument("--wav", action="store_true", help="write WAV files for listening")
    args = parser.parse_args()

    if not args.corpus.is_dir():
        print(f"corpus not found: {args.corpus}", file=sys.stderr)
        return 2
    args.out.mkdir(parents=True, exist_ok=True)
    excerpts_dir = args.out / "excerpts"
    decoded_dir = args.out / "decoded"
    wav_dir = args.out / "wav"
    excerpts_dir.mkdir(parents=True, exist_ok=True)
    decoded_dir.mkdir(parents=True, exist_ok=True)
    wav_dir.mkdir(parents=True, exist_ok=True)

    print("building validation example...", flush=True)
    run(["cargo", "build", "--release", "--example", "vqf_validate"], check=True)

    positions = [float(value) for value in args.positions.split(",")]
    bitrates = [int(value) for value in args.bitrates.split(",")]
    rows = []
    files = sorted(args.corpus.glob("*.flac"))
    if not files:
        print(f"no FLAC files in {args.corpus}", file=sys.stderr)
        return 2

    for source in files:
        duration = ffprobe_duration(source)
        base = source.stem.replace(" ", "_").replace("/", "_")
        for position in positions:
            start = max(0.0, min(duration - args.duration, duration * position))
            if start <= 0.0 and duration <= args.duration + 1.0:
                pass
            tag = f"{base}@{int(start):04d}"
            reference_path = excerpts_dir / f"{tag}.f32"
            if not reference_path.exists():
                print(f"extract {source.name} @ {start:.1f}s", flush=True)
                extract_excerpt(source, start, args.duration, reference_path)
            reference = load_f32(reference_path)

            for bitrate in bitrates:
                for legacy in (False, True):
                    version = "legacy" if legacy else "spectral"
                    stem = f"{tag}_br{bitrate}_{version}"
                    vqf_path = decoded_dir / f"{stem}.vqf"
                    raw_path = decoded_dir / f"{stem}.f32"
                    cmd = [
                        "cargo", "run", "--release", "--example", "vqf_validate", "--",
                        str(reference_path), str(vqf_path), str(raw_path), str(bitrate),
                    ]
                    if legacy:
                        cmd.append("legacy")
                    print(f"  encode {tag} br={bitrate} {version}", flush=True)
                    run(cmd)
                    decoded = load_f32(raw_path)
                    metrics = compute_metrics(reference, decoded)
                    base_row = {
                        "file": source.name,
                        "excerpt": tag,
                        "start_s": start,
                        "bitrate_per_channel": bitrate,
                        "bitrate_total": bitrate * 2,
                        "lpc": version,
                        "decoder": "crate",
                        "snr_db": metrics.snr,
                        "seg_snr_db": metrics.seg_snr,
                        "lsd": metrics.lsd,
                        "peak": metrics.peak,
                        "clipped": metrics.clipped,
                        "mid_snr_db": metrics.mid_snr,
                        "side_snr_db": metrics.side_snr,
                        "corr_l": metrics.correlation,
                    }
                    for (low, high), value in zip(BANDS, metrics.band_snr):
                        base_row[f"band_{low}_{high}"] = value
                    rows.append(base_row)

                    if bitrate in (40, 48):
                        ff_path = decoded_dir / f"{stem}_ffmpeg.f32"
                        if ffmpeg_decode(vqf_path, ff_path):
                            ff_decoded = load_f32(ff_path)
                            ff_metrics = compute_metrics(reference, ff_decoded)
                            ff_row = dict(base_row)
                            ff_row["decoder"] = "ffmpeg"
                            ff_row["snr_db"] = ff_metrics.snr
                            ff_row["seg_snr_db"] = ff_metrics.seg_snr
                            ff_row["lsd"] = ff_metrics.lsd
                            ff_row["peak"] = ff_metrics.peak
                            ff_row["clipped"] = ff_metrics.clipped
                            ff_row["mid_snr_db"] = ff_metrics.mid_snr
                            ff_row["side_snr_db"] = ff_metrics.side_snr
                            ff_row["corr_l"] = ff_metrics.correlation
                            for (low, high), value in zip(BANDS, ff_metrics.band_snr):
                                ff_row[f"band_{low}_{high}"] = value
                            rows.append(ff_row)
                            if args.wav:
                                write_wav(wav_dir / tag / f"br{bitrate}_{version}_ffmpeg.wav", ff_decoded)
                        if args.wav:
                            write_wav(wav_dir / tag / f"br{bitrate}_{version}.wav", decoded)
                    elif args.wav:
                        write_wav(wav_dir / tag / f"br{bitrate}_{version}.wav", decoded)

            if args.wav:
                write_wav(wav_dir / tag / "reference.wav", reference)

    report = args.out / "report.csv"
    fieldnames = list(rows[0].keys()) if rows else []
    with report.open("w", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fieldnames)
        writer.writeheader()
        writer.writerows(rows)

    # Summary: mean over excerpts, per bitrate / LPC / decoder.
    summary = {}
    for row in rows:
        key = (row["bitrate_total"], row["lpc"], row["decoder"])
        summary.setdefault(key, []).append(row)
    print("\nSummary (mean over excerpts)")
    print("total  lpc       decoder   segSNR    LSD    HF-SNR(2-8k)  sideSNR  peak")
    for (total, lpc, decoder), group in sorted(summary.items()):
        def mean(key: str) -> float:
            values = [row[key] for row in group if not math.isnan(row[key])]
            return float(np.mean(values)) if values else float("nan")
        hf = np.mean([row["band_2000_4000"] for row in group] + [row["band_4000_8000"] for row in group])
        print(
            f"{total:5}  {lpc:9} {decoder:8}  {mean('seg_snr_db'):6.2f}  {mean('lsd'):6.2f}  "
            f"{hf:10.2f}  {mean('side_snr_db'):7.2f}  {mean('peak'):5.2f}"
        )
    print(f"\nCSV: {report}")
    if args.wav:
        print(f"WAV: {wav_dir}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
