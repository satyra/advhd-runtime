use std::io::{self, ErrorKind};

use advhd_resource::{read_all_bounded, ResourceReader, ResourceSource};

struct MemoryReader {
    bytes: Vec<u8>,
    reported_len: u64,
    max_read: usize,
    read_count: usize,
    interrupt_once: bool,
    read_error: Option<(ErrorKind, &'static str)>,
    length_error: Option<(ErrorKind, &'static str)>,
}

struct MemorySource(Vec<Vec<u8>>);

impl ResourceSource for MemorySource {
    type Id = usize;
    type Reader = MemoryReader;

    fn enumerate(&self, max_entries: usize) -> io::Result<Vec<Self::Id>> {
        if self.0.len() > max_entries {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "entry limit exceeded",
            ));
        }
        Ok((0..self.0.len()).collect())
    }

    fn open(&self, id: &Self::Id) -> io::Result<Self::Reader> {
        Ok(MemoryReader::new(&self.0[*id]))
    }
}

impl MemoryReader {
    fn new(bytes: &[u8]) -> Self {
        Self {
            bytes: bytes.to_vec(),
            reported_len: bytes.len() as u64,
            max_read: usize::MAX,
            read_count: 0,
            interrupt_once: false,
            read_error: None,
            length_error: None,
        }
    }
}

impl ResourceReader for MemoryReader {
    fn length(&self) -> io::Result<u64> {
        if let Some((kind, message)) = self.length_error {
            return Err(io::Error::new(kind, message));
        }
        Ok(self.reported_len)
    }

    fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> io::Result<usize> {
        self.read_count += 1;
        if self.interrupt_once {
            self.interrupt_once = false;
            return Err(io::Error::new(ErrorKind::Interrupted, "try again"));
        }
        if let Some((kind, message)) = self.read_error {
            return Err(io::Error::new(kind, message));
        }
        let start = usize::try_from(offset).unwrap();
        if start >= self.bytes.len() || buffer.is_empty() {
            return Ok(0);
        }
        let count = buffer
            .len()
            .min(self.max_read)
            .min(self.bytes.len() - start);
        buffer[..count].copy_from_slice(&self.bytes[start..start + count]);
        Ok(count)
    }
}

#[test]
fn memory_reader_reports_length_and_reads_ranges_at_nonzero_offsets() {
    let source = MemorySource(vec![b"abcdefgh".to_vec()]);
    let id = source.enumerate(1).unwrap()[0];
    let mut reader = source.open(&id).unwrap();
    assert_eq!(reader.length().unwrap(), 8);

    let mut buffer = [0; 4];
    assert_eq!(reader.read_at(2, &mut buffer).unwrap(), 4);
    assert_eq!(&buffer, b"cdef");
    assert_eq!(reader.read_at(6, &mut buffer).unwrap(), 2);
    assert_eq!(&buffer[..2], b"gh");
    assert_eq!(reader.read_at(8, &mut buffer).unwrap(), 0);
    assert_eq!(reader.read_at(80, &mut buffer).unwrap(), 0);
    assert_eq!(reader.read_at(0, &mut []).unwrap(), 0);
}

#[test]
fn bounded_read_stitches_short_reads_into_expected_bytes() {
    let mut reader = MemoryReader::new(b"short reads must join");
    reader.max_read = 3;
    reader.interrupt_once = true;
    assert_eq!(
        read_all_bounded(&mut reader, 64).unwrap(),
        b"short reads must join"
    );
}

#[test]
fn bounded_read_preserves_length_and_read_errors() {
    let mut length_reader = MemoryReader::new(b"data");
    length_reader.length_error = Some((ErrorKind::PermissionDenied, "length denied"));
    let error = read_all_bounded(&mut length_reader, 8).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::PermissionDenied);
    assert_eq!(error.to_string(), "length denied");

    let mut read_reader = MemoryReader::new(b"data");
    read_reader.read_error = Some((ErrorKind::NotFound, "read disappeared"));
    let error = read_all_bounded(&mut read_reader, 8).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert_eq!(error.to_string(), "read disappeared");
}

#[test]
fn bounded_read_rejects_growth_past_budget_after_length_underreports() {
    let mut reader = MemoryReader::new(b"four");
    reader.reported_len = 1;
    let error = read_all_bounded(&mut reader, 3).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert!(error.to_string().contains("input exceeds 3 bytes"));
}

#[test]
fn bounded_read_rejects_reported_oversize_without_reading() {
    let mut reader = MemoryReader::new(b"oversize");
    let error = read_all_bounded(&mut reader, 3).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert!(error.to_string().contains("input exceeds 3 bytes"));
    assert_eq!(reader.read_count, 0);
}

#[test]
fn bounded_read_accepts_exact_budget_and_handles_zero_budget() {
    let mut exact = MemoryReader::new(b"1234");
    assert_eq!(read_all_bounded(&mut exact, 4).unwrap(), b"1234");

    let mut empty = MemoryReader::new(b"");
    assert_eq!(read_all_bounded(&mut empty, 0).unwrap(), b"");

    let mut nonempty = MemoryReader::new(b"x");
    let error = read_all_bounded(&mut nonempty, 0).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert!(error.to_string().contains("input exceeds 0 bytes"));
}
