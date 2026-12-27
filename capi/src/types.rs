use std::ffi::c_void;

/// Status code returned by every fallible C entry point.
pub type TwinVqStatus = i32;

pub const TWINVQ_OK: TwinVqStatus = 0;
pub const TWINVQ_ERR_INVALID_ARGUMENT: TwinVqStatus = 1;
pub const TWINVQ_ERR_INVALID_DATA: TwinVqStatus = 2;
pub const TWINVQ_ERR_UNSUPPORTED_MODE: TwinVqStatus = 3;
pub const TWINVQ_ERR_IO: TwinVqStatus = 4;
pub const TWINVQ_ERR_PACKET_TOO_SMALL: TwinVqStatus = 5;
pub const TWINVQ_ERR_OUTPUT_TOO_SMALL: TwinVqStatus = 6;
pub const TWINVQ_ERR_TRUNCATED: TwinVqStatus = 7;
pub const TWINVQ_ERR_PANIC: TwinVqStatus = 8;
pub const TWINVQ_ERR_INTERNAL: TwinVqStatus = 9;

/// Information parsed from a VQF header.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TwinVqInfo {
    pub channels: u8,
    pub sample_rate: u32,
    pub bit_rate: u32,
    pub bit_rate_per_channel: u32,
    pub rate_flag: u32,
    pub frame_bits: u64,
    pub frame_size: usize,
    pub extradata: [u8; 12],
}

/// Encoder configuration.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TwinVqEncoderConfig {
    pub sample_rate: u32,
    pub channels: u8,
    pub bit_rate_per_channel: u32,
}

/// Progress snapshot produced while encoding.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TwinVqEncodeProgress {
    /// 0 = preparing, 1 = encoding, 2 = finalizing.
    pub phase: i32,
    pub frames_done: usize,
    pub frames_total: usize,
    pub audio_frames_done: usize,
    pub audio_frames_total: usize,
    pub frame_size: usize,
    pub input_samples: u64,
    pub fraction: f64,
    pub audio_fraction: f64,
    pub samples_done: u64,
}

/// Progress snapshot produced while decoding.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TwinVqDecodeProgress {
    pub bytes_done: u64,
    /// Compressed audio bytes, or 0 when the stream size is unknown.
    pub bytes_total: u64,
    pub packets_done: u64,
    /// Estimated packet count, or 0 when it cannot be derived.
    pub packets_total: u64,
    /// Audible samples per channel decoded so far.
    pub samples_done: u64,
    /// Overall byte progress in [0, 1], or -1.0 when unknown.
    pub fraction: f64,
}

/// Byte buffer owned by the DLL.
///
/// Pass a zero-initialized value to an output parameter and release it with
/// `twinvq_buffer_free`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TwinVqBuffer {
    pub data: *mut u8,
    pub size: usize,
}

pub type TwinVqEncodeProgressCallback =
    Option<extern "C" fn(user: *mut c_void, progress: *const TwinVqEncodeProgress)>;

pub type TwinVqDecodeProgressCallback =
    Option<extern "C" fn(user: *mut c_void, progress: *const TwinVqDecodeProgress)>;

pub type TwinVqFrameCallback = Option<
    extern "C" fn(
        user: *mut c_void,
        planes: *const *const f32,
        samples: usize,
        channels: usize,
        progress: *const TwinVqDecodeProgress,
    ),
>;
