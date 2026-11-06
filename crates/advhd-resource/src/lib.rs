//! Read-only resource access independent of host paths and storage APIs.

use std::io::{self, ErrorKind};

pub trait ResourceSource {
    /// A source-specific identifier whose representation consumers need not interpret.
    type Id;
    type Reader: ResourceReader;

    /// Lists resources within the source's scope, with a limit on entries examined.
    /// Returns an error if completing the enumeration would exceed `max_entries`.
    fn enumerate(&self, max_entries: usize) -> io::Result<Vec<Self::Id>>;

    fn open(&self, id: &Self::Id) -> io::Result<Self::Reader>;
}

pub trait ResourceReader {
    /// Returns the current length in bytes. The resource may change between calls.
    fn length(&self) -> io::Result<u64>;

    /// Reads up to `buffer.len()` bytes from `offset` without requiring full reads.
    /// Returns zero for an empty buffer or when a supported offset is at or
    /// beyond EOF. Unsupported offsets, unsupported random access and other I/O
    /// failures are reported as errors.
    fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> io::Result<usize>;
}

/// Reads to EOF while enforcing `max_bytes`, even if the resource grows.
/// The limit is inclusive. At most one byte is read beyond it to detect overflow.
pub fn read_all_bounded(
    reader: &mut (impl ResourceReader + ?Sized),
    max_bytes: u64,
) -> io::Result<Vec<u8>> {
    if reader.length()? > max_bytes {
        return Err(input_too_large(max_bytes));
    }

    let mut bytes = Vec::new();
    let mut chunk = [0; 16 * 1024];
    let mut offset = 0;
    loop {
        let remaining = max_bytes - offset;
        // At the limit, ask for one more byte to distinguish overflow from EOF.
        let read_len = remaining.min(chunk.len() as u64).max(1) as usize;
        match reader.read_at(offset, &mut chunk[..read_len]) {
            Ok(0) => return Ok(bytes),
            Ok(count) if count as u64 > remaining => return Err(input_too_large(max_bytes)),
            Ok(count) => {
                bytes.extend_from_slice(&chunk[..count]);
                offset += count as u64;
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

fn input_too_large(max_bytes: u64) -> io::Error {
    io::Error::new(
        ErrorKind::InvalidData,
        format!("input exceeds {max_bytes} bytes"),
    )
}
