# Usage guide

twinvq 2026.1.04 — Philippe TEMESI, 2026 — <https://www.tems.be>

## Contents

- [Decode a whole file](#decode-a-whole-file)
- [Inspect the stream](#inspect-the-stream)
- [Read metadata](#read-metadata)
- [Decode packet by packet](#decode-packet-by-packet)
- [Decode into a caller-provided buffer](#decode-into-a-caller-provided-buffer)
- [Output format](#output-format)
- [Priming](#priming)
- [Encode a whole file](#encode-a-whole-file)
- [Track encoding progress](#track-encoding-progress)
- [Non-standard high-bitrate modes](#non-standard-high-bitrate-modes)
- [Encoder quality and limitations](#encoder-quality-and-limitations)
- [Errors](#errors)
- [Using the low-level decoder directly](#using-the-low-level-decoder-directly)

## Decode a whole file

The simplest entry point is `VqfReader::decode_all`.  It parses the header,
streams every packet through a fresh decoder, performs the two priming frames
and returns the audible samples:

```rust
use std::fs::File;
use twinvq::VqfReader;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let reader = VqfReader::new(File::open("audio.vqf")?)?;
    let audio = reader.decode_all()?;
    println!("{} samples/channel", audio.sample_count());
    Ok(())
}
```

`decode_vqf` is a shorthand for the same operation:

```rust
use std::fs::File;
use twinvq::decode_vqf;

let audio = decode_vqf(File::open("audio.vqf")?)?;
```

If the input is not seekable, that is fine: `VqfReader` only needs
`std::io::Read`.

## Inspect the stream

`VqfReader::info()` exposes the parsed `COMM` chunk and derived values:

```rust
use std::fs::File;
use twinvq::VqfReader;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let reader = VqfReader::new(File::open("audio.vqf")?)?;
let info = reader.info();

println!("sample rate:        {} Hz", info.sample_rate);
println!("channels:           {}", info.channels);
println!("total bitrate:      {} bit/s", info.bit_rate);
println!("bitrate/channel:    {} kbit/s", info.bit_rate_per_channel);
println!("samples/frame:      {}", info.frame_size);
println!("bits/frame:         {}", info.frame_bits);
println!("rate flag:          {}", info.rate_flag);
# Ok(())
# }
```

`VqfInfo::config()` returns the corresponding `TwinVqConfig`, and
`VqfReader::decoder()` builds a decoder with it.

## Read metadata

VQF files can carry four-character metadata chunks such as `NAME`, `AUTH`,
`GENR` and `(c) `.  Known tags use FFmpeg's friendly names:

```rust
use std::fs::File;
use twinvq::VqfReader;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let reader = VqfReader::new(File::open("audio.vqf")?)?;

if let Some(title) = reader.metadata().get("title") {
    println!("title: {title}");
}

for (key, value) in reader.metadata().iter() {
    println!("{key} = {value}");
}
# Ok(())
# }
```

Unknown tags are kept with their original four-character key.  `DSIZ` is
available as `"size"`.

## Decode packet by packet

Use `read_packet` + `decode_packet` when you want to control buffering or
process frames as soon as they are available:

```rust
use std::fs::File;
use twinvq::VqfReader;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let mut reader = VqfReader::new(File::open("audio.vqf")?)?;
let mut decoder = reader.decoder()?;
let mut packet = Vec::new();

while reader.read_packet(&mut packet)? {
    if let Some(frame) = decoder.decode_packet(&packet)? {
        // `None` is returned for the two priming packets.
        for ch in 0..frame.channels {
            let samples = frame.channel(ch).unwrap();
            // ... process `samples` ...
            let _ = samples;
        }
    }
}
# Ok(())
# }
```

`DecodedFrame` contains the number of channels, the number of samples per
channel and planar sample data:

```rust
# use twinvq::DecodedFrame;
# fn use_frame(frame: DecodedFrame) {
let left = frame.channel(0).unwrap();
let right = frame.channel(1);
# let _ = (left, right);
# }
```

## Decode into a caller-provided buffer

To avoid allocating a frame for every packet, use `decode_packet_into`.  The
buffer must hold `channels * frame_size` floats, laid out per channel:

```rust
use std::fs::File;
use twinvq::{DecodeStatus, VqfReader};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let mut reader = VqfReader::new(File::open("audio.vqf")?)?;
let mut decoder = reader.decoder()?;
let mut packet = Vec::new();

let mut out = vec![0.0f32; decoder.channels() * decoder.frame_size()];

while reader.read_packet(&mut packet)? {
    match decoder.decode_packet_into(&packet, &mut out)? {
        DecodeStatus::Priming => {}
        DecodeStatus::Decoded { samples } => {
            let left = &out[..samples];
            # let _ = left;
        }
    }
}
# Ok(())
# }
```

The left channel occupies `out[0..samples]`, the right channel (if present)
occupies `out[samples..2 * samples]`, and so on.

## Output format

Decoded frames are **planar `f32`**.  For stereo:

```text
data[0 .. samples]          = left channel
data[samples .. 2*samples]  = right channel
```

`DecodedAudio::interleaved()` returns `L, R, L, R, ...` instead.  Values are
normally in `[-1, 1]`; corrupt or synthetic streams can exceed that range, so
clamp before converting to integer PCM.

The `vqf2wav` example converts to 16-bit PCM and writes a RIFF/WAVE file.

## Priming

TwinVQ needs two frames of history before the first useful output.  The
decoder reproduces FFmpeg's behaviour:

* the first two packets return `DecodeStatus::Priming` / `Ok(None)`,
* all later packets return one full frame.

`VqfReader::decode_all` discards the priming frames automatically.

## Encode a whole file

`VqfEncoder` writes a complete VQF container.  Bitrate is expressed per
channel, exactly like the `COMM` chunk:

```rust
use twinvq::{VqfEncoder, VqfEncoderConfig};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let config = VqfEncoderConfig::new(44_100, 2, 48); // 44.1 kHz stereo, 48 kbit/s/ch
let mut encoder = VqfEncoder::new(config)?;

// Interleaved PCM: L, R, L, R, ...
let interleaved = vec![0.0f32; 44_100 * 2];
let file = encoder.encode_interleaved(&interleaved)?;
std::fs::write("audio.vqf", file)?;
# Ok(())
# }
```

Planar input is accepted as one slice per channel:

```rust
use twinvq::{VqfEncoder, VqfEncoderConfig};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let mut encoder = VqfEncoder::new(VqfEncoderConfig::new(8000, 1, 8))?;
let left = vec![0.0f32; 8000];
let file = encoder.encode_planar(&[&left])?;
# let _ = file;
# Ok(())
# }
```

One-shot helpers are also available:

```rust
use twinvq::{encode_vqf, encode_vqf_planar, VqfEncoderConfig};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let config = VqfEncoderConfig::new(22050, 1, 24);
let samples = vec![0.0f32; 22_050];
let file = encode_vqf(config, &samples)?;
# let _ = file;
# Ok(())
# }
```

Metadata can be attached before encoding:

```rust
# use twinvq::{VqfEncoder, VqfEncoderConfig};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
let mut encoder = VqfEncoder::new(VqfEncoderConfig::new(8000, 1, 8))?;
encoder.metadata_mut().insert("title", "My track");
encoder.metadata_mut().insert("AUTH", "Artist");
let file = encoder.encode_interleaved(&[0.0; 1000])?;
# let _ = file;
# Ok(())
# }
```

The input is zero-padded to a whole frame.  The decoder also discards two
priming frames, so a decoded file contains `ceil(input_samples / frame_size)
* frame_size` samples per channel.  The frame size is exposed as
`VqfEncoder::frame_size`.

## Headroom

The encoder can attenuate its input before encoding, which avoids decoded
peaks above full scale on hot material.  The gain is not restored by the
decoder:

```rust
use twinvq::{VqfEncoder, VqfEncoderConfig};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let mut encoder = VqfEncoder::new(VqfEncoderConfig::new(44_100, 2, 48))?;
encoder.set_headroom_db(6.0); // about 0.5x amplitude
let samples = vec![0.0f32; 44_100 * 2];
let file = encoder.encode_interleaved(&samples)?;
# let _ = file;
# Ok(())
# }
```

`set_input_gain(0.5)` is the linear equivalent.  The default is `1.0`, so
existing behaviour is unchanged.

## Track encoding progress

`VqfEncoder` can report progress through a callback.  The callback runs on the
encoding thread after every frame, so keep it cheap:

```rust
use twinvq::{VqfEncoder, VqfEncoderConfig};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let mut encoder = VqfEncoder::new(VqfEncoderConfig::new(44_100, 2, 48))?;
let interleaved = vec![0.0f32; 44_100 * 2];

let mut last_reported = -1.0;
let file = encoder.encode_interleaved_with_progress(&interleaved, |progress| {
    let fraction = progress.fraction();
    if fraction - last_reported >= 0.01 {
        last_reported = fraction;
        println!("{:>5.1}%", fraction * 100.0);
    }
})?;
# let _ = file;
# Ok(())
# }
```

`EncodeProgress` exposes:

* `phase`: `Preparing`, `Encoding` or `Finalizing`,
* `frames_done` / `frames_total`: every frame, including the two priming
  frames,
* `audio_frames_done` / `audio_frames_total`: frames carrying input audio,
* `samples_done()`: input samples per channel encoded so far,
* `fraction()`: monotonic overall progress in `[0, 1]`,
* `audio_fraction()`: progress ignoring the priming frames.

The input is zero-padded to a whole frame, so the final frame may encode more
samples than the input; `samples_done()` is clamped to the real input length.
For an empty input, `fraction()` is `1.0`.

For a GUI, run the encoder on a worker thread and forward snapshots over a
channel, or update an `Arc<AtomicU64>` from the callback.  The callback is
always invoked from the thread that called the encoder; events are never
emitted concurrently.

`encode_planar_with_progress` and `encode_interleaved_to_with_progress`
provide the same reporting for the other input forms.

## Non-standard high-bitrate modes

In addition to the nine standard VQF modes, this crate accepts 64 and
80 kbit/s/channel at 44.1 kHz:

```rust
use twinvq::VqfEncoderConfig;

# fn main() {
let config = VqfEncoderConfig::new(44_100, 2, 64); // 128 kbit/s stereo
# let _ = config;
# }
```

These modes reuse the 44.1 kHz/48 kbit/s tables and codebooks.  The extra bits
produce more spectral divisions with shorter vectors.  They are an extension
of this crate, not part of the VQF format: FFmpeg and other VQF players reject
the resulting files.  Mono and stereo are both supported.  The nine standard
modes are unaffected in both decoding and encoding.

The 64 and 80 kbit/s/channel extensions are kept for compatibility, but they
are not the development focus.  Prefer the standard 40 and 48 kbit/s/channel
modes for new files.

## Encoder quality and limitations

The encoder is a self-contained implementation:

* it supports long, long-start, short, long-stop and only-medium frames;
* it uses the decoder's own mode tables, permutations and codebooks;
* long frames use an LPC envelope computed from the MDCT power spectrum
  (0.02 lag window, gamma 0.95), converted to LSFs;
* short frames use a lifting analysis that inverts the decoder's short
  synthesis; Medium frames use a half-length MDCT per medium sub-block;
* it applies a bark-band envelope, a bark history for short frames, and a
  periodic-component (PPC) stage on long frames;
* the main-codebook search is exhaustive but the outer analysis is not
  rate-distortion optimised.

Files are valid and decode correctly.  The encoder is not bit-identical to the
original NTT VQF encoder, and the perceptual quantiser from the reference is
not ported yet, but the standard 44.1 kHz modes now have good measured quality.
All nine standard VQF sample-rate/bitrate modes are supported in mono and
stereo, along with the non-standard 64 and 80 kbit/s/channel modes described
above.  The Medium transition window types are experimental.

FFmpeg's VQF demuxer requests one packet past the end of the file and may log
`Error during demuxing: Input/output error` after the final packet.  This is
an FFmpeg demuxer quirk, not a malformed file: all audio frames are decoded
and the process exits successfully.

## Errors

All fallible operations return `twinvq::Result<T>` (`twinvq::Error`):

* `Error::Io` — I/O failure while reading,
* `Error::InvalidData` — malformed container or packet,
* `Error::UnsupportedMode` — unsupported sample-rate/bitrate combination,
* `Error::PacketTooSmall` — the packet is shorter than the decoder's block
  alignment,
* `Error::OutputBufferTooSmall` — caller-provided buffer is too small,
* `Error::Truncated` — unexpected end of the stream.

## Using the low-level decoder directly

If you already have VQF packets in FFmpeg's framing, you can skip `VqfReader`:

```rust
use twinvq::{TwinVqConfig, TwinVqDecoder};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
// 44.1 kHz stereo, 96 kbit/s total (48 kbit/s/channel).
let mut decoder = TwinVqDecoder::new(TwinVqConfig::new(44_100, 2, 96_000))?;
# let packet: &[u8] = &[];
let frame = decoder.decode_packet(packet)?;
# let _ = frame;
# Ok(())
# }
```

Each packet must use the same framing as FFmpeg's VQF demuxer: a one-byte
skip count, a one-byte carry from the previous frame, then the packed frame
bits.  See [VQF format notes](vqf-format.md) for details.  `VqfReader`
produces exactly this format.
