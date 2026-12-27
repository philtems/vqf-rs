use twinvq_core::{DecodeStatus, TwinVqConfig, TwinVqDecoder};

use crate::error::FfiError;
use crate::types::TwinVqStatus;
use crate::util::{as_mut, as_ref, output_too_small, slice_from_ptr, slice_from_ptr_mut};

pub struct TwinVqDecoderHandle {
    inner: TwinVqDecoder,
}

#[no_mangle]
pub extern "C" fn twinvq_decoder_new(
    sample_rate: u32,
    channels: u8,
    total_bit_rate: u32,
) -> *mut TwinVqDecoderHandle {
    ffi_ptr!({
        let config = TwinVqConfig::new(sample_rate, channels, total_bit_rate);
        let inner = TwinVqDecoder::new(config)?;
        Ok(Box::into_raw(Box::new(TwinVqDecoderHandle { inner })))
    })
}

#[no_mangle]
pub extern "C" fn twinvq_decoder_free(decoder: *mut TwinVqDecoderHandle) {
    let _ = crate::error::catch_ffi(|| {
        if !decoder.is_null() {
            unsafe {
                drop(Box::from_raw(decoder));
            }
        }
        Ok(())
    });
}

#[no_mangle]
pub extern "C" fn twinvq_decoder_sample_rate(decoder: *const TwinVqDecoderHandle) -> u32 {
    ffi_value!(
        {
            let decoder = unsafe { as_ref(decoder)? };
            Ok(decoder.inner.sample_rate())
        },
        0
    )
}

#[no_mangle]
pub extern "C" fn twinvq_decoder_channels(decoder: *const TwinVqDecoderHandle) -> usize {
    ffi_value!(
        {
            let decoder = unsafe { as_ref(decoder)? };
            Ok(decoder.inner.channels())
        },
        0
    )
}

#[no_mangle]
pub extern "C" fn twinvq_decoder_frame_size(decoder: *const TwinVqDecoderHandle) -> usize {
    ffi_value!(
        {
            let decoder = unsafe { as_ref(decoder)? };
            Ok(decoder.inner.frame_size())
        },
        0
    )
}

#[no_mangle]
pub extern "C" fn twinvq_decoder_block_align(decoder: *const TwinVqDecoderHandle) -> usize {
    ffi_value!(
        {
            let decoder = unsafe { as_ref(decoder)? };
            Ok(decoder.inner.block_align())
        },
        0
    )
}

#[no_mangle]
pub extern "C" fn twinvq_decoder_frames_per_packet(decoder: *const TwinVqDecoderHandle) -> usize {
    ffi_value!(
        {
            let decoder = unsafe { as_ref(decoder)? };
            Ok(decoder.inner.frames_per_packet())
        },
        0
    )
}

#[no_mangle]
pub extern "C" fn twinvq_decoder_decode_packet(
    decoder: *mut TwinVqDecoderHandle,
    packet: *const u8,
    packet_size: usize,
    planar_out: *mut f32,
    out_len: usize,
    samples_out: *mut usize,
) -> TwinVqStatus {
    ffi_status!({
        let decoder = unsafe { as_mut(decoder)? };
        let samples_out = unsafe { as_mut(samples_out)? };
        *samples_out = 0;
        let packet = unsafe { slice_from_ptr(packet, packet_size)? };
        let expected = decoder
            .inner
            .channels()
            .checked_mul(decoder.inner.frame_size())
            .ok_or_else(|| FfiError::internal("decoder output size overflow"))?;
        if out_len < expected {
            return Err(output_too_small(out_len, expected));
        }
        let output = unsafe { slice_from_ptr_mut(planar_out, expected)? };
        match decoder.inner.decode_packet_into(packet, output)? {
            DecodeStatus::Priming => {
                *samples_out = 0;
            }
            DecodeStatus::Decoded { samples } => {
                *samples_out = samples;
            }
        }
        Ok(())
    })
}
