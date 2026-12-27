use crate::types::TwinVqBuffer;

#[no_mangle]
pub extern "C" fn twinvq_buffer_free(buffer: *mut TwinVqBuffer) {
    let _ = crate::error::catch_ffi(|| unsafe { crate::util::free_buffer(buffer) });
}
