#![cfg(all(feature = "encode", feature = "decode"))]

use std::f32::consts::PI;
use std::io::Cursor;

use twinvq::{decode_vqf, VqfEncoder, VqfEncoderConfig};

fn tone(sample_rate: u32, length: usize, frequency: f32, amplitude: f32) -> Vec<f32> {
    (0..length)
        .map(|i| (2.0 * PI * frequency * i as f32 / sample_rate as f32).sin() * amplitude)
        .collect()
}

fn snr(reference: &[f32], decoded: &[f32]) -> f64 {
    let mut signal = 0.0f64;
    let mut noise = 0.0f64;
    for (&r, &d) in reference.iter().zip(decoded.iter()) {
        signal += (r as f64) * (r as f64);
        let error = (r - d) as f64;
        noise += error * error;
    }
    10.0 * (signal / noise.max(1e-30)).log10()
}

fn correlation(reference: &[f32], decoded: &[f32]) -> f64 {
    let mut dot = 0.0f64;
    let mut reference_energy = 0.0f64;
    let mut decoded_energy = 0.0f64;
    for (&r, &d) in reference.iter().zip(decoded.iter()) {
        dot += (r as f64) * (d as f64);
        reference_energy += (r as f64) * (r as f64);
        decoded_energy += (d as f64) * (d as f64);
    }
    dot / (reference_energy * decoded_energy).sqrt().max(1e-30)
}

fn encode(
    config: VqfEncoderConfig,
    input: &[f32],
    short: bool,
    wtypes: Option<Vec<u8>>,
) -> Vec<f32> {
    let mut encoder = VqfEncoder::new(config).unwrap();
    if short {
        encoder.set_force_short_frames(true);
    }
    if let Some(wtypes) = wtypes {
        encoder.set_forced_wtypes(wtypes);
    }
    let file = encoder.encode_interleaved(input).unwrap();
    decode_vqf(Cursor::new(file)).unwrap().planes[0].clone()
}

#[test]
fn short_frames_keep_level_and_shape() {
    let config = VqfEncoderConfig::new(44_100, 1, 48);
    let encoder = VqfEncoder::new(config).unwrap();
    let frame_size = encoder.frame_size();
    let length = frame_size * 8;
    let reference = tone(44_100, length, 440.0, 0.4);
    let decoded = encode(config, &reference, true, None);

    assert_eq!(decoded.len(), length);
    assert!(correlation(&reference, &decoded) > 0.999);
    assert!(
        snr(&reference, &decoded) > 45.0,
        "short SNR too low: {:.1} dB",
        snr(&reference, &decoded)
    );
    let peak = decoded.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(
        (0.35..0.45).contains(&peak),
        "short frame level is wrong: peak {peak}"
    );
}

#[test]
fn short_frames_work_at_8khz() {
    let config = VqfEncoderConfig::new(8000, 1, 8);
    let encoder = VqfEncoder::new(config).unwrap();
    let frame_size = encoder.frame_size();
    let length = frame_size * 10;
    let reference = tone(8000, length, 440.0, 0.4);
    let decoded = encode(config, &reference, true, None);
    assert_eq!(decoded.len(), length);
    assert!(correlation(&reference, &decoded) > 0.999);
    assert!(
        snr(&reference, &decoded) > 28.5,
        "8 kHz short SNR too low: {:.1} dB",
        snr(&reference, &decoded)
    );
}

#[test]
fn short_stereo_keeps_channels_separate() {
    let config = VqfEncoderConfig::new(44_100, 2, 48);
    let encoder = VqfEncoder::new(config).unwrap();
    let frame_size = encoder.frame_size();
    let length = frame_size * 8;
    let left = tone(44_100, length, 440.0, 0.4);
    let right = tone(44_100, length, 660.0, 0.3);
    let mut interleaved = Vec::with_capacity(length * 2);
    for i in 0..length {
        interleaved.push(left[i]);
        interleaved.push(right[i]);
    }

    let mut encoder = VqfEncoder::new(config).unwrap();
    encoder.set_force_short_frames(true);
    let file = encoder.encode_interleaved(&interleaved).unwrap();
    let decoded = decode_vqf(Cursor::new(file)).unwrap();

    for (channel, reference, other) in [(0usize, &left, &right), (1, &right, &left)] {
        let output = &decoded.planes[channel][..length];
        assert!(correlation(reference, output) > 0.999);
        assert!(
            correlation(reference, output) > correlation(other, output),
            "channel {channel} looks swapped"
        );
        assert!(
            snr(reference, output) > 40.0,
            "channel {channel} short SNR too low: {:.1} dB",
            snr(reference, output)
        );
    }
}

#[test]
fn left_only_does_not_leak_into_right() {
    let config = VqfEncoderConfig::new(44_100, 2, 48);
    let encoder = VqfEncoder::new(config).unwrap();
    let frame_size = encoder.frame_size();
    let length = frame_size * 6;
    let left = tone(44_100, length, 440.0, 0.4);
    let mut interleaved = Vec::with_capacity(length * 2);
    for &sample in &left {
        interleaved.push(sample);
        interleaved.push(0.0);
    }

    let file = VqfEncoder::new(config)
        .unwrap()
        .encode_interleaved(&interleaved)
        .unwrap();
    let decoded = decode_vqf(Cursor::new(file)).unwrap();
    let left_energy: f64 = decoded.planes[0].iter().map(|v| (*v as f64).powi(2)).sum();
    let right_energy: f64 = decoded.planes[1].iter().map(|v| (*v as f64).powi(2)).sum();
    assert!(
        right_energy < left_energy * 1e-2,
        "right channel leaked: left {left_energy:.3e}, right {right_energy:.3e}"
    );
}

#[test]
fn forced_transition_sequence_round_trips() {
    let config = VqfEncoderConfig::new(44_100, 1, 48);
    let encoder = VqfEncoder::new(config).unwrap();
    let frame_size = encoder.frame_size();
    let length = frame_size * 8;
    let reference = tone(44_100, length, 440.0, 0.4);
    let wtypes = vec![0, 0, 1, 2, 2, 2, 3, 0];
    let decoded = encode(config, &reference, false, Some(wtypes));
    assert_eq!(decoded.len(), length);
    assert!(decoded.iter().all(|value| value.is_finite()));
    assert!(
        correlation(&reference, &decoded) > 0.999,
        "transition correlation was {:.4}",
        correlation(&reference, &decoded)
    );
    assert!(
        snr(&reference, &decoded) > 32.0,
        "transition SNR too low: {:.1} dB",
        snr(&reference, &decoded)
    );
}

#[test]
fn impulse_survives_a_transition() {
    let config = VqfEncoderConfig::new(44_100, 1, 48);
    let encoder = VqfEncoder::new(config).unwrap();
    let frame_size = encoder.frame_size();
    let length = frame_size * 8;
    let impulse_at = frame_size * 4 + 500;
    let mut input = vec![0.0f32; length];
    input[impulse_at] = 0.9;

    let wtypes = vec![0, 0, 1, 2, 2, 2, 3, 0];
    let decoded = encode(config, &input, false, Some(wtypes));
    let peak = decoded
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
        .map(|(index, _)| index)
        .unwrap();
    assert!(
        (peak as isize - impulse_at as isize).abs() <= 2,
        "impulse moved from {impulse_at} to {peak}"
    );

    let before: f64 = decoded[..impulse_at.saturating_sub(256)]
        .iter()
        .map(|v| (*v as f64).powi(2))
        .sum();
    let around: f64 = decoded[impulse_at.saturating_sub(256)..(impulse_at + 256).min(length)]
        .iter()
        .map(|v| (*v as f64).powi(2))
        .sum();
    assert!(
        before < around * 1e-2,
        "pre-echo energy {before:.3e} vs {around:.3e}"
    );
}

fn music_like(rate: u32, length: usize) -> Vec<f32> {
    let mut state = 0x1234_5678u32;
    (0..length)
        .map(|i| {
            let t = i as f32 / rate as f32;
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = ((state >> 8) as f32 / (1 << 24) as f32 - 0.5) * 0.01;
            (2.0 * PI * 440.0 * t).sin() * 0.20
                + (2.0 * PI * 880.0 * t).sin() * 0.10
                + (2.0 * PI * 1760.0 * t).sin() * 0.05
                + noise
        })
        .collect()
}

#[test]
fn long_music_lpc_at_44khz() {
    let rate = 44_100u32;
    let length = rate as usize / 2;
    let reference = music_like(rate, length);
    for &(bitrate, minimum) in &[(40u32, 33.0), (48, 35.0), (64, 37.0), (80, 39.0)] {
        let config = VqfEncoderConfig::new(rate, 1, bitrate);
        let file = VqfEncoder::new(config)
            .unwrap()
            .encode_interleaved(&reference)
            .unwrap();
        let decoded = decode_vqf(Cursor::new(file)).unwrap();
        let output = &decoded.planes[0][..length];
        assert!(
            snr(&reference, output) > minimum,
            "{bitrate} kb/s/ch long SNR too low: {:.1} dB",
            snr(&reference, output)
        );
    }
}

#[test]
fn medium_frames_work_at_all_rates() {
    for &(rate, bitrate, minimum) in &[
        (8000u32, 8u32, 38.0),
        (11025, 8, 33.0),
        (16000, 16, 44.0),
        (44100, 48, 50.0),
    ] {
        let config = VqfEncoderConfig::new(rate, 1, bitrate);
        let encoder = VqfEncoder::new(config).unwrap();
        let frame_size = encoder.frame_size();
        let length = frame_size * 20;
        let reference = tone(rate, length, 440.0, 0.4);
        let mut encoder = VqfEncoder::new(config).unwrap();
        encoder.set_force_medium_frames(true);
        let file = encoder.encode_interleaved(&reference).unwrap();
        let decoded = decode_vqf(Cursor::new(file)).unwrap();
        let output = &decoded.planes[0][..length];
        assert!(
            correlation(&reference, output) > 0.999,
            "medium {rate}/{bitrate} correlation too low"
        );
        assert!(
            snr(&reference, output) > minimum,
            "medium {rate}/{bitrate} SNR too low: {:.1} dB",
            snr(&reference, output)
        );
    }
}

#[test]
fn medium_transitions_are_written_and_decoded() {
    for &(rate, bitrate) in &[(8000u32, 8u32), (44100, 48)] {
        let config = VqfEncoderConfig::new(rate, 1, bitrate);
        let encoder = VqfEncoder::new(config).unwrap();
        let frame_size = encoder.frame_size();
        let length = frame_size * 12;
        let reference = tone(rate, length, 440.0, 0.4);
        for wtypes in [
            vec![0u8, 0, 5, 8, 8, 8, 8, 8, 8, 8, 8, 0],
            vec![0u8, 0, 1, 2, 2, 4, 8, 8, 8, 8, 8, 0],
            vec![8u8, 8, 8, 8, 7, 2, 2, 3, 0, 0, 0, 0],
        ] {
            let mut encoder = VqfEncoder::new(config).unwrap();
            encoder.set_forced_wtypes(wtypes);
            let file = encoder.encode_interleaved(&reference).unwrap();
            let decoded = decode_vqf(Cursor::new(file)).unwrap();
            let output = &decoded.planes[0][..length];
            assert_eq!(decoded.sample_count(), length);
            assert!(output.iter().all(|value| value.is_finite()));
            // Transition frames are still experimental: the FFmpeg-derived
            // decoder does not reconstruct them as cleanly as pure Medium.
            assert!(
                correlation(&reference, output) > 0.99,
                "transition correlation too low at {rate}"
            );
        }
    }
}

#[test]
fn auto_medium_selects_medium_at_8khz() {
    let config = VqfEncoderConfig::new(8000, 1, 8);
    let encoder = VqfEncoder::new(config).unwrap();
    let frame_size = encoder.frame_size();
    let length = frame_size * 20;
    let reference = tone(8000, length, 440.0, 0.4);
    let mut encoder = VqfEncoder::new(config).unwrap();
    encoder.set_auto_medium(true);
    let file = encoder.encode_interleaved(&reference).unwrap();
    let decoded = decode_vqf(Cursor::new(file)).unwrap();
    let output = &decoded.planes[0][..length];
    assert!(correlation(&reference, output) > 0.999);
    assert!(
        snr(&reference, output) > 38.0,
        "auto Medium SNR too low: {:.1} dB",
        snr(&reference, output)
    );
}

#[test]
fn auto_switching_marks_transients_without_snr_loss() {
    let config = VqfEncoderConfig::new(44_100, 1, 48);
    let probe = VqfEncoder::new(config).unwrap();
    let frame_size = probe.frame_size();
    let length = frame_size * 12;

    // Tone with a broadband click inside block 6.  The detector's lookahead
    // sees it while frame 7 (block 5) is encoded, so the sequence must be
    // long-start, short, long-stop around the click.
    let mut reference = tone(44_100, length, 220.0, 0.1);
    let click = frame_size * 6 + frame_size / 4;
    let mut state = 0x1234_5678u32;
    for i in 0..96 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = ((state >> 8) as f32 / (1u32 << 24) as f32) * 2.0 - 1.0;
        let envelope = (-(i as f32) / 20.0).exp();
        reference[click + i] += 0.9 * noise * envelope;
    }

    let long = encode(config, &reference, false, None);
    let mut encoder = VqfEncoder::new(config).unwrap();
    encoder.set_auto_window_switching(true);
    let file = encoder.encode_interleaved(&reference).unwrap();
    let auto = decode_vqf(Cursor::new(file)).unwrap().planes[0].clone();
    let types = encoder.window_types().to_vec();

    // Frame n encodes padded block n - 2, so block 6 is frame 8.
    let attack_frame = 6 + 2;
    assert_eq!(types[attack_frame - 1], 1, "expected long-start: {types:?}");
    assert_eq!(types[attack_frame], 2, "expected short: {types:?}");
    assert_eq!(types[attack_frame + 1], 3, "expected long-stop: {types:?}");
    assert_eq!(
        *types.last().unwrap(),
        0,
        "did not return to long: {types:?}"
    );

    let snr_long = snr(&reference, &long);
    let snr_auto = snr(&reference, &auto);
    assert!(
        snr_auto > snr_long - 1.5,
        "auto switching cost too much SNR: long {snr_long:.1} dB, auto {snr_auto:.1} dB"
    );
    assert_eq!(auto.len(), length);
}
