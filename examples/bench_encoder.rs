//! Small, dependency-free encoder benchmark.
//!
//! Usage:
//!   bench_encoder [seconds] [kbit/s-per-channel ...]
//!
//! By default it encodes 2 seconds of deterministic 44.1 kHz stereo at
//! 40, 48, 64 and 80 kbit/s per channel and prints the best wall time out of
//! two runs.  Set `RAYON_NUM_THREADS` to control the parallel division search.

use std::env;
use std::time::Instant;

use twinvq::{VqfEncoder, VqfEncoderConfig};

fn make_signal(sample_rate: u32, seconds: f32) -> Vec<f32> {
    let samples = (sample_rate as f64 * seconds as f64).round() as usize;
    let mut output = Vec::with_capacity(samples * 2);
    let mut state = 0x1234_5678u32;
    for i in 0..samples {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = ((state >> 8) as i32 as f32 / i32::MAX as f32) * 0.03;
        let t = i as f32 / sample_rate as f32;
        let envelope = 0.5 + 0.5 * (2.0 * std::f32::consts::PI * 0.7 * t).sin();
        let left = 0.32 * (2.0 * std::f32::consts::PI * 440.0 * t).sin()
            + 0.18 * (2.0 * std::f32::consts::PI * 1_760.0 * t).sin()
            + noise;
        let right = 0.30 * (2.0 * std::f32::consts::PI * 660.0 * t).sin()
            + 0.12 * (2.0 * std::f32::consts::PI * 2_640.0 * t).sin()
            - noise;
        output.push((left * envelope).clamp(-1.0, 1.0));
        output.push((right * envelope).clamp(-1.0, 1.0));
    }
    output
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let seconds: f32 = args
        .first()
        .and_then(|value| value.parse().ok())
        .unwrap_or(2.0);
    let mut bitrates: Vec<u32> = args
        .iter()
        .skip(1)
        .filter_map(|value| value.parse().ok())
        .collect();
    if bitrates.is_empty() {
        bitrates = vec![40, 48, 64, 80];
    }

    let sample_rate = 44_100u32;
    let channels = 2u8;
    let pcm = make_signal(sample_rate, seconds);
    let audio_seconds = pcm.len() as f64 / (2 * sample_rate) as f64;

    println!(
        "audio: {audio_seconds:.3} s, {sample_rate} Hz, {channels} ch, RAYON_NUM_THREADS={}",
        env::var("RAYON_NUM_THREADS").unwrap_or_else(|_| "default".into())
    );

    for bitrate in bitrates {
        let mut best = f64::MAX;
        let mut best_bytes = 0usize;
        for _ in 0..2 {
            let mut encoder =
                VqfEncoder::new(VqfEncoderConfig::new(sample_rate, channels, bitrate))?;
            let start = Instant::now();
            let data = encoder.encode_interleaved(&pcm)?;
            let elapsed = start.elapsed().as_secs_f64();
            if elapsed < best {
                best = elapsed;
                best_bytes = data.len();
            }
        }
        let realtime = audio_seconds / best;
        println!(
            "{bitrate:3} kbit/s/ch: {best:8.3} s wall, {realtime:6.2}x realtime, {best_bytes:8} bytes"
        );
    }
    Ok(())
}
