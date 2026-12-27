//! Validation helper: raw f32 stereo -> VQF -> decoded raw f32.
//!
//! Usage:
//!   vqf_validate <input.f32> <output.vqf> <decoded.f32> <kbit/s-per-channel>
//!                [legacy] [auto] [hangover=N] [sidew=W] [hfw=W]
//!                [hfstart=HZ] [gain=G] [headroom=DB]
//!
//! `auto` enables transient-driven window switching and `hangover=N` extends
//! each detected attack by N short frames on top of the reference behaviour.
//!
//! The input and output are interleaved little-endian f32, 44.1 kHz stereo.

use std::io::Cursor;

use twinvq::{decode_vqf, VqfEncoder, VqfEncoderConfig};

fn read_f32(path: &str) -> Result<Vec<f32>, Box<dyn std::error::Error>> {
    let bytes = std::fs::read(path)?;
    if bytes.len() % 4 != 0 {
        return Err("raw f32 length is not a multiple of 4".into());
    }
    Ok(bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect())
}

fn write_f32(path: &str, samples: &[f32]) -> Result<(), Box<dyn std::error::Error>> {
    let mut bytes = Vec::with_capacity(samples.len() * 4);
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::write(path, bytes)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 5 {
        eprintln!(
            "usage: {} <input.f32> <output.vqf> <decoded.f32> <kbit/s-per-channel> \
             [legacy] [auto] [hangover=N] [sidew=W] [hfw=W] [hfstart=HZ] \
             [gain=G] [headroom=DB]",
            args[0]
        );
        std::process::exit(2);
    }
    let input = read_f32(&args[1])?;
    let bitrate: u32 = args[4].parse()?;
    let mut legacy = false;
    let mut auto = false;
    let mut hangover = 0u8;
    let mut side_weight = if matches!(bitrate, 40 | 48) { 1.5 } else { 1.0 };
    let mut hf_weight = if matches!(bitrate, 40 | 48) { 1.5 } else { 1.0 };
    let mut hf_start = 2000.0f32;
    let mut gain = 1.0f32;
    for option in &args[5..] {
        if option == "legacy" {
            legacy = true;
        } else if option == "auto" {
            auto = true;
        } else if let Some(value) = option.strip_prefix("hangover=") {
            hangover = value.parse()?;
        } else if let Some(value) = option.strip_prefix("sidew=") {
            side_weight = value.parse()?;
        } else if let Some(value) = option.strip_prefix("hfw=") {
            hf_weight = value.parse()?;
        } else if let Some(value) = option.strip_prefix("hfstart=") {
            hf_start = value.parse()?;
        } else if let Some(value) = option.strip_prefix("gain=") {
            gain = value.parse()?;
        } else if let Some(value) = option.strip_prefix("headroom=") {
            let db: f32 = value.parse()?;
            gain = 10.0f32.powf(-db / 20.0);
        } else {
            return Err(format!("unknown option: {option}").into());
        }
    }

    let mut encoder = VqfEncoder::new(VqfEncoderConfig::new(44_100, 2, bitrate))?;
    encoder.set_legacy_long_lpc(legacy);
    encoder.set_auto_window_switching(auto);
    encoder.set_window_hangover(hangover);
    encoder.set_perceptual_weights(side_weight, hf_weight, hf_start);
    encoder.set_input_gain(gain);
    let file = encoder.encode_interleaved(&input)?;
    std::fs::write(&args[2], &file)?;

    let decoded = decode_vqf(Cursor::new(file))?;
    let mut output = Vec::with_capacity(input.len());
    let frames = decoded.sample_count().min(input.len() / 2);
    for i in 0..frames {
        output.push(decoded.planes[0][i]);
        output.push(decoded.planes[1][i]);
    }
    write_f32(&args[3], &output)?;

    let peak_in = input.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let peak_out = output.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let switched = encoder.window_types().iter().filter(|&&w| w != 0).count();
    let frames = encoder.window_types().len();
    println!("{bitrate} {legacy} {peak_in:.6} {peak_out:.6} {switched}/{frames}");
    Ok(())
}
