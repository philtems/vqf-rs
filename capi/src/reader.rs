use std::ffi::{c_char, c_void};
use std::fs::File;
use std::io::{self, BufReader, Cursor, Read, Seek, SeekFrom};
use std::ptr;

use twinvq_core::{VqfInfo, VqfReader};

use crate::audio::TwinVqAudio;
use crate::error::FfiError;
use crate::types::{TwinVqBuffer, TwinVqDecodeProgressCallback, TwinVqFrameCallback, TwinVqInfo};
use crate::util::{
    as_mut, as_ref, clear_buffer_out, cstr_to_str, decode_progress, fill_info, output_too_small,
    set_buffer_out, slice_from_ptr, DecodeStats, MetadataView,
};

enum ReaderInput {
    File(BufReader<File>),
    Memory(Cursor<Vec<u8>>),
}

impl Read for ReaderInput {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::File(reader) => reader.read(buf),
            Self::Memory(reader) => reader.read(buf),
        }
    }
}

pub struct TwinVqReader {
    inner: VqfReader<ReaderInput>,
    info: VqfInfo,
    metadata_view: MetadataView,
    bytes_total: u64,
    stats: DecodeStats,
}

impl TwinVqReader {
    fn new(inner: VqfReader<ReaderInput>, bytes_total: u64) -> Self {
        let info = inner.info().clone();
        let metadata = inner.metadata().clone();
        let metadata_view = MetadataView::new(&metadata);
        Self {
            inner,
            info,
            metadata_view,
            bytes_total,
            stats: DecodeStats::default(),
        }
    }

    fn read_packet(&mut self, packet: &mut Vec<u8>) -> Result<bool, FfiError> {
        let has_packet = self.inner.read_packet(packet)?;
        if has_packet {
            let payload = packet.len().saturating_sub(2) as u64;
            self.stats.bytes_done = self.stats.bytes_done.saturating_add(payload);
            self.stats.packets_done = self.stats.packets_done.saturating_add(1);
        }
        Ok(has_packet)
    }

    fn decode_all(
        &mut self,
        progress: TwinVqDecodeProgressCallback,
        user: *mut c_void,
    ) -> Result<TwinVqAudio, FfiError> {
        decode_all_impl(
            &mut self.inner,
            self.bytes_total,
            &mut self.stats,
            progress,
            user,
        )
    }

    fn decode_frames(
        &mut self,
        frame_callback: TwinVqFrameCallback,
        progress: TwinVqDecodeProgressCallback,
        user: *mut c_void,
    ) -> Result<(), FfiError> {
        decode_frames_impl(
            &mut self.inner,
            self.bytes_total,
            &mut self.stats,
            frame_callback,
            progress,
            user,
        )
    }
}

fn compute_data_bytes(total_len: u64, fixed: &[u8]) -> u64 {
    if fixed.len() < 16 {
        return 0;
    }
    let header_size = u32::from_be_bytes([fixed[12], fixed[13], fixed[14], fixed[15]]) as u64;
    let data_offset = 16u64
        .checked_add(header_size)
        .and_then(|value| value.checked_add(4));
    match data_offset {
        Some(offset) if total_len >= offset => total_len - offset,
        _ => 0,
    }
}

fn decode_all_impl<R: Read>(
    reader: &mut VqfReader<R>,
    bytes_total: u64,
    stats: &mut DecodeStats,
    progress: TwinVqDecodeProgressCallback,
    user: *mut c_void,
) -> Result<TwinVqAudio, FfiError> {
    let info = reader.info().clone();
    let metadata = reader.metadata().clone();
    let channels = info.channels as usize;
    let mut planes: Vec<Vec<f32>> = (0..channels).map(|_| Vec::new()).collect();
    let mut decoder = reader.decoder()?;
    let mut packet = Vec::new();

    while reader.read_packet(&mut packet)? {
        stats.bytes_done = stats
            .bytes_done
            .saturating_add(packet.len().saturating_sub(2) as u64);
        stats.packets_done = stats.packets_done.saturating_add(1);
        if let Some(frame) = decoder.decode_packet(&packet)? {
            stats.samples_done = stats.samples_done.saturating_add(frame.samples as u64);
            for (channel, plane) in planes.iter_mut().enumerate() {
                let start = channel * frame.samples;
                plane.extend_from_slice(&frame.data[start..start + frame.samples]);
            }
        }
        if let Some(callback) = progress {
            let snapshot = decode_progress(&info, bytes_total, *stats, false);
            callback(user, &snapshot);
        }
    }

    let final_snapshot = decode_progress(&info, bytes_total, *stats, true);
    if let Some(callback) = progress {
        callback(user, &final_snapshot);
    }

    Ok(TwinVqAudio::new(info, metadata, planes))
}

fn decode_frames_impl<R: Read>(
    reader: &mut VqfReader<R>,
    bytes_total: u64,
    stats: &mut DecodeStats,
    frame_callback: TwinVqFrameCallback,
    progress: TwinVqDecodeProgressCallback,
    user: *mut c_void,
) -> Result<(), FfiError> {
    let info = reader.info().clone();
    let mut decoder = reader.decoder()?;
    let mut packet = Vec::new();

    while reader.read_packet(&mut packet)? {
        stats.bytes_done = stats
            .bytes_done
            .saturating_add(packet.len().saturating_sub(2) as u64);
        stats.packets_done = stats.packets_done.saturating_add(1);
        if let Some(frame) = decoder.decode_packet(&packet)? {
            stats.samples_done = stats.samples_done.saturating_add(frame.samples as u64);
            let snapshot = decode_progress(&info, bytes_total, *stats, false);
            if let Some(callback) = frame_callback {
                let channels = frame.channels;
                let samples = frame.samples;
                let mut pointers = Vec::with_capacity(channels);
                for channel in 0..channels {
                    pointers.push(frame.data[channel * samples..].as_ptr());
                }
                callback(user, pointers.as_ptr(), samples, channels, &snapshot);
            }
            if let Some(callback) = progress {
                callback(user, &snapshot);
            }
        } else if let Some(callback) = progress {
            let snapshot = decode_progress(&info, bytes_total, *stats, false);
            callback(user, &snapshot);
        }
    }

    let final_snapshot = decode_progress(&info, bytes_total, *stats, true);
    if let Some(callback) = progress {
        callback(user, &final_snapshot);
    }
    Ok(())
}

#[no_mangle]
pub extern "C" fn twinvq_reader_new_file(path: *const c_char) -> *mut TwinVqReader {
    ffi_ptr!({
        let path = unsafe { cstr_to_str(path)? };
        let mut file = File::open(path)?;
        let file_len = file.metadata()?.len();
        let mut fixed = [0u8; 16];
        let header_ok = file.read_exact(&mut fixed).is_ok();
        file.seek(SeekFrom::Start(0))?;
        let bytes_total = if header_ok {
            compute_data_bytes(file_len, &fixed)
        } else {
            0
        };
        let reader = VqfReader::new(ReaderInput::File(BufReader::new(file)))?;
        Ok(Box::into_raw(Box::new(TwinVqReader::new(
            reader,
            bytes_total,
        ))))
    })
}

#[no_mangle]
pub extern "C" fn twinvq_reader_new_memory(data: *const u8, size: usize) -> *mut TwinVqReader {
    ffi_ptr!({
        let data = unsafe { slice_from_ptr(data, size)? };
        let mut fixed = [0u8; 16];
        let header_ok = data.len() >= 16;
        if header_ok {
            fixed.copy_from_slice(&data[..16]);
        }
        let bytes_total = if header_ok {
            compute_data_bytes(size as u64, &fixed)
        } else {
            0
        };
        let owned = data.to_vec();
        let reader = VqfReader::new(ReaderInput::Memory(Cursor::new(owned)))?;
        Ok(Box::into_raw(Box::new(TwinVqReader::new(
            reader,
            bytes_total,
        ))))
    })
}

#[no_mangle]
pub extern "C" fn twinvq_reader_free(reader: *mut TwinVqReader) {
    let _ = crate::error::catch_ffi(|| {
        if !reader.is_null() {
            unsafe {
                drop(Box::from_raw(reader));
            }
        }
        Ok(())
    });
}

#[no_mangle]
pub extern "C" fn twinvq_reader_info(reader: *const TwinVqReader, out: *mut TwinVqInfo) -> i32 {
    ffi_status!({
        let reader = unsafe { as_ref(reader)? };
        fill_info(&reader.info, out)?;
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_reader_metadata_count(reader: *const TwinVqReader) -> usize {
    ffi_value!(
        {
            let reader = unsafe { as_ref(reader)? };
            Ok(reader.metadata_view.count())
        },
        0
    )
}

#[no_mangle]
pub extern "C" fn twinvq_reader_metadata_at(
    reader: *const TwinVqReader,
    index: usize,
    out_key: *mut *const c_char,
    out_value: *mut *const c_char,
) -> i32 {
    ffi_status!({
        let reader = unsafe { as_ref(reader)? };
        let out_key = unsafe { as_mut(out_key)? };
        let out_value = unsafe { as_mut(out_value)? };
        match reader.metadata_view.at(index) {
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
pub extern "C" fn twinvq_reader_metadata_get(
    reader: *const TwinVqReader,
    key: *const c_char,
    out_value: *mut *const c_char,
) -> i32 {
    ffi_status!({
        let reader = unsafe { as_ref(reader)? };
        let key = unsafe { cstr_to_str(key)? };
        let out_value = unsafe { as_mut(out_value)? };
        *out_value = reader.metadata_view.get(key).unwrap_or(ptr::null());
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_reader_max_packet_size(reader: *const TwinVqReader) -> usize {
    ffi_value!(
        {
            let reader = unsafe { as_ref(reader)? };
            let payload = reader.info.frame_bits.saturating_add(7) / 8;
            let payload = usize::try_from(payload)?;
            Ok(payload.checked_add(2).unwrap_or(0))
        },
        0
    )
}

#[no_mangle]
pub extern "C" fn twinvq_reader_read_packet(
    reader: *mut TwinVqReader,
    packet: *mut u8,
    capacity: usize,
    size: *mut usize,
    has_packet: *mut i32,
) -> i32 {
    ffi_status!({
        let reader = unsafe { as_mut(reader)? };
        let size = unsafe { as_mut(size)? };
        let has_packet = unsafe { as_mut(has_packet)? };
        *size = 0;
        *has_packet = 0;

        let mut buffer = Vec::new();
        let got = reader.read_packet(&mut buffer)?;
        if !got {
            return Ok(());
        }
        *has_packet = 1;
        *size = buffer.len();
        if capacity < buffer.len() {
            return Err(output_too_small(capacity, buffer.len()));
        }
        if !buffer.is_empty() {
            if packet.is_null() {
                return Err(FfiError::invalid("null packet buffer"));
            }
            unsafe {
                ptr::copy_nonoverlapping(buffer.as_ptr(), packet, buffer.len());
            }
        }
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_reader_read_packet_alloc(
    reader: *mut TwinVqReader,
    out: *mut TwinVqBuffer,
    has_packet: *mut i32,
) -> i32 {
    ffi_status!({
        if out.is_null() {
            return Err(FfiError::invalid("null output buffer"));
        }
        clear_buffer_out(out);
        let reader = unsafe { as_mut(reader)? };
        let has_packet = unsafe { as_mut(has_packet)? };
        *has_packet = 0;

        let mut buffer = Vec::new();
        let got = reader.read_packet(&mut buffer)?;
        if !got {
            return Ok(());
        }
        *has_packet = 1;
        set_buffer_out(out, buffer)?;
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_reader_decode_frames(
    reader: *mut TwinVqReader,
    frame_callback: TwinVqFrameCallback,
    progress_callback: TwinVqDecodeProgressCallback,
    user: *mut c_void,
) -> i32 {
    ffi_status!({
        let reader = unsafe { as_mut(reader)? };
        reader.decode_frames(frame_callback, progress_callback, user)?;
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_reader_decode_all(
    reader: *mut TwinVqReader,
    progress_callback: TwinVqDecodeProgressCallback,
    user: *mut c_void,
    out: *mut *mut TwinVqAudio,
) -> i32 {
    ffi_status!({
        let out = unsafe { as_mut(out)? };
        *out = ptr::null_mut();
        let reader = unsafe { as_mut(reader)? };
        let audio = reader.decode_all(progress_callback, user)?;
        *out = Box::into_raw(Box::new(audio));
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_decode_file(
    path: *const c_char,
    progress_callback: TwinVqDecodeProgressCallback,
    user: *mut c_void,
    out: *mut *mut TwinVqAudio,
) -> i32 {
    ffi_status!({
        let out = unsafe { as_mut(out)? };
        *out = ptr::null_mut();
        let path = unsafe { cstr_to_str(path)? };
        let mut file = File::open(path)?;
        let file_len = file.metadata()?.len();
        let mut fixed = [0u8; 16];
        let header_ok = file.read_exact(&mut fixed).is_ok();
        file.seek(SeekFrom::Start(0))?;
        let bytes_total = if header_ok {
            compute_data_bytes(file_len, &fixed)
        } else {
            0
        };
        let mut reader = VqfReader::new(BufReader::new(file))?;
        let mut stats = DecodeStats::default();
        let audio = decode_all_impl(
            &mut reader,
            bytes_total,
            &mut stats,
            progress_callback,
            user,
        )?;
        *out = Box::into_raw(Box::new(audio));
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn twinvq_decode_memory(
    data: *const u8,
    size: usize,
    progress_callback: TwinVqDecodeProgressCallback,
    user: *mut c_void,
    out: *mut *mut TwinVqAudio,
) -> i32 {
    ffi_status!({
        let out = unsafe { as_mut(out)? };
        *out = ptr::null_mut();
        let data = unsafe { slice_from_ptr(data, size)? };
        let mut fixed = [0u8; 16];
        let header_ok = data.len() >= 16;
        if header_ok {
            fixed.copy_from_slice(&data[..16]);
        }
        let bytes_total = if header_ok {
            compute_data_bytes(size as u64, &fixed)
        } else {
            0
        };
        let mut reader = VqfReader::new(Cursor::new(data))?;
        let mut stats = DecodeStats::default();
        let audio = decode_all_impl(
            &mut reader,
            bytes_total,
            &mut stats,
            progress_callback,
            user,
        )?;
        *out = Box::into_raw(Box::new(audio));
        Ok(())
    })
}
