use std::ffi::{c_char, c_void};
use std::fs;
use std::ptr;
use std::sync::OnceLock;

use twinvq_core::{VqfEncoder, VqfEncoderConfig};

use crate::error::FfiError;
use crate::types::{
    TwinVqBuffer, TwinVqEncodeProgress, TwinVqEncodeProgressCallback, TwinVqEncoderConfig,
    TwinVqInfo, TWINVQ_ERR_INTERNAL,
};
use crate::util::{
    as_mut, as_ref, clear_buffer_out, cstr_to_str, fill_info, output_too_small, set_buffer_out,
    slice_from_ptr, MetadataView,
};

static POOL_INIT: OnceLock<Result<(), String>> = OnceLock::new();

fn default_thread_count() -> usize {
    std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .saturating_sub(2)
        .max(1)
}

fn init_pool_with(threads: usize) -> Result<(), String> {
    POOL_INIT
        .get_or_init(|| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build_global()
                .map_err(|error| error.to_string())
        })
        .clone()
}

fn ensure_pool() {
    let _ = init_pool_with(default_thread_count());
}

pub struct TwinVqEncoder {
    inner: VqfEncoder,
    metadata_view: MetadataView,
}

#[no_mangle]
pub extern "C" fn twinvq_set_threads(threads: u32) -> i32 {
    ffi_status!({
        if threads == 0 {
            return Err(FfiError::invalid("thread count must be at least 1"));
        }
        init_pool_with(threads as usize).map_err(|error| {
            FfiError::new(
                TWINVQ_ERR_INTERNAL,
                format!("could not initialise the Rayon thread pool: {error}"),
            )
        })?;
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_new(
    sample_rate: u32,
    channels: u8,
    bit_rate_per_channel: u32,
) -> *mut TwinVqEncoder {
    ffi_ptr!({
        let config = VqfEncoderConfig::new(sample_rate, channels, bit_rate_per_channel);
        let inner = VqfEncoder::new(config)?;
        Ok(Box::into_raw(Box::new(TwinVqEncoder {
            inner,
            metadata_view: MetadataView::default(),
        })))
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_free(encoder: *mut TwinVqEncoder) {
    let _ = crate::error::catch_ffi(|| {
        if !encoder.is_null() {
            unsafe {
                drop(Box::from_raw(encoder));
            }
        }
        Ok(())
    });
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_config(
    encoder: *const TwinVqEncoder,
    out: *mut TwinVqEncoderConfig,
) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_ref(encoder)? };
        let out = unsafe { as_mut(out)? };
        let config = encoder.inner.config();
        *out = TwinVqEncoderConfig {
            sample_rate: config.sample_rate,
            channels: config.channels,
            bit_rate_per_channel: config.bit_rate_per_channel,
        };
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_info(encoder: *const TwinVqEncoder, out: *mut TwinVqInfo) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_ref(encoder)? };
        fill_info(encoder.inner.info(), out)?;
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_frame_size(encoder: *const TwinVqEncoder) -> usize {
    ffi_value!(
        {
            let encoder = unsafe { as_ref(encoder)? };
            Ok(encoder.inner.frame_size())
        },
        0
    )
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_channels(encoder: *const TwinVqEncoder) -> usize {
    ffi_value!(
        {
            let encoder = unsafe { as_ref(encoder)? };
            Ok(encoder.inner.channels())
        },
        0
    )
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_metadata_count(encoder: *const TwinVqEncoder) -> usize {
    ffi_value!(
        {
            let encoder = unsafe { as_ref(encoder)? };
            Ok(encoder.metadata_view.count())
        },
        0
    )
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_metadata_at(
    encoder: *const TwinVqEncoder,
    index: usize,
    out_key: *mut *const c_char,
    out_value: *mut *const c_char,
) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_ref(encoder)? };
        let out_key = unsafe { as_mut(out_key)? };
        let out_value = unsafe { as_mut(out_value)? };
        match encoder.metadata_view.at(index) {
            Some((key, value)) => {
                *out_key = key;
                *out_value = value;
                Ok(())
            }
            None => Err(FfiError::invalid(format!(
                "metadata index {index} is out of range"
            ))),
        }
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_metadata_get(
    encoder: *const TwinVqEncoder,
    key: *const c_char,
    out_value: *mut *const c_char,
) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_ref(encoder)? };
        let key = unsafe { cstr_to_str(key)? };
        let out_value = unsafe { as_mut(out_value)? };
        *out_value = encoder.metadata_view.get(key).unwrap_or(ptr::null());
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_metadata_set(
    encoder: *mut TwinVqEncoder,
    key: *const c_char,
    value: *const c_char,
) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_mut(encoder)? };
        let key = unsafe { cstr_to_str(key)? };
        let value = unsafe { cstr_to_str(value)? };
        encoder.inner.metadata_mut().insert(key, value);
        encoder.metadata_view.rebuild(encoder.inner.metadata());
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_metadata_clear(encoder: *mut TwinVqEncoder) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_mut(encoder)? };
        encoder.inner.metadata_mut().clear();
        encoder.metadata_view.rebuild(encoder.inner.metadata());
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_set_input_gain(encoder: *mut TwinVqEncoder, gain: f32) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_mut(encoder)? };
        if !gain.is_finite() || gain <= 0.0 {
            return Err(FfiError::invalid("input gain must be finite and > 0"));
        }
        encoder.inner.set_input_gain(gain);
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_set_headroom_db(encoder: *mut TwinVqEncoder, db: f32) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_mut(encoder)? };
        if !db.is_finite() {
            return Err(FfiError::invalid("headroom must be finite"));
        }
        encoder.inner.set_headroom_db(db);
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_set_force_short_frames(
    encoder: *mut TwinVqEncoder,
    enable: i32,
) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_mut(encoder)? };
        encoder.inner.set_force_short_frames(enable != 0);
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_set_force_medium_frames(
    encoder: *mut TwinVqEncoder,
    enable: i32,
) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_mut(encoder)? };
        encoder.inner.set_force_medium_frames(enable != 0);
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_set_auto_medium(encoder: *mut TwinVqEncoder, enable: i32) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_mut(encoder)? };
        encoder.inner.set_auto_medium(enable != 0);
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_set_auto_window_switching(
    encoder: *mut TwinVqEncoder,
    enable: i32,
) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_mut(encoder)? };
        encoder.inner.set_auto_window_switching(enable != 0);
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_set_window_hangover(
    encoder: *mut TwinVqEncoder,
    frames: u8,
) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_mut(encoder)? };
        encoder.inner.set_window_hangover(frames);
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_window_types(
    encoder: *const TwinVqEncoder,
    out: *mut u8,
    capacity: usize,
    count: *mut usize,
) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_ref(encoder)? };
        let count = unsafe { as_mut(count)? };
        let types = encoder.inner.window_types();
        *count = types.len();
        if out.is_null() {
            return Ok(());
        }
        if capacity < types.len() {
            return Err(output_too_small(capacity, types.len()));
        }
        if !types.is_empty() {
            unsafe {
                ptr::copy_nonoverlapping(types.as_ptr(), out, types.len());
            }
        }
        Ok(())
    })
}

fn encode_interleaved_impl(
    encoder: &mut VqfEncoder,
    samples: &[f32],
    progress: TwinVqEncodeProgressCallback,
    user: *mut c_void,
) -> Result<Vec<u8>, FfiError> {
    ensure_pool();
    let result = match progress {
        Some(callback) => encoder.encode_interleaved_with_progress(samples, |snapshot| {
            let snapshot = TwinVqEncodeProgress::from(snapshot);
            callback(user, &snapshot);
        }),
        None => encoder.encode_interleaved(samples),
    };
    Ok(result?)
}

fn encode_planar_impl(
    encoder: &mut VqfEncoder,
    planes: &[&[f32]],
    progress: TwinVqEncodeProgressCallback,
    user: *mut c_void,
) -> Result<Vec<u8>, FfiError> {
    ensure_pool();
    let result = match progress {
        Some(callback) => encoder.encode_planar_with_progress(planes, |snapshot| {
            let snapshot = TwinVqEncodeProgress::from(snapshot);
            callback(user, &snapshot);
        }),
        None => encoder.encode_planar(planes),
    };
    Ok(result?)
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_encode_interleaved(
    encoder: *mut TwinVqEncoder,
    samples: *const f32,
    frames: usize,
    progress: TwinVqEncodeProgressCallback,
    user: *mut c_void,
    out: *mut TwinVqBuffer,
) -> i32 {
    ffi_status!({
        if out.is_null() {
            return Err(FfiError::invalid("null output buffer"));
        }
        clear_buffer_out(out);
        let encoder = unsafe { as_mut(encoder)? };
        let channels = encoder.inner.channels();
        let sample_count = frames
            .checked_mul(channels)
            .ok_or_else(|| FfiError::invalid("sample count overflow"))?;
        let samples = unsafe { slice_from_ptr(samples, sample_count)? };
        let data = encode_interleaved_impl(&mut encoder.inner, samples, progress, user)?;
        set_buffer_out(out, data)?;
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_encode_planar(
    encoder: *mut TwinVqEncoder,
    planes: *const *const f32,
    frames: usize,
    progress: TwinVqEncodeProgressCallback,
    user: *mut c_void,
    out: *mut TwinVqBuffer,
) -> i32 {
    ffi_status!({
        if out.is_null() {
            return Err(FfiError::invalid("null output buffer"));
        }
        clear_buffer_out(out);
        let encoder = unsafe { as_mut(encoder)? };
        let channels = encoder.inner.channels();
        if planes.is_null() {
            return Err(FfiError::invalid("null channel plane array"));
        }
        let mut slices = Vec::with_capacity(channels);
        for channel in 0..channels {
            let plane = unsafe { *planes.add(channel) };
            slices.push(unsafe { slice_from_ptr(plane, frames)? });
        }
        let data = encode_planar_impl(&mut encoder.inner, &slices, progress, user)?;
        set_buffer_out(out, data)?;
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encoder_encode_interleaved_to_file(
    encoder: *mut TwinVqEncoder,
    samples: *const f32,
    frames: usize,
    progress: TwinVqEncodeProgressCallback,
    user: *mut c_void,
    path: *const c_char,
) -> i32 {
    ffi_status!({
        let encoder = unsafe { as_mut(encoder)? };
        let path = unsafe { cstr_to_str(path)? };
        let channels = encoder.inner.channels();
        let sample_count = frames
            .checked_mul(channels)
            .ok_or_else(|| FfiError::invalid("sample count overflow"))?;
        let samples = unsafe { slice_from_ptr(samples, sample_count)? };
        let data = encode_interleaved_impl(&mut encoder.inner, samples, progress, user)?;
        fs::write(path, data)?;
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encode_interleaved(
    sample_rate: u32,
    channels: u8,
    bit_rate_per_channel: u32,
    samples: *const f32,
    frames: usize,
    progress: TwinVqEncodeProgressCallback,
    user: *mut c_void,
    out: *mut TwinVqBuffer,
) -> i32 {
    ffi_status!({
        if out.is_null() {
            return Err(FfiError::invalid("null output buffer"));
        }
        clear_buffer_out(out);
        let config = VqfEncoderConfig::new(sample_rate, channels, bit_rate_per_channel);
        let mut encoder = VqfEncoder::new(config)?;
        let channels = encoder.channels();
        let sample_count = frames
            .checked_mul(channels)
            .ok_or_else(|| FfiError::invalid("sample count overflow"))?;
        let samples = unsafe { slice_from_ptr(samples, sample_count)? };
        let data = encode_interleaved_impl(&mut encoder, samples, progress, user)?;
        set_buffer_out(out, data)?;
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_encode_planar(
    sample_rate: u32,
    channels: u8,
    bit_rate_per_channel: u32,
    planes: *const *const f32,
    frames: usize,
    progress: TwinVqEncodeProgressCallback,
    user: *mut c_void,
    out: *mut TwinVqBuffer,
) -> i32 {
    ffi_status!({
        if out.is_null() {
            return Err(FfiError::invalid("null output buffer"));
        }
        clear_buffer_out(out);
        let config = VqfEncoderConfig::new(sample_rate, channels, bit_rate_per_channel);
        let mut encoder = VqfEncoder::new(config)?;
        let channel_count = encoder.channels();
        if planes.is_null() {
            return Err(FfiError::invalid("null channel plane array"));
        }
        let mut slices = Vec::with_capacity(channel_count);
        for channel in 0..channel_count {
            let plane = unsafe { *planes.add(channel) };
            slices.push(unsafe { slice_from_ptr(plane, frames)? });
        }
        let data = encode_planar_impl(&mut encoder, &slices, progress, user)?;
        set_buffer_out(out, data)?;
        Ok(())
    })
}
