use std::{
    fs,
    io::{self, Cursor, ErrorKind, Read, Seek, SeekFrom},
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

use advhd_resource::{read_all_bounded, ResourceReader, ResourceSource};

use super::{LocalResourceId, LocalResourceSource};

struct MemoryReader(Cursor<Vec<u8>>);

impl ResourceReader for MemoryReader {
    fn length(&self) -> io::Result<u64> {
        Ok(self.0.get_ref().len() as u64)
    }

    fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.seek(SeekFrom::Start(offset))?;
        self.0.read(buffer)
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "advhd-host-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn local_source_enumerates_sorted_files_and_reads_same_bytes_at_offsets() {
    let scratch = Scratch::new();
    let memory_bytes = b"memory and filesystem bytes";
    fs::write(scratch.0.join("b.arc"), memory_bytes).unwrap();
    fs::write(scratch.0.join("a.pna"), b"other").unwrap();
    fs::write(scratch.0.join("ignore.txt"), b"ignored").unwrap();
    fs::create_dir(scratch.0.join("nested.ws2")).unwrap();

    let source = LocalResourceSource {
        selection: LocalResourceId(scratch.0.clone()),
    };
    let entries = source.enumerate(4).unwrap();
    assert_eq!(entries.len(), 2);
    assert!(entries[0].0.ends_with("a.pna"));
    assert!(entries[1].0.ends_with("b.arc"));

    let mut reader = source.open(&entries[1]).unwrap();
    assert_eq!(reader.length().unwrap(), 27);
    let mut slice = [0; 10];
    assert_eq!(reader.read_at(11, &mut slice).unwrap(), 10);
    assert_eq!(&slice, b"filesystem");
    let file_bytes = read_all_bounded(&mut reader, 64).unwrap();
    let mut memory_reader = MemoryReader(Cursor::new(memory_bytes.to_vec()));
    assert_eq!(
        read_all_bounded(&mut memory_reader, 64).unwrap(),
        file_bytes
    );
}

#[test]
fn local_source_propagates_io_errors_and_enforces_entry_limit() {
    let scratch = Scratch::new();
    fs::write(scratch.0.join("a.arc"), b"one").unwrap();
    fs::write(scratch.0.join("b.arc"), b"two").unwrap();

    let source = LocalResourceSource {
        selection: LocalResourceId(scratch.0.clone()),
    };
    let error = source.enumerate(1).err().unwrap();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert!(error
        .to_string()
        .contains("directory exceeds 1 immediate entries"));

    let missing = LocalResourceId(scratch.0.join("missing.arc"));
    let error = source.open(&missing).err().unwrap();
    assert_eq!(error.kind(), ErrorKind::NotFound);

    let directory = LocalResourceId(scratch.0.clone());
    let error = source.open(&directory).err().unwrap();
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
}

#[test]
fn local_source_reports_scan_errors() {
    let scratch = Scratch::new();
    let source = LocalResourceSource {
        selection: LocalResourceId(scratch.0.join("missing")),
    };
    let error = source.enumerate(10).err().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
}
