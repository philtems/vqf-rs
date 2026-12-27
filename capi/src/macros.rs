macro_rules! ffi_status {
    ($body:block) => {
        match crate::error::catch_ffi(|| $body) {
            Ok(()) => crate::types::TWINVQ_OK,
            Err(code) => code,
        }
    };
}

macro_rules! ffi_ptr {
    ($body:block) => {
        match crate::error::catch_ffi(|| $body) {
            Ok(value) => value,
            Err(_) => std::ptr::null_mut(),
        }
    };
}

macro_rules! ffi_value {
    ($body:block, $default:expr) => {
        match crate::error::catch_ffi(|| $body) {
            Ok(value) => value,
            Err(_) => $default,
        }
    };
}
