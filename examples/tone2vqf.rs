//! Writes a short sine tone as a VQF file.
//!
//! Usage: `cargo run --release --example tone2vqf -- output.vqf`

use std::env;
use std::f32::consts::PI;
use std::fs::File;

use twinvq::{VqfEncoder, VqfEncoderConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args().nth(1).unwrap_or_else(|| "tone.vqf".into());
    let sample_rate = 44_100u32;
    let channels = 2u8;
    let seconds = 2usize;
    let samples = seconds * sample_rate as usize;

    let mut encoder = VqfEncoder::new(VqfEncoderConfig::new(sample_rate, channels, 48))?;
    let mut pcm = Vec::with_capacity(samples * channels as usize);
    for i in 0..samples {
        let phase = 2.0 * PI * 440.0 * i as f32 / sample_rate as f32;
        let left = (phase.sin() * 0.35).clamp(-1.0, 1.0);
        let right = (phase.sin() * 0.30).clamp(-1.0, 1.0);
        pcm.push(left);
        pcm.push(right);
    }

    let data = encoder.encode_interleaved(&pcm)?;
    std::io::Write::write_all(&mut File::create(&path)?, &data)?;
    println!(
        "wrote {path}: {} Hz, {} channel(s), {} kbit/s/ch, {} bytes",
        sample_rate,
        channels,
        encoder.info().bit_rate_per_channel,
        data.len()
    );
    Ok(())
}
