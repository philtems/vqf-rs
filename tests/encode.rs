#![cfg(all(feature = "encode", feature = "decode"))]

use std::io::Cursor;

use twinvq::{decode_vqf, encode_vqf, VqfEncoder, VqfEncoderConfig};

#[test]
fn encoded_file_can_be_decoded() {
    let sample_rate = 8000;
    let length = 512 * 4;
    let samples: Vec<f32> = (0..length)
        .map(|i| {
            let phase = 2.0 * std::f32::consts::PI * 440.0 * i as f32 / sample_rate as f32;
            phase.sin() * 0.4
        })
        .collect();

    let file = encode_vqf(VqfEncoderConfig::new(sample_rate, 1, 8), &samples).unwrap();
    let audio = decode_vqf(Cursor::new(file)).unwrap();
    assert_eq!(audio.sample_rate, sample_rate);
    assert_eq!(audio.channels, 1);
    assert_eq!(audio.sample_count(), length);
    assert!(audio.planes[0].iter().all(|sample| sample.is_finite()));
}

#[test]
fn input_gain_reduces_decoded_peak() {
    let sample_rate = 44_100;
    let length = 2048 * 4;
    let samples: Vec<f32> = (0..length)
        .flat_map(|i| {
            let phase = 2.0 * std::f32::consts::PI * 440.0 * i as f32 / sample_rate as f32;
            let value = phase.sin();
            [value; 2]
        })
        .collect();

    let decode_peak = |file: Vec<u8>| {
        let audio = decode_vqf(Cursor::new(file)).unwrap();
        audio
            .planes
            .iter()
            .flat_map(|plane| plane.iter())
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
    };

    let mut encoder = VqfEncoder::new(VqfEncoderConfig::new(sample_rate, 2, 48)).unwrap();
    let default_peak = decode_peak(encoder.encode_interleaved(&samples).unwrap());

    let mut encoder = VqfEncoder::new(VqfEncoderConfig::new(sample_rate, 2, 48)).unwrap();
    encoder.set_headroom_db(6.0);
    let attenuated_peak = decode_peak(encoder.encode_interleaved(&samples).unwrap());

    assert!(
        attenuated_peak < default_peak * 0.7,
        "input gain should reduce the decoded peak: {default_peak} -> {attenuated_peak}"
    );
}

#[test]
fn extended_bitrates_round_trip() {
    let sample_rate = 44_100;
    let length = 2048;
    let samples: Vec<f32> = (0..length)
        .map(|i| {
            let phase = 2.0 * std::f32::consts::PI * 440.0 * i as f32 / sample_rate as f32;
            phase.sin() * 0.4
        })
        .collect();

    for per_channel in [64u32, 80] {
        let file =
            encode_vqf(VqfEncoderConfig::new(sample_rate, 1, per_channel), &samples).unwrap();
        let audio = decode_vqf(Cursor::new(file)).unwrap();
        assert_eq!(audio.sample_rate, sample_rate);
        assert_eq!(audio.channels, 1);
        assert_eq!(audio.sample_count(), length);
        assert!(audio.planes[0].iter().all(|sample| sample.is_finite()));
    }
}
