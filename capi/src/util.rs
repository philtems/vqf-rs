use std::ffi::{c_char, CStr, CString};
use std::mem::size_of;
use std::ptr;

use twinvq_core::{EncodePhase, EncodeProgress, VqfInfo, VqfMetadata};

use crate::error::FfiError;
use crate::types::{
    TwinVqBuffer, TwinVqDecodeProgress, TwinVqEncodeProgress, TwinVqInfo,
    TWINVQ_ERR_OUTPUT_TOO_SMALL,
};

pub unsafe fn as_ref<'a, T>(ptr: *const T) -> Result<&'a T, FfiError> {
    unsafe { ptr.as_ref() }.ok_or_else(|| FfiError::invalid("null pointer"))
}

pub unsafe fn as_mut<'a, T>(ptr: *mut T) -> Result<&'a mut T, FfiError> {
    unsafe { ptr.as_mut() }.ok_or_else(|| FfiError::invalid("null pointer"))
}

pub unsafe fn slice_from_ptr<'a, T>(ptr: *const T, len: usize) -> Result<&'a [T], FfiError> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err(FfiError::invalid("null pointer for a non-empty slice"));
    }
    if size_of::<T>() == 0 {
        return Ok(&[]);
    }
    if len > isize::MAX as usize / size_of::<T>() {
        return Err(FfiError::invalid("slice length overflows isize"));
    }
    Ok(unsafe { std::slice::from_raw_parts(ptr, len) })
}

pub unsafe fn slice_from_ptr_mut<'a, T>(ptr: *mut T, len: usize) -> Result<&'a mut [T], FfiError> {
    if len == 0 {
        return Ok(&mut []);
    }
    if ptr.is_null() {
        return Err(FfiError::invalid("null pointer for a non-empty slice"));
    }
    if size_of::<T>() == 0 {
        return Ok(&mut []);
    }
    if len > isize::MAX as usize / size_of::<T>() {
        return Err(FfiError::invalid("slice length overflows isize"));
    }
    Ok(unsafe { std::slice::from_raw_parts_mut(ptr, len) })
}

pub unsafe fn cstr_to_str<'a>(ptr: *const c_char) -> Result<&'a str, FfiError> {
    if ptr.is_null() {
        return Err(FfiError::invalid("null string pointer"));
    }
    Ok(unsafe { CStr::from_ptr(ptr) }.to_str()?)
}

pub fn fill_info(info: &VqfInfo, out: *mut TwinVqInfo) -> Result<(), FfiError> {
    let out = unsafe { as_mut(out)? };
    *out = TwinVqInfo {
        channels: info.channels,
        sample_rate: info.sample_rate,
        bit_rate: info.bit_rate,
        bit_rate_per_channel: info.bit_rate_per_channel,
        rate_flag: info.rate_flag,
        frame_bits: info.frame_bits,
        frame_size: info.frame_size,
        extradata: info.extradata,
    };
    Ok(())
}

fn to_cstring(value: &str) -> CString {
    CString::new(value).unwrap_or_else(|_| {
        CString::new(value.replace('\0', " "))
            .unwrap_or_else(|_| CString::new("twinvq metadata").expect("static CString"))
    })
}

/// Owned, NUL-terminated view of VQF metadata.  Returned pointers stay valid
/// until the view is rebuilt or the owning handle is freed.
#[derive(Debug, Default)]
pub struct MetadataView {
    entries: Vec<(CString, CString)>,
}

impl MetadataView {
    pub fn new(metadata: &VqfMetadata) -> Self {
        let mut view = Self::default();
        view.rebuild(metadata);
        view
    }

    pub fn rebuild(&mut self, metadata: &VqfMetadata) {
        self.entries.clear();
        self.entries.extend(
            metadata
                .iter()
                .map(|(key, value)| (to_cstring(key), to_cstring(value))),
        );
    }

    pub fn count(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&self, key: &str) -> Option<*const c_char> {
        self.entries
            .iter()
            .find(|(candidate, _)| {
                candidate
                    .to_str()
                    .map(|candidate| candidate.eq_ignore_ascii_case(key))
                    .unwrap_or(false)
            })
            .map(|(_, value)| value.as_ptr())
    }

    pub fn at(&self, index: usize) -> Option<(*const c_char, *const c_char)> {
        self.entries
            .get(index)
            .map(|(key, value)| (key.as_ptr(), value.as_ptr()))
    }
}

pub fn set_buffer_out(out: *mut TwinVqBuffer, data: Vec<u8>) -> Result<(), FfiError> {
    let out = unsafe { as_mut(out)? };
    if data.is_empty() {
        out.data = ptr::null_mut();
        out.size = 0;
        return Ok(());
    }
    let boxed = data.into_boxed_slice();
    let size = boxed.len();
    out.data = Box::into_raw(boxed) as *mut u8;
    out.size = size;
    Ok(())
}

pub fn clear_buffer_out(out: *mut TwinVqBuffer) {
    if let Some(out) = unsafe { out.as_mut() } {
        out.data = ptr::null_mut();
        out.size = 0;
    }
}

pub unsafe fn free_buffer(out: *mut TwinVqBuffer) -> Result<(), FfiError> {
    if out.is_null() {
        return Ok(());
    }
    let out = unsafe { &mut *out };
    if !out.data.is_null() {
        let slice = ptr::slice_from_raw_parts_mut(out.data, out.size);
        unsafe {
            drop(Box::from_raw(slice));
        }
    }
    out.data = ptr::null_mut();
    out.size = 0;
    Ok(())
}

impl From<EncodeProgress> for TwinVqEncodeProgress {
    fn from(value: EncodeProgress) -> Self {
        let phase = match value.phase {
            EncodePhase::Preparing => 0,
            EncodePhase::Encoding => 1,
            EncodePhase::Finalizing => 2,
            _ => 1,
        };
        Self {
            phase,
            frames_done: value.frames_done,
            frames_total: value.frames_total,
            audio_frames_done: value.audio_frames_done,
            audio_frames_total: value.audio_frames_total,
            frame_size: value.frame_size,
            input_samples: value.input_samples,
            fraction: value.fraction(),
            audio_fraction: value.audio_fraction(),
            samples_done: value.samples_done(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DecodeStats {
    pub bytes_done: u64,
    pub packets_done: u64,
    pub samples_done: u64,
}

pub fn decode_progress(
    info: &VqfInfo,
    bytes_total: u64,
    stats: DecodeStats,
    final_progress: bool,
) -> TwinVqDecodeProgress {
    let packets_total = if info.frame_bits == 0 || bytes_total == 0 {
        0
    } else {
        (bytes_total.saturating_mul(8) + info.frame_bits - 1) / info.frame_bits
    };
    let fraction = if final_progress {
        1.0
    } else if bytes_total == 0 {
        -1.0
    } else {
        (stats.bytes_done as f64 / bytes_total as f64).clamp(0.0, 1.0)
    };
    TwinVqDecodeProgress {
        bytes_done: stats.bytes_done,
        bytes_total,
        packets_done: stats.packets_done,
        packets_total,
        samples_done: stats.samples_done,
        fraction,
    }
}

pub fn output_too_small(size: usize, expected: usize) -> FfiError {
    FfiError::new(
        TWINVQ_ERR_OUTPUT_TOO_SMALL,
        format!("output buffer is too small ({size}, expected {expected})"),
    )
}
