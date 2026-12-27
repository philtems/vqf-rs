//! C ABI for the `twinvq` VQF encoder/decoder.
//!
//! This crate is intentionally separate from the core `twinvq` crate so the
//! codec itself can keep `#![forbid(unsafe_code)]`.  Build it with:
//!
//! ```console
//! cargo build -p twinvq-capi --release --target x86_64-pc-windows-gnu
//! ```

#![deny(unsafe_op_in_unsafe_fn)]

#[macro_use]
mod macros;

mod audio;
mod buffer;
mod decoder;
mod encoder;
mod error;
mod reader;
mod types;
mod util;

#[cfg(test)]
mod tests;

use std::ffi::c_char;

#[no_mangle]
pub extern "C" fn twinvq_api_version() -> u32 {
    1
}

#[no_mangle]
pub extern "C" fn twinvq_version_string() -> *const c_char {
    static VERSION: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();
    VERSION.as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn twinvq_last_error_code() -> i32 {
    error::last_error_code()
}

#[no_mangle]
pub extern "C" fn twinvq_last_error_message() -> *const c_char {
    error::last_error_message()
}
