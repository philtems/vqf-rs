#!/usr/bin/env python3
"""Long-frame quality A/B harness for the 44.1 kHz VQF encoder.

Encodes short excerpts of a FLAC corpus long-only, decodes them with the
crate and writes per-excerpt metrics as JSON.  Running it before and after a
change (with different labels) gives the segSNR / HF / side / LSD deltas used
in docs/encoder-improvements.txt.

Usage:
  python3 tools/validate_long_quality.py baseline
  # ... change the encoder ...
  python3 tools/validate_long_quality.py after
  # optional: compare two runs
  python3 tools/validate_long_quality.py --compare baseline after
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import validate_encoder as vq  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
EXE = ROOT / "target/release/examples/vqf_validate"
DEFAULT_CORPUS = Path("/home/tems/Musique/vqf-validation")
DEFAULT_OUT = Path("/tmp/opencode/vqf-long-quality")


def extract(source: Path, start: float, duration: float, target: Path) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    vq.run([
        "ffmpeg", "-v", "error", "-y",
        "-ss", f"{start:.3f}", "-t", f"{duration:.3f}", "-i", str(source),
        "-ac", "2", "-ar", "44100", "-f", "f32le", "-acodec", "pcm_f32le",
        str(target),
    ])


def run(label: str, corpus: Path, out: Path, duration: float, positions: list[float],
        bitrates: list[int]) -> Path:
    (out / "excerpts").mkdir(parents=True, exist_ok=True)
    (out / "decoded").mkdir(parents=True, exist_ok=True)
    subprocess.run(
        ["cargo", "build", "--release", "--example", "vqf_validate"],
        cwd=ROOT, check=True,
    )

    rows = []
    for source in sorted(corpus.glob("*.flac")):
        total = vq.ffprobe_duration(source)
        for position in positions:
            start = max(0.0, min(total - duration, total * position))
            tag = f"{source.stem.replace(' ', '_')[:18]}@{int(start)}"
            ref_path = out / "excerpts" / f"{tag}.f32"
            if not ref_path.exists():
                extract(source, start, duration, ref_path)
            reference = vq.load_f32(ref_path)
            for bitrate in bitrates:
                vqf_path = out / "decoded" / f"{label}_{tag}_br{bitrate}.vqf"
                raw_path = out / "decoded" / f"{label}_{tag}_br{bitrate}.f32"
                vq.run([
                    str(EXE), str(ref_path), str(vqf_path), str(raw_path),
                    str(bitrate),
                ])
                metrics = vq.compute_metrics(reference, vq.load_f32(raw_path))
                rows.append({
                    "excerpt": tag, "bitrate": bitrate,
                    "seg": metrics.seg_snr, "snr": metrics.snr,
                    "lsd": metrics.lsd,
                    "hf1": metrics.band_snr[4], "hf2": metrics.band_snr[5],
                    "side": metrics.side_snr, "mid": metrics.mid_snr,
                    "peak": metrics.peak, "clipped": metrics.clipped,
                    "corr": metrics.correlation,
                })

    path = out / f"{label}.json"
    path.write_text(json.dumps(rows, indent=1))
    print(f"\n== {label} averages ==")
    for bitrate in bitrates:
        selected = [row for row in rows if row["bitrate"] == bitrate]

        def avg(key: str) -> float:
            return float(np.mean([row[key] for row in selected]))

        print(
            f"br={bitrate} seg={avg('seg'):6.2f} snr={avg('snr'):6.2f} "
            f"HF2-4={avg('hf1'):6.2f} HF4-8={avg('hf2'):6.2f} "
            f"side={avg('side'):6.2f} lsd={avg('lsd'):5.3f} "
            f"peak={avg('peak'):4.2f} clip={avg('clipped'):5.1f}"
        )
    print(f"wrote {path}")
    return path


def compare(out: Path, before: str, after: str) -> None:
    left = json.loads((out / f"{before}.json").read_text())
    right = json.loads((out / f"{after}.json").read_text())
    index = {(row["excerpt"], row["bitrate"]): row for row in left}
    print(f"\n== {before} -> {after} ==")
    for row in right:
        old = index.get((row["excerpt"], row["bitrate"]))
        if old is None:
            continue
        print(
            f"{row['excerpt']:24s} br={row['bitrate']:3d} "
            f"seg {old['seg']:6.2f} -> {row['seg']:6.2f} ({row['seg']-old['seg']:+.2f}) "
            f"snr {old['snr']:6.2f} -> {row['snr']:6.2f} ({row['snr']-old['snr']:+.2f}) "
            f"lsd {row['lsd']-old['lsd']:+.3f}"
        )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("labels", nargs="*", help="run label (default: baseline)")
    parser.add_argument("--compare", nargs=2, metavar=("BEFORE", "AFTER"))
    parser.add_argument("--corpus", type=Path, default=DEFAULT_CORPUS)
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--duration", type=float, default=12.0)
    parser.add_argument("--positions", default="0.35,0.65")
    parser.add_argument("--bitrates", default="40,48,64,80")
    args = parser.parse_args()

    if not EXE.exists():
        print(f"missing {EXE}; build it with: cargo build --release --example vqf_validate",
              file=sys.stderr)
        return 2
    if not args.corpus.is_dir():
        print(f"corpus not found: {args.corpus}", file=sys.stderr)
        return 2

    args.out.mkdir(parents=True, exist_ok=True)
    positions = [float(value) for value in args.positions.split(",")]
    bitrates = [int(value) for value in args.bitrates.split(",")]
    for label in args.labels or ["baseline"]:
        run(label, args.corpus, args.out, args.duration, positions, bitrates)
    if args.compare:
        compare(args.out, *args.compare)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
