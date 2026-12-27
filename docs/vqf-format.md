# VQF format notes

This page summarises the parts of the VQF container and packet framing that
`twinvq` implements.  It is not a complete codec specification.

## File header

A VQF file starts with:

| Offset | Size | Meaning |
|-------:|-----:|---------|
| 0      | 4    | ASCII `TWIN` |
| 4      | 8    | Version / encoder identification, for example `97012000` |
| 12     | 4    | Header size, big-endian `u32` |
| 16     | ...  | Chunks until the `DATA` marker |

The reader only requires the `TWIN` signature; the eight-byte version string
is preserved by the file but not interpreted.

## Chunks

Each chunk has a four-byte tag followed by a big-endian `u32` payload length:

```text
tag[4] length_be32 payload[length]
```

The `DATA` marker is special: it is only a four-byte tag and has no length
field.  Audio bytes start immediately after it.

The header size counts the chunk headers and payloads before `DATA`.  The
`DATA` tag itself is not counted, which is why the original FFmpeg demuxer
reads it after the remaining header size reaches zero.

### `COMM`

The `COMM` chunk is mandatory and contains at least 12 bytes:

| Offset | Size | Meaning |
|-------:|-----:|---------|
| 0      | 4    | Channel count minus one, big-endian |
| 4      | 4    | Total bitrate in kbit/s |
| 8      | 4    | Sample-rate flag |

The sample-rate flag is normally 8, 11, 16, 22 or 44:

| Flag | Sample rate |
|-----:|------------:|
| 8    | 8 kHz |
| 11   | 11.025 kHz |
| 16   | 16 kHz |
| 22   | 22.05 kHz |
| 44   | 44.1 kHz |

The bitrate per channel, used to select the TwinVQ mode, is
`total_kbit_s / channels` (integer division), exactly as in FFmpeg.

These 12 bytes are also what FFmpeg calls the TwinVQ `extradata`.

### Metadata

Other chunks are exposed as metadata.  Known tags use friendly keys:

| Tag | Key |
|-----|-----|
| `(c) ` | `copyright` |
| `ARNG` | `arranger` |
| `AUTH` | `author` |
| `BAND` | `band` |
| `CDCT` | `conductor` |
| `COMT` | `comment` |
| `FILE` | `filename` |
| `GENR` | `genre` |
| `LABL` | `publisher` |
| `MUSC` | `composer` |
| `NAME` | `title` |
| `NOTE` | `note` |
| `PROD` | `producer` |
| `PRSN` | `personnel` |
| `REMX` | `remixer` |
| `SING` | `singer` |
| `TRCK` | `track` |
| `WORD` | `words` |

`DSIZ` (compressed data size) is exposed as `size`.  `YEAR`, `ENCD`, `EXTR`,
`_YMH`, `_NTT` and `_ID3` are skipped.  Unknown tags are kept verbatim.

## Packet framing

VQF audio is a continuous bitstream.  Frame `n` starts at bit
`n * frame_bits`, where:

```text
frame_bits = total_bit_rate * samples_per_frame / sample_rate
```

`frame_bits` is **not** byte-aligned, so a frame can begin in the middle of a
byte.  The demuxer emits one packet per frame with this layout:

```text
byte 0:  8 - remaining_bits
byte 1:  last_frame_bits (the carry byte from the previous packet)
byte 2:  payload
```

* `remaining_bits` is the number of unused bits at the end of the previous
  frame, in the range 0..7.
* `last_frame_bits` is the last payload byte of the previous packet.  It is
  repeated so the decoder can read the first bits of the new frame from it.
* The payload length is
  `ceil((frame_bits - remaining_bits) / 8)` bytes.

The decoder reads byte 0, skips that many bits starting at byte 1, and then
reads the frame.  The first packet uses `8, 0` and the frame starts at byte 2
of the packet.

`VqfReader::read_packet` produces packets in this exact format.
`TwinVqDecoder` expects them.  A bare TwinVQ frame without the two-byte prefix
is not accepted.

## Frame types

The first four bits of each frame are the window type, which selects the
TwinVQ frame type:

| Window type | Frame type |
|------------:|------------|
| 0, 1, 3, 5, 6 | long |
| 4, 7, 8 | medium |
| 2 | short |

Long frames carry a periodic peak component (PPC) in addition to the
spectrum.

## Priming

The decoder needs two frames of history for overlap-add and LPC/bark history.
FFmpeg discards the first two decoded packets; this crate does the same.
`VqfReader::decode_all` removes them transparently.

## Encoding

`VqfEncoder` writes the header described above, an optional `DSIZ` chunk and
the metadata chunks, then the `DATA` marker and the continuous audio
bitstream.  Each frame is emitted in the same field order as
`TwinVqDecoder::read_bitstream`:

1. 4-bit window type (the encoder uses `0`, a long frame),
2. main codebook indices,
3. bark-envelope indices and the per-subblock history bits,
4. global gain (and sub-block gains for non-long frames),
5. LSP history/base/split indices,
6. PPC shape indices, period and gain.

Frames are appended at `n * frame_bits` without byte alignment.  The last
byte is zero-padded.  `VqfReader` therefore extracts exactly the packets that
the decoder expects, even though `frame_bits` is usually not a multiple of
eight.

The encoder writes two silent priming frames before the first input block.
The header `DSIZ` chunk contains the compressed audio byte count; the decoder
does not use it.

## Non-standard high-bitrate extension

This crate also accepts 64 and 80 kbit/s per channel at 44.1 kHz.  In stereo
these are stored as 128 and 160 kbit/s in the `COMM` bitrate field.  The
bitstream keeps the standard framing and reuses the 44.1 kHz/48 kbit/s mode
tables: the larger frame budget simply produces more spectral divisions, each
covering a shorter vector.  No new codebooks are involved.

These modes are not part of VQF.  FFmpeg and other standard VQF decoders reject
the `COMM` bitrates because they only implement the nine standard modes.
Within this crate, standard files and extended files use exactly the same
container and packet framing; only the mode selected from the `COMM` bitrate
differs.
