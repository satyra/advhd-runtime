use std::{
    fs::{self, File},
    io::{self, ErrorKind, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use advhd_core::{classify_extension, CandidateKind};
use advhd_resource::{read_all_bounded, ResourceReader, ResourceSource};

pub(crate) const MAX_DIRECTORY_ENTRIES: usize = 10_000;
pub(crate) const MAX_INPUT_BYTES: u64 = 256 * 1024 * 1024;

pub(crate) struct ResourceCandidate {
    pub(crate) path: PathBuf,
    pub(crate) kind: CandidateKind,
}

/// Lists immediate regular files with ARC, PNA, or WS2 extensions.
pub(crate) fn scan_game_directory(
    directory: &Path,
    max_entries: usize,
) -> io::Result<Vec<ResourceCandidate>> {
    let mut candidates = Vec::new();
    for (index, entry) in fs::read_dir(directory)?.enumerate() {
        if index == max_entries {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                format!("directory exceeds {max_entries} immediate entries"),
            ));
        }

        let entry = entry?;
        let path = entry.path();
        let Some(kind) = path
            .extension()
            .and_then(|extension| extension.to_str())
            .and_then(classify_extension)
        else {
            continue;
        };
        if entry.file_type()?.is_file() {
            candidates.push(ResourceCandidate { path, kind });
        }
    }

    candidates.sort_unstable_by(|left, right| left.path.cmp(&right.path));
    Ok(candidates)
}

struct LocalResourceId(PathBuf);

// A directory selection supports candidate enumeration. A file selection
// provides its own ID for direct inspection.
struct LocalResourceSource {
    selection: LocalResourceId,
}

impl ResourceSource for LocalResourceSource {
    type Id = LocalResourceId;
    type Reader = FileReader;

    fn enumerate(&self, max_entries: usize) -> io::Result<Vec<Self::Id>> {
        Ok(scan_game_directory(&self.selection.0, max_entries)?
            .into_iter()
            .map(|candidate| LocalResourceId(candidate.path))
            .collect())
    }

    fn open(&self, id: &Self::Id) -> io::Result<Self::Reader> {
        if !fs::metadata(&id.0)?.is_file() {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "expected a regular file",
            ));
        }
        Ok(FileReader(File::open(&id.0)?))
    }
}

struct FileReader(File);

impl ResourceReader for FileReader {
    fn length(&self) -> io::Result<u64> {
        Ok(self.0.metadata()?.len())
    }

    fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        self.0.seek(SeekFrom::Start(offset))?;
        self.0.read(buffer)
    }
}

pub(crate) fn read_input(path: &Path) -> io::Result<Vec<u8>> {
    let source = LocalResourceSource {
        selection: LocalResourceId(path.to_path_buf()),
    };
    let mut reader = source.open(&source.selection)?;
    read_all_bounded(&mut reader, MAX_INPUT_BYTES)
}

#[cfg(test)]
mod tests;
