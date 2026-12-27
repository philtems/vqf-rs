use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::audio::*;
use crate::buffer::*;
use crate::decoder::*;
use crate::encoder::*;
use crate::reader::*;
use crate::types::*;

fn last_error() -> String {
    unsafe { CStr::from_ptr(crate::twinvq_last_error_message()) }
        .to_string_lossy()
        .into_owned()
}

fn c_string(value: &str) -> CString {
    CString::new(value).expect("test string without NUL")
}

fn empty_info() -> TwinVqInfo {
    TwinVqInfo {
        channels: 0,
        sample_rate: 0,
        bit_rate: 0,
        bit_rate_per_channel: 0,
        rate_flag: 0,
        frame_bits: 0,
        frame_size: 0,
        extradata: [0; 12],
    }
}

fn sine_samples(sample_rate: u32, frames: usize, frequency: f64) -> Vec<f32> {
    let mut samples = Vec::with_capacity(frames);
    for index in 0..frames {
        let phase = 2.0 * std::f64::consts::PI * frequency * index as f64 / sample_rate as f64;
        samples.push((0.25 * phase.sin()) as f32);
    }
    samples
}

extern "C" fn collect_encode_progress(user: *mut c_void, progress: *const TwinVqEncodeProgress) {
    let events = unsafe { &mut *(user as *mut Vec<TwinVqEncodeProgress>) };
    events.push(unsafe { *progress });
}

extern "C" fn collect_decode_progress(user: *mut c_void, progress: *const TwinVqDecodeProgress) {
    let events = unsafe { &mut *(user as *mut Vec<TwinVqDecodeProgress>) };
    events.push(unsafe { *progress });
}

#[derive(Default)]
struct FrameStats {
    frames: usize,
    samples: usize,
    channels: usize,
}

extern "C" fn collect_frame(
    user: *mut c_void,
    planes: *const *const f32,
    samples: usize,
    channels: usize,
    progress: *const TwinVqDecodeProgress,
) {
    assert!(!planes.is_null());
    assert!(!progress.is_null());
    let stats = unsafe { &mut *(user as *mut FrameStats) };
    stats.frames += 1;
    stats.samples += samples;
    stats.channels = channels;
    for channel in 0..channels {
        let plane = unsafe { *planes.add(channel) };
        assert!(!plane.is_null());
    }
}

#[test]
fn version_and_error_strings() {
    let version = unsafe { CStr::from_ptr(crate::twinvq_version_string()) }
        .to_str()
        .expect("version is UTF-8");
    assert!(!version.is_empty());
    assert_eq!(crate::twinvq_api_version(), 1);

    let encoder = twinvq_encoder_new(44_100, 3, 48);
    assert!(encoder.is_null());
    assert_ne!(crate::twinvq_last_error_code(), TWINVQ_OK);
    assert!(!last_error().is_empty());

    twinvq_encoder_free(ptr::null_mut());
    twinvq_buffer_free(ptr::null_mut());
    twinvq_audio_free(ptr::null_mut());
    twinvq_reader_free(ptr::null_mut());
    twinvq_decoder_free(ptr::null_mut());
}

#[test]
fn set_threads_rejects_zero() {
    assert_eq!(twinvq_set_threads(0), TWINVQ_ERR_INVALID_ARGUMENT);
}

#[test]
fn roundtrip_handle_with_metadata_and_progress() {
    let sample_rate = 8000;
    let channels = 1;
    let frames = 1000;
    let pcm = sine_samples(sample_rate, frames, 440.0);

    let encoder = twinvq_encoder_new(sample_rate, channels, 8);
    assert!(!encoder.is_null(), "{}", last_error());

    let mut config = TwinVqEncoderConfig {
        sample_rate: 0,
        channels: 0,
        bit_rate_per_channel: 0,
    };
    assert_eq!(twinvq_encoder_config(encoder, &mut config), TWINVQ_OK);
    assert_eq!(config.sample_rate, sample_rate);
    assert_eq!(config.channels, channels);
    assert_eq!(config.bit_rate_per_channel, 8);

    let mut encoder_info = empty_info();
    assert_eq!(twinvq_encoder_info(encoder, &mut encoder_info), TWINVQ_OK);
    assert_eq!(encoder_info.sample_rate, sample_rate);
    assert_eq!(encoder_info.channels, channels);
    assert_eq!(encoder_info.bit_rate_per_channel, 8);

    let title_key = c_string("title");
    let title_value = c_string("C API test");
    assert_eq!(
        twinvq_encoder_metadata_set(encoder, title_key.as_ptr(), title_value.as_ptr()),
        TWINVQ_OK
    );

    let mut value: *const c_char = ptr::null();
    assert_eq!(
        twinvq_encoder_metadata_get(encoder, title_key.as_ptr(), &mut value),
        TWINVQ_OK
    );
    assert!(!value.is_null());
    assert_eq!(
        unsafe { CStr::from_ptr(value) }.to_str().unwrap(),
        "C API test"
    );
    assert_eq!(twinvq_encoder_metadata_count(encoder), 1);

    let mut key_at: *const c_char = ptr::null();
    let mut value_at: *const c_char = ptr::null();
    assert_eq!(
        twinvq_encoder_metadata_at(encoder, 0, &mut key_at, &mut value_at),
        TWINVQ_OK
    );
    assert_eq!(unsafe { CStr::from_ptr(key_at) }.to_str().unwrap(), "title");
    assert_eq!(
        unsafe { CStr::from_ptr(value_at) }.to_str().unwrap(),
        "C API test"
    );

    assert_eq!(twinvq_encoder_metadata_clear(encoder), TWINVQ_OK);
    assert_eq!(twinvq_encoder_metadata_count(encoder), 0);
    assert_eq!(
        twinvq_encoder_metadata_set(encoder, title_key.as_ptr(), title_value.as_ptr()),
        TWINVQ_OK
    );
    assert_eq!(twinvq_encoder_metadata_count(encoder), 1);

    let mut encode_events: Vec<TwinVqEncodeProgress> = Vec::new();
    let user = &mut encode_events as *mut _ as *mut c_void;
    let mut encoded = TwinVqBuffer {
        data: ptr::null_mut(),
        size: 0,
    };
    let status = twinvq_encoder_encode_interleaved(
        encoder,
        pcm.as_ptr(),
        frames,
        Some(collect_encode_progress),
        user,
        &mut encoded,
    );
    assert_eq!(status, TWINVQ_OK, "{}", last_error());
    assert!(!encoded.data.is_null());
    assert!(encoded.size > 0);

    assert!(!encode_events.is_empty());
    let mut previous = 0.0;
    for event in &encode_events {
        assert!(event.fraction + 1e-12 >= previous);
        previous = event.fraction;
    }
    let final_event = encode_events.last().unwrap();
    assert!((final_event.fraction - 1.0).abs() < 1e-12);
    assert_eq!(final_event.phase, 2);

    let reader = twinvq_reader_new_memory(encoded.data, encoded.size);
    assert!(!reader.is_null(), "{}", last_error());
    assert!(twinvq_reader_metadata_count(reader) >= 1);
    let mut reader_title: *const c_char = ptr::null();
    assert_eq!(
        twinvq_reader_metadata_get(reader, title_key.as_ptr(), &mut reader_title),
        TWINVQ_OK
    );
    assert!(!reader_title.is_null());
    assert_eq!(
        unsafe { CStr::from_ptr(reader_title) }.to_str().unwrap(),
        "C API test"
    );
    let mut found_title = false;
    for index in 0..twinvq_reader_metadata_count(reader) {
        let mut reader_key: *const c_char = ptr::null();
        let mut reader_value: *const c_char = ptr::null();
        assert_eq!(
            twinvq_reader_metadata_at(reader, index, &mut reader_key, &mut reader_value),
            TWINVQ_OK
        );
        if unsafe { CStr::from_ptr(reader_key) }
            .to_str()
            .unwrap()
            .eq_ignore_ascii_case("title")
        {
            assert_eq!(
                unsafe { CStr::from_ptr(reader_value) }.to_str().unwrap(),
                "C API test"
            );
            found_title = true;
        }
    }
    assert!(found_title);
    twinvq_reader_free(reader);

    let mut window_count = 0;
    assert_eq!(
        twinvq_encoder_window_types(encoder, ptr::null_mut(), 0, &mut window_count),
        TWINVQ_OK
    );
    assert!(window_count > 0);
    let mut window_types = vec![0u8; window_count];
    assert_eq!(
        twinvq_encoder_window_types(
            encoder,
            window_types.as_mut_ptr(),
            window_types.len(),
            &mut window_count
        ),
        TWINVQ_OK
    );
    assert_eq!(window_count, window_types.len());

    let mut decode_events: Vec<TwinVqDecodeProgress> = Vec::new();
    let user = &mut decode_events as *mut _ as *mut c_void;
    let mut audio: *mut TwinVqAudio = ptr::null_mut();
    let status = twinvq_decode_memory(
        encoded.data,
        encoded.size,
        Some(collect_decode_progress),
        user,
        &mut audio,
    );
    assert_eq!(status, TWINVQ_OK, "{}", last_error());
    assert!(!audio.is_null());

    assert_eq!(twinvq_audio_channels(audio), 1);
    assert_eq!(twinvq_audio_sample_count(audio), 1024);
    assert_eq!(twinvq_audio_sample_rate(audio), sample_rate);

    let mut audio_info = empty_info();
    assert_eq!(twinvq_audio_info(audio, &mut audio_info), TWINVQ_OK);
    assert_eq!(audio_info.channels, 1);
    assert_eq!(audio_info.sample_rate, sample_rate);
    assert_eq!(audio_info.bit_rate_per_channel, 8);

    assert!(twinvq_audio_metadata_count(audio) >= 1);
    let mut found_audio_title = false;
    for index in 0..twinvq_audio_metadata_count(audio) {
        let mut audio_key: *const c_char = ptr::null();
        let mut audio_value: *const c_char = ptr::null();
        assert_eq!(
            twinvq_audio_metadata_at(audio, index, &mut audio_key, &mut audio_value),
            TWINVQ_OK
        );
        if unsafe { CStr::from_ptr(audio_key) }
            .to_str()
            .unwrap()
            .eq_ignore_ascii_case("title")
        {
            assert_eq!(
                unsafe { CStr::from_ptr(audio_value) }.to_str().unwrap(),
                "C API test"
            );
            found_audio_title = true;
        }
    }
    assert!(found_audio_title);

    let mut decoded_title: *const c_char = ptr::null();
    assert_eq!(
        twinvq_audio_metadata_get(audio, title_key.as_ptr(), &mut decoded_title),
        TWINVQ_OK
    );
    assert!(!decoded_title.is_null());
    assert_eq!(
        unsafe { CStr::from_ptr(decoded_title) }.to_str().unwrap(),
        "C API test"
    );

    let plane = twinvq_audio_plane(audio, 0);
    assert!(!plane.is_null());
    let samples = unsafe { std::slice::from_raw_parts(plane, 1024) };
    assert!(samples.iter().all(|sample| sample.is_finite()));
    assert!(samples.iter().any(|sample| sample.abs() > 0.01));

    assert!(!decode_events.is_empty());
    assert!((decode_events.last().unwrap().fraction - 1.0).abs() < 1e-12);

    let mut interleaved = vec![0.0f32; 1024];
    let mut written = 0;
    assert_eq!(
        twinvq_audio_interleaved(
            audio,
            interleaved.as_mut_ptr(),
            interleaved.len(),
            &mut written
        ),
        TWINVQ_OK
    );
    assert_eq!(written, 1024);
    assert!(interleaved.iter().all(|sample| sample.is_finite()));

    assert_eq!(
        twinvq_audio_interleaved(audio, ptr::null_mut(), 0, &mut written),
        TWINVQ_ERR_OUTPUT_TOO_SMALL
    );
    assert_eq!(written, 1024);

    twinvq_audio_free(audio);
    twinvq_buffer_free(&mut encoded);
    twinvq_encoder_free(encoder);
}

#[test]
fn planar_reader_decoder_and_frame_callback() {
    let sample_rate = 8000;
    let channels = 2u8;
    let frames = 600;
    let left = sine_samples(sample_rate, frames, 440.0);
    let right = sine_samples(sample_rate, frames, 660.0);
    let planes = [left.as_ptr(), right.as_ptr()];

    let mut encoded = TwinVqBuffer {
        data: ptr::null_mut(),
        size: 0,
    };
    let status = twinvq_encode_planar(
        sample_rate,
        channels,
        8,
        planes.as_ptr(),
        frames,
        None,
        ptr::null_mut(),
        &mut encoded,
    );
    assert_eq!(status, TWINVQ_OK, "{}", last_error());

    let mut stats = FrameStats::default();
    let user = &mut stats as *mut _ as *mut c_void;
    let mut audio: *mut TwinVqAudio = ptr::null_mut();
    let status = twinvq_decode_memory(
        encoded.data,
        encoded.size,
        None,
        ptr::null_mut(),
        &mut audio,
    );
    assert_eq!(status, TWINVQ_OK, "{}", last_error());
    assert_eq!(twinvq_audio_channels(audio), 2);
    assert_eq!(twinvq_audio_sample_count(audio), 1024);
    twinvq_audio_free(audio);

    let reader = twinvq_reader_new_memory(encoded.data, encoded.size);
    assert!(!reader.is_null(), "{}", last_error());
    assert!(twinvq_reader_max_packet_size(reader) > 0);
    let status = twinvq_reader_decode_frames(reader, Some(collect_frame), None, user);
    assert_eq!(status, TWINVQ_OK, "{}", last_error());
    assert_eq!(stats.frames, 2);
    assert_eq!(stats.samples, 1024);
    assert_eq!(stats.channels, 2);
    twinvq_reader_free(reader);

    audio = ptr::null_mut();
    let reader = twinvq_reader_new_memory(encoded.data, encoded.size);
    assert!(!reader.is_null(), "{}", last_error());
    assert_eq!(
        twinvq_reader_decode_all(reader, None, ptr::null_mut(), &mut audio),
        TWINVQ_OK
    );
    assert_eq!(twinvq_audio_channels(audio), 2);
    assert_eq!(twinvq_audio_sample_count(audio), 1024);
    twinvq_audio_free(audio);
    twinvq_reader_free(reader);

    let reader = twinvq_reader_new_memory(encoded.data, encoded.size);
    assert!(!reader.is_null(), "{}", last_error());
    let max_packet_size = twinvq_reader_max_packet_size(reader);
    let mut packet_bytes = vec![0u8; max_packet_size];
    let mut packet_size = 0;
    let mut has_packet = 0;
    assert_eq!(
        twinvq_reader_read_packet(
            reader,
            packet_bytes.as_mut_ptr(),
            packet_bytes.len(),
            &mut packet_size,
            &mut has_packet
        ),
        TWINVQ_OK
    );
    assert_eq!(has_packet, 1);
    assert!(packet_size > 0);
    assert!(packet_size <= max_packet_size);
    twinvq_reader_free(reader);

    let reader = twinvq_reader_new_memory(encoded.data, encoded.size);
    assert!(!reader.is_null(), "{}", last_error());

    let mut info = empty_info();
    assert_eq!(twinvq_reader_info(reader, &mut info), TWINVQ_OK);
    assert_eq!(info.channels, 2);
    assert_eq!(info.sample_rate, sample_rate);

    let decoder = twinvq_decoder_new(info.sample_rate, info.channels, info.bit_rate);
    assert!(!decoder.is_null(), "{}", last_error());
    let frame_size = twinvq_decoder_frame_size(decoder);
    let mut output = vec![0.0f32; info.channels as usize * frame_size];
    let mut packet = TwinVqBuffer {
        data: ptr::null_mut(),
        size: 0,
    };
    let mut packets = 0;
    let mut decoded_frames = 0;
    loop {
        let mut has_packet = 0;
        let status = twinvq_reader_read_packet_alloc(reader, &mut packet, &mut has_packet);
        assert_eq!(status, TWINVQ_OK, "{}", last_error());
        if has_packet == 0 {
            break;
        }
        packets += 1;
        let mut samples = 0;
        let status = twinvq_decoder_decode_packet(
            decoder,
            packet.data,
            packet.size,
            output.as_mut_ptr(),
            output.len(),
            &mut samples,
        );
        assert_eq!(status, TWINVQ_OK, "{}", last_error());
        if samples > 0 {
            decoded_frames += 1;
        }
        twinvq_buffer_free(&mut packet);
    }
    assert_eq!(packets, 4);
    assert_eq!(decoded_frames, 2);

    twinvq_decoder_free(decoder);
    twinvq_reader_free(reader);
    twinvq_buffer_free(&mut encoded);
}

#[test]
fn file_roundtrip() {
    let sample_rate = 8000;
    let frames = 600;
    let pcm = sine_samples(sample_rate, frames, 440.0);

    let mut one_shot = TwinVqBuffer {
        data: ptr::null_mut(),
        size: 0,
    };
    assert_eq!(
        twinvq_encode_interleaved(
            sample_rate,
            1,
            8,
            pcm.as_ptr(),
            frames,
            None,
            ptr::null_mut(),
            &mut one_shot
        ),
        TWINVQ_OK
    );
    let mut one_shot_audio: *mut TwinVqAudio = ptr::null_mut();
    assert_eq!(
        twinvq_decode_memory(
            one_shot.data,
            one_shot.size,
            None,
            ptr::null_mut(),
            &mut one_shot_audio
        ),
        TWINVQ_OK
    );
    assert_eq!(twinvq_audio_sample_count(one_shot_audio), 1024);
    twinvq_audio_free(one_shot_audio);
    twinvq_buffer_free(&mut one_shot);

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "twinvq-capi-test-{}-{stamp}.vqf",
        std::process::id()
    ));
    let path_string = c_string(path.to_str().unwrap());

    let encoder = twinvq_encoder_new(sample_rate, 1, 8);
    assert!(!encoder.is_null(), "{}", last_error());
    let status = twinvq_encoder_encode_interleaved_to_file(
        encoder,
        pcm.as_ptr(),
        frames,
        None,
        ptr::null_mut(),
        path_string.as_ptr(),
    );
    assert_eq!(status, TWINVQ_OK, "{}", last_error());
    twinvq_encoder_free(encoder);

    let mut audio: *mut TwinVqAudio = ptr::null_mut();
    let status = twinvq_decode_file(path_string.as_ptr(), None, ptr::null_mut(), &mut audio);
    assert_eq!(status, TWINVQ_OK, "{}", last_error());
    assert_eq!(twinvq_audio_sample_count(audio), 1024);
    twinvq_audio_free(audio);

    let _ = std::fs::remove_file(path);
}

#[test]
fn option_setters_accept_valid_values() {
    let encoder = twinvq_encoder_new(8000, 1, 8);
    assert!(!encoder.is_null(), "{}", last_error());

    assert_eq!(twinvq_encoder_set_input_gain(encoder, 0.5), TWINVQ_OK);
    assert_eq!(twinvq_encoder_set_headroom_db(encoder, 3.0), TWINVQ_OK);
    assert_eq!(twinvq_encoder_set_force_short_frames(encoder, 1), TWINVQ_OK);
    assert_eq!(
        twinvq_encoder_set_force_medium_frames(encoder, 1),
        TWINVQ_OK
    );
    assert_eq!(twinvq_encoder_set_auto_medium(encoder, 1), TWINVQ_OK);
    assert_eq!(
        twinvq_encoder_set_auto_window_switching(encoder, 1),
        TWINVQ_OK
    );
    assert_eq!(twinvq_encoder_set_window_hangover(encoder, 2), TWINVQ_OK);

    assert_eq!(
        twinvq_encoder_set_input_gain(encoder, -1.0),
        TWINVQ_ERR_INVALID_ARGUMENT
    );
    assert_eq!(
        twinvq_encoder_set_headroom_db(encoder, f32::NAN),
        TWINVQ_ERR_INVALID_ARGUMENT
    );

    twinvq_encoder_free(encoder);
}

#[test]
fn invalid_arguments_are_reported() {
    let mut output = TwinVqBuffer {
        data: ptr::null_mut(),
        size: 0,
    };
    assert_eq!(
        twinvq_encoder_encode_interleaved(
            ptr::null_mut(),
            ptr::null(),
            0,
            None,
            ptr::null_mut(),
            &mut output,
        ),
        TWINVQ_ERR_INVALID_ARGUMENT
    );

    assert!(twinvq_reader_new_memory(ptr::null(), 0).is_null());
    assert_ne!(crate::twinvq_last_error_code(), TWINVQ_OK);

    assert_eq!(
        twinvq_audio_interleaved(ptr::null(), ptr::null_mut(), 0, ptr::null_mut()),
        TWINVQ_ERR_INVALID_ARGUMENT
    );

    let decoder = twinvq_decoder_new(8000, 1, 8000);
    assert!(!decoder.is_null(), "{}", last_error());
    let block_align = twinvq_decoder_block_align(decoder);
    let packet = vec![0u8; block_align];
    let mut samples = 0;
    let mut output = vec![0.0f32; 1];
    assert_eq!(
        twinvq_decoder_decode_packet(
            decoder,
            packet.as_ptr(),
            packet.len(),
            output.as_mut_ptr(),
            0,
            &mut samples,
        ),
        TWINVQ_ERR_OUTPUT_TOO_SMALL
    );
    twinvq_decoder_free(decoder);
}
