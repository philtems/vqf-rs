#![cfg(feature = "decode")]

use std::io::Cursor;

use twinvq::{DecodeStatus, TwinVqConfig, TwinVqDecoder, VqfReader};

fn be32(value: u32) -> [u8; 4] {
    value.to_be_bytes()
}

fn make_header(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut header = Vec::new();
    header.extend_from_slice(b"TWIN97012000");
    let header_size: usize = chunks.iter().map(|(_, value)| 8 + value.len()).sum();
    header.extend_from_slice(&be32(header_size as u32));
    for (tag, value) in chunks {
        header.extend_from_slice(*tag);
        header.extend_from_slice(&be32(value.len() as u32));
        header.extend_from_slice(value);
    }
    header.extend_from_slice(b"DATA");
    header
}

#[test]
fn parses_header_and_metadata() {
    let comm = [0, 0, 0, 1, 0, 0, 0, 16, 0, 0, 0, 8]; // stereo, 16 kbit/s, 8 kHz
    let header = make_header(&[
        (b"COMM", &comm),
        (b"NAME", b"Hello"),
        (b"DSIZ", &be32(1234)),
        (b"YEAR", b"2026"),
    ]);
    let reader = VqfReader::new(Cursor::new(header)).unwrap();
    let info = reader.info();
    assert_eq!(info.channels, 2);
    assert_eq!(info.sample_rate, 8000);
    assert_eq!(info.bit_rate, 16_000);
    assert_eq!(info.bit_rate_per_channel, 8);
    assert_eq!(info.frame_size, 512);
    assert_eq!(info.frame_bits, 1024);
    assert_eq!(reader.metadata().get("title"), Some("Hello"));
    assert_eq!(reader.metadata().get("size"), Some("1234"));
    assert!(reader.metadata().get("YEAR").is_none());
}

#[test]
fn extended_44_64_and_44_80_are_accepted() {
    for (per_channel, total) in [(64u32, 128u32), (80, 160)] {
        let mut comm = [0u8; 12];
        comm[3] = 1; // stereo
        comm[4..8].copy_from_slice(&total.to_be_bytes());
        comm[11] = 44;

        let header = make_header(&[(b"COMM", &comm)]);
        let reader = VqfReader::new(Cursor::new(header)).unwrap();
        let info = reader.info();
        assert_eq!(info.bit_rate, total * 1000);
        assert_eq!(info.bit_rate_per_channel, per_channel);
        assert_eq!(info.frame_size, 2048);

        // Exercise the full main-codebook allocation, including the 80 kbit/s
        // mode whose 517 divisions do not fit in the old 1024-byte buffer.
        let mut decoder = reader.decoder().unwrap();
        assert_eq!(decoder.frame_size(), 2048);
        let mut packet = vec![0u8; decoder.block_align() + 2];
        packet[0] = 8;
        let mut out = vec![0.0f32; decoder.frame_size() * decoder.channels()];
        for _ in 0..2 {
            assert_eq!(
                decoder.decode_packet_into(&packet, &mut out).unwrap(),
                DecodeStatus::Priming
            );
        }
        assert_eq!(
            decoder.decode_packet_into(&packet, &mut out).unwrap(),
            DecodeStatus::Decoded { samples: 2048 }
        );
        assert!(out.iter().all(|sample| sample.is_finite()));

        if per_channel == 80 {
            // Window type 4 selects a medium frame, which has the largest
            // main-codebook allocation at this bitrate (517 divisions).
            let mut medium = packet.clone();
            medium[2] = 0x40;
            assert_eq!(
                decoder.decode_packet_into(&medium, &mut out).unwrap(),
                DecodeStatus::Decoded { samples: 2048 }
            );
            assert!(out.iter().all(|sample| sample.is_finite()));
        }
    }
}

#[test]
fn overflowing_bitrate_is_rejected() {
    let mut comm = [0u8; 12];
    comm[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
    comm[11] = 44;

    let header = make_header(&[(b"COMM", &comm)]);
    let err = match VqfReader::new(Cursor::new(header)) {
        Ok(_) => panic!("overflowing bitrate was accepted"),
        Err(err) => err,
    };
    assert!(err.to_string().contains("not supported"));
}

#[test]
fn missing_comm_is_rejected() {
    let header = make_header(&[(b"NAME", b"nope")]);
    let err = match VqfReader::new(Cursor::new(header)) {
        Ok(_) => panic!("missing COMM chunk was accepted"),
        Err(err) => err,
    };
    assert!(err.to_string().contains("COMM"));
}

#[test]
fn packet_framing_matches_ffmpeg() {
    // 8 kHz mono, 8 kbit/s: 512 samples/frame, 512 bits/frame.
    let comm = [0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 0, 8];
    let mut file = make_header(&[(b"COMM", &comm)]);

    let frames = 6usize;
    let mut data = vec![0u8; frames * 512 / 8];
    // Valid window types (0 = long) in the first nibble of every frame.
    for frame in 0..frames {
        data[frame * 64] &= 0x0f;
    }
    file.extend_from_slice(&data);

    let mut reader = VqfReader::new(Cursor::new(file)).unwrap();
    let mut packet = Vec::new();
    let mut decoder = reader.decoder().unwrap();
    let mut decoded = 0usize;
    while reader.read_packet(&mut packet).unwrap() {
        match decoder.decode_packet(&packet).unwrap() {
            None => {}
            Some(frame) => {
                assert_eq!(frame.channels, 1);
                assert_eq!(frame.samples, 512);
                decoded += 1;
            }
        }
    }
    // The first two packets are priming.
    assert_eq!(decoded, frames - 2);
}

#[test]
fn decode_into_buffer_and_status() {
    let config = TwinVqConfig::new(8000, 1, 8000);
    let mut decoder = TwinVqDecoder::new(config).unwrap();
    assert_eq!(decoder.frame_size(), 512);
    assert_eq!(decoder.channels(), 1);

    // Build packets in the framing the decoder expects: skip count, carry
    // byte, then 64 bytes of frame data.
    let mut packet = vec![0u8; 66];
    packet[0] = 8;
    let mut out = vec![0.0f32; decoder.frame_size() * decoder.channels()];

    assert_eq!(
        decoder.decode_packet_into(&packet, &mut out).unwrap(),
        DecodeStatus::Priming
    );
    assert_eq!(
        decoder.decode_packet_into(&packet, &mut out).unwrap(),
        DecodeStatus::Priming
    );
    assert_eq!(
        decoder.decode_packet_into(&packet, &mut out).unwrap(),
        DecodeStatus::Decoded { samples: 512 }
    );
    assert!(out.iter().all(|sample| sample.is_finite()));
}

#[test]
fn output_buffer_must_be_large_enough() {
    let config = TwinVqConfig::new(8000, 1, 8000);
    let mut decoder = TwinVqDecoder::new(config).unwrap();
    let packet = vec![0u8; 66];
    let mut out = [0.0f32; 8];

    decoder.decode_packet_into(&packet, &mut out).unwrap();
    decoder.decode_packet_into(&packet, &mut out).unwrap();
    let err = decoder.decode_packet_into(&packet, &mut out).unwrap_err();
    assert!(err.to_string().contains("output buffer"));
}
