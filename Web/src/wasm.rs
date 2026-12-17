//! The worker owns input files and temporary blobs. Reads and writes cross the
//! Wasm boundary in chunks, and dropping a handle releases its temporary data.

use super::batch::{Batch, Notice};
use super::Scratch;
use std::io::{self, Read, Seek, SeekFrom, Write};

#[link(wasm_import_module = "browser")]
extern "C" {
    fn input_name(index: u32, ptr: *mut u8, len: usize) -> usize;
    fn input_size(index: u32) -> u64;
    fn start_input(index: u32);
    fn blob_read(id: u32, offset: u64, ptr: *mut u8, len: usize) -> i32;
    fn blob_create() -> u32;
    fn blob_write(id: u32, ptr: *const u8, len: usize) -> i32;
    fn blob_seal(id: u32) -> i64;
    fn blob_drop(id: u32);
    fn report(kind: u32, path: *const u8, path_len: usize, reason: *const u8, reason_len: usize);
}

fn storage_error() -> io::Error {
    io::Error::other("The browser could not read or store recovery data")
}

struct BlobReader {
    id: u32,
    size: u64,
    position: u64,
}

impl Read for BlobReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = self
            .size
            .saturating_sub(self.position)
            .min(buf.len() as u64) as usize;
        if len == 0 {
            return Ok(0);
        }
        let n = unsafe { blob_read(self.id, self.position, buf.as_mut_ptr(), len) };
        if n <= 0 || n as usize > len {
            return Err(storage_error());
        }
        self.position += n as u64;
        Ok(n as usize)
    }
}

impl Seek for BlobReader {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.position = match position {
            SeekFrom::Start(offset) => Some(offset),
            SeekFrom::End(offset) => self.size.checked_add_signed(offset),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}

impl Drop for BlobReader {
    fn drop(&mut self) {
        unsafe { blob_drop(self.id) };
    }
}

struct BlobWriter(u32);

impl Drop for BlobWriter {
    fn drop(&mut self) {
        unsafe { blob_drop(self.0) };
    }
}

impl Write for BlobWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = unsafe { blob_write(self.0, buf.as_ptr(), buf.len()) };
        if n < 0 || n as usize > buf.len() {
            return Err(storage_error());
        }
        Ok(n as usize)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Scratch for BlobReader {
    type Writer = BlobWriter;

    fn create() -> io::Result<Self::Writer> {
        let id = unsafe { blob_create() };
        if id == 0 {
            return Err(storage_error());
        }
        Ok(BlobWriter(id))
    }

    fn seal(writer: Self::Writer) -> io::Result<Self> {
        let size = unsafe { blob_seal(writer.0) };
        if size < 0 {
            return Err(storage_error());
        }
        let id = writer.0;
        std::mem::forget(writer);
        Ok(Self {
            id,
            size: size as u64,
            position: 0,
        })
    }
}

fn message(kind: u32, path: &str, reason: &str) {
    unsafe {
        report(
            kind,
            path.as_ptr(),
            path.len(),
            reason.as_ptr(),
            reason.len(),
        )
    };
}

fn run(count: u32, stamp: u32) -> Result<u32, String> {
    let mut batch = Batch::<BlobReader>::new(stamp)?;
    for index in 0..count {
        unsafe { start_input(index) };
        let len = unsafe { input_name(index, std::ptr::null_mut(), 0) };
        let mut path = vec![0; len];
        unsafe { input_name(index, path.as_mut_ptr(), path.len()) };
        let name = String::from_utf8_lossy(&path);
        let reader = BlobReader {
            id: index + 1,
            size: unsafe { input_size(index) },
            position: 0,
        };
        batch.add(&name, reader, |notice| match notice {
            Notice::Recovered => message(0, "", ""),
            Notice::Failed { path, reason } => message(1, path, reason),
        })?;
    }
    let Some((name, output)) = batch.finish()? else {
        return Ok(0);
    };
    message(2, &name, "");
    let id = output.id;
    std::mem::forget(output);
    Ok(id)
}

#[no_mangle]
pub extern "C" fn hfr_run(count: u32, stamp: u32) -> u32 {
    match run(count, stamp) {
        Ok(id) => id,
        Err(err) => {
            message(3, "", &err);
            0
        }
    }
}
