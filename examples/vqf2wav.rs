//! Decode a VQF file to a 16-bit PCM WAV file.
//!
//! Usage: cargo run --release --example vqf2wav -- input.vqf output.wav

use std::env;
use std::fs::File;
use std::io::{BufWriter, Write};

use twinvq::VqfReader;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let input = args.next().ok_or("missing input VQF file")?;
    let output = args.next().ok_or("missing output WAV file")?;

    let file = File::open(input)?;
    let mut reader = VqfReader::new(file)?;
    let info = reader.info().clone();
    eprintln!("{info}");
    for (key, value) in reader.metadata().iter() {
        eprintln!("  {key}: {value}");
    }

    let audio = reader.decode_all()?;
    let frames = audio.sample_count();
    let channels = audio.channels as u16;
    let data_size = (frames * channels as usize * 2) as u32;

    let mut out = BufWriter::new(File::create(output)?);
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + data_size).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16u32.to_le_bytes())?; // fmt chunk size
    out.write_all(&1u16.to_le_bytes())?; // PCM
    out.write_all(&channels.to_le_bytes())?;
    out.write_all(&info.sample_rate.to_le_bytes())?;
    let byte_rate = info.sample_rate * channels as u32 * 2;
    out.write_all(&byte_rate.to_le_bytes())?;
    out.write_all(&(channels * 2).to_le_bytes())?; // block align
    out.write_all(&16u16.to_le_bytes())?; // bits per sample
    out.write_all(b"data")?;
    out.write_all(&data_size.to_le_bytes())?;

    for frame in 0..frames {
        for plane in &audio.planes {
            let sample = (plane[frame].clamp(-1.0, 1.0) * 32767.0).round() as i16;
            out.write_all(&sample.to_le_bytes())?;
        }
    }
    out.flush()?;
    Ok(())
}
