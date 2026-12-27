use std::ffi::c_char;
use std::ptr;

use twinvq_core::{VqfInfo, VqfMetadata};

use crate::error::FfiError;
use crate::types::TwinVqInfo;
use crate::util::{
    as_mut, as_ref, cstr_to_str, fill_info, output_too_small, slice_from_ptr_mut, MetadataView,
};

pub struct TwinVqAudio {
    info: VqfInfo,
    metadata: VqfMetadata,
    metadata_view: MetadataView,
    planes: Vec<Vec<f32>>,
}

impl TwinVqAudio {
    pub fn new(info: VqfInfo, metadata: VqfMetadata, planes: Vec<Vec<f32>>) -> Self {
        let metadata_view = MetadataView::new(&metadata);
        Self {
            info,
            metadata,
            metadata_view,
            planes,
        }
    }

    pub fn info(&self) -> &VqfInfo {
        &self.info
    }

    pub fn sample_count(&self) -> usize {
        self.planes.first().map_or(0, Vec::len)
    }

    pub fn channels(&self) -> usize {
        self.info.channels as usize
    }

    #[allow(dead_code)]
    pub fn metadata(&self) -> &VqfMetadata {
        &self.metadata
    }

    pub fn metadata_view(&self) -> &MetadataView {
        &self.metadata_view
    }
}

#[no_mangle]
pub extern "C" fn twinvq_audio_free(audio: *mut TwinVqAudio) {
    let _ = crate::error::catch_ffi(|| {
        if !audio.is_null() {
            unsafe {
                drop(Box::from_raw(audio));
            }
        }
        Ok(())
    });
}

#[no_mangle]
pub extern "C" fn twinvq_audio_info(audio: *const TwinVqAudio, out: *mut TwinVqInfo) -> i32 {
    ffi_status!({
        let audio = unsafe { as_ref(audio)? };
        fill_info(audio.info(), out)?;
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_audio_channels(audio: *const TwinVqAudio) -> usize {
    ffi_value!(
        {
            let audio = unsafe { as_ref(audio)? };
            Ok(audio.channels())
        },
        0
    )
}

#[no_mangle]
pub extern "C" fn twinvq_audio_sample_count(audio: *const TwinVqAudio) -> usize {
    ffi_value!(
        {
            let audio = unsafe { as_ref(audio)? };
            Ok(audio.sample_count())
        },
        0
    )
}

#[no_mangle]
pub extern "C" fn twinvq_audio_sample_rate(audio: *const TwinVqAudio) -> u32 {
    ffi_value!(
        {
            let audio = unsafe { as_ref(audio)? };
            Ok(audio.info().sample_rate)
        },
        0
    )
}

#[no_mangle]
pub extern "C" fn twinvq_audio_metadata_count(audio: *const TwinVqAudio) -> usize {
    ffi_value!(
        {
            let audio = unsafe { as_ref(audio)? };
            Ok(audio.metadata_view().count())
        },
        0
    )
}

#[no_mangle]
pub extern "C" fn twinvq_audio_metadata_at(
    audio: *const TwinVqAudio,
    index: usize,
    out_key: *mut *const c_char,
    out_value: *mut *const c_char,
) -> i32 {
    ffi_status!({
        let audio = unsafe { as_ref(audio)? };
        let out_key = unsafe { as_mut(out_key)? };
        let out_value = unsafe { as_mut(out_value)? };
        match audio.metadata_view().at(index) {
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
pub extern "C" fn twinvq_audio_metadata_get(
    audio: *const TwinVqAudio,
    key: *const c_char,
    out_value: *mut *const c_char,
) -> i32 {
    ffi_status!({
        let audio = unsafe { as_ref(audio)? };
        let key = unsafe { cstr_to_str(key)? };
        let out_value = unsafe { as_mut(out_value)? };
        *out_value = audio.metadata_view().get(key).unwrap_or(ptr::null());
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_audio_plane(audio: *const TwinVqAudio, channel: usize) -> *const f32 {
    ffi_value!(
        {
            let audio = unsafe { as_ref(audio)? };
            match audio.planes.get(channel) {
                Some(plane) => Ok(plane.as_ptr()),
                None => Err(FfiError::invalid(format!(
                    "audio channel {channel} is out of range"
                ))),
            }
        },
        ptr::null()
    )
}

#[no_mangle]
pub extern "C" fn twinvq_audio_interleaved(
    audio: *const TwinVqAudio,
    out: *mut f32,
    out_len: usize,
    written: *mut usize,
) -> i32 {
    ffi_status!({
        let audio = unsafe { as_ref(audio)? };
        let written = unsafe { as_mut(written)? };
        let channels = audio.planes.len();
        let frames = audio.sample_count();
        let required = frames
            .checked_mul(channels)
            .ok_or_else(|| FfiError::internal("interleaved sample count overflow"))?;
        *written = required;
        if out_len < required {
            return Err(output_too_small(out_len, required));
        }
        let out = unsafe { slice_from_ptr_mut(out, required)? };
        let mut index = 0;
        for frame in 0..frames {
            for plane in &audio.planes {
                out[index] = plane[frame];
                index += 1;
            }
        }
        Ok(())
    })
}
