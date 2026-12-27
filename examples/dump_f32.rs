//! Decode a VQF file and write interleaved 32-bit float little-endian PCM.
//!
//! Usage: cargo run --release --example dump_f32 -- input.vqf output.f32

use std::env;
use std::fs::File;
use std::io::{BufWriter, Write};

use twinvq::VqfReader;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let input = args.next().ok_or("missing input VQF file")?;
    let output = args.next().ok_or("missing output raw file")?;

    let file = File::open(input)?;
    let mut reader = VqfReader::new(file)?;
    eprintln!("{}", reader.info());
    let audio = reader.decode_all()?;

    let mut out = BufWriter::new(File::create(output)?);
    for frame in 0..audio.sample_count() {
        for plane in &audio.planes {
            out.write_all(&plane[frame].to_le_bytes())?;
        }
    }
    out.flush()?;
    Ok(())
}
