use std::cell::{Cell, RefCell};
use std::ffi::{c_char, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};

use twinvq_core::Error as CoreError;

use crate::types::{
    TWINVQ_ERR_INTERNAL, TWINVQ_ERR_INVALID_ARGUMENT, TWINVQ_ERR_INVALID_DATA, TWINVQ_ERR_IO,
    TWINVQ_ERR_OUTPUT_TOO_SMALL, TWINVQ_ERR_PACKET_TOO_SMALL, TWINVQ_ERR_PANIC,
    TWINVQ_ERR_TRUNCATED, TWINVQ_ERR_UNSUPPORTED_MODE, TWINVQ_OK,
};

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::new(CString::new("").expect("empty CString"));
    #[allow(clippy::missing_const_for_thread_local)]
    static LAST_ERROR_CODE: Cell<i32> = Cell::new(TWINVQ_OK);
}

/// Error type used inside the FFI layer.
#[derive(Debug)]
pub struct FfiError {
    pub code: i32,
    pub message: String,
}

impl FfiError {
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(TWINVQ_ERR_INVALID_ARGUMENT, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(TWINVQ_ERR_INTERNAL, message)
    }
}

impl From<CoreError> for FfiError {
    fn from(value: CoreError) -> Self {
        match value {
            CoreError::Io(error) => Self::new(TWINVQ_ERR_IO, format!("I/O error: {error}")),
            CoreError::InvalidData(message) => Self::new(TWINVQ_ERR_INVALID_DATA, message),
            CoreError::UnsupportedMode(message) => Self::new(TWINVQ_ERR_UNSUPPORTED_MODE, message),
            CoreError::PacketTooSmall { size, expected } => Self::new(
                TWINVQ_ERR_PACKET_TOO_SMALL,
                format!("packet is too small ({size} bytes, expected at least {expected})"),
            ),
            CoreError::OutputBufferTooSmall { size, expected } => Self::new(
                TWINVQ_ERR_OUTPUT_TOO_SMALL,
                format!("output buffer is too small ({size} samples, expected {expected})"),
            ),
            CoreError::Truncated => Self::new(TWINVQ_ERR_TRUNCATED, "unexpected end of VQF stream"),
        }
    }
}

impl From<std::io::Error> for FfiError {
    fn from(value: std::io::Error) -> Self {
        Self::new(TWINVQ_ERR_IO, format!("I/O error: {value}"))
    }
}

impl From<std::str::Utf8Error> for FfiError {
    fn from(value: std::str::Utf8Error) -> Self {
        Self::invalid(format!("string is not valid UTF-8: {value}"))
    }
}

impl From<std::ffi::NulError> for FfiError {
    fn from(value: std::ffi::NulError) -> Self {
        Self::invalid(format!("string contains a NUL byte: {value}"))
    }
}

impl From<std::num::TryFromIntError> for FfiError {
    fn from(value: std::num::TryFromIntError) -> Self {
        Self::internal(format!("integer conversion failed: {value}"))
    }
}

pub fn clear_last_error() {
    LAST_ERROR_CODE.with(|code| code.set(TWINVQ_OK));
    LAST_ERROR.with(|message| {
        *message.borrow_mut() = CString::new("").expect("empty CString");
    });
}

fn set_last_error(code: i32, message: &str) {
    LAST_ERROR_CODE.with(|value| value.set(code));
    let sanitized = message.replace('\0', " ");
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = CString::new(sanitized)
            .unwrap_or_else(|_| CString::new("twinvq error").expect("static CString"));
    });
}

/// Runs an FFI body, clears the previous error, and prevents panics from
/// unwinding through the C ABI.
pub fn catch_ffi<T>(body: impl FnOnce() -> Result<T, FfiError>) -> Result<T, i32> {
    clear_last_error();
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => {
            set_last_error(error.code, &error.message);
            Err(error.code)
        }
        Err(_) => {
            set_last_error(TWINVQ_ERR_PANIC, "panic caught at the twinvq FFI boundary");
            Err(TWINVQ_ERR_PANIC)
        }
    }
}

pub fn last_error_code() -> i32 {
    LAST_ERROR_CODE.with(|value| value.get())
}

pub fn last_error_message() -> *const c_char {
    LAST_ERROR.with(|slot| slot.borrow().as_ptr())
}
