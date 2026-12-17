//! The raw interface the page calls. All `unsafe` of the crate is in this file.
//! Nothing is ever freed: the page makes a fresh instance for every file, so the
//! whole memory goes away with the instance.

/// A buffer of `len` bytes for the page to fill.
#[no_mangle]
pub extern "C" fn hfr_alloc(len: usize) -> *mut u8 {
    vec![0u8; len].leak().as_mut_ptr()
}

/// Returns a record of five u32: `[ok, name_ptr, name_len, body_ptr, body_len]`.
/// ok = 1: name is the output file name, body the zip. ok = 0: name is 0,0 and
/// body is the error message. Text is UTF-8.
///
/// # Safety
/// Both pointers must come from `hfr_alloc` with the same lengths, fully written.
#[no_mangle]
pub unsafe extern "C" fn hfr_recover(
    name_ptr: *const u8,
    name_len: usize,
    data_ptr: *const u8,
    data_len: usize,
    dos_datetime: u32,
) -> *const u32 {
    let name = String::from_utf8_lossy(std::slice::from_raw_parts(name_ptr, name_len));
    let data = std::slice::from_raw_parts(data_ptr, data_len);
    let record = match crate::recover(&name, data, dos_datetime) {
        Ok(recovered) => {
            let (name, zip) = (
                recovered.file_name.into_bytes().leak(),
                recovered.zip.leak(),
            );
            [
                1,
                name.as_ptr() as u32,
                name.len() as u32,
                zip.as_ptr() as u32,
                zip.len() as u32,
            ]
        }
        Err(message) => {
            let message = message.into_bytes().leak();
            [0, 0, 0, message.as_ptr() as u32, message.len() as u32]
        }
    };
    Box::leak(Box::new(record)).as_ptr()
}
