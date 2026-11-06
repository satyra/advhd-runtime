//! Read-only discovery of potential resource files in a local game directory.

use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

pub const MAX_DIRECTORY_ENTRIES: usize = 10_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CandidateKind {
    Arc,
    Pna,
    Ws2,
}

#[derive(Debug)]
pub struct ResourceCandidate {
    pub path: PathBuf,
    pub kind: CandidateKind,
}

/// Lists immediate regular files with ARC, PNA, or WS2 extensions.
///
/// The extensions are discovery hints. No file contents are read, and the
/// resulting list does not establish the engine, version, or compatibility.
pub fn scan_game_directory(directory: &Path) -> io::Result<Vec<ResourceCandidate>> {
    let mut candidates = Vec::new();
    for (index, entry) in fs::read_dir(directory)?.enumerate() {
        if index == MAX_DIRECTORY_ENTRIES {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                format!("directory exceeds {MAX_DIRECTORY_ENTRIES} immediate entries"),
            ));
        }

        let entry = entry?;
        let path = entry.path();
        let Some(extension) = path.extension().and_then(|extension| extension.to_str()) else {
            continue;
        };
        let kind = if extension.eq_ignore_ascii_case("arc") {
            CandidateKind::Arc
        } else if extension.eq_ignore_ascii_case("pna") {
            CandidateKind::Pna
        } else if extension.eq_ignore_ascii_case("ws2") {
            CandidateKind::Ws2
        } else {
            continue;
        };
        if entry.file_type()?.is_file() {
            candidates.push(ResourceCandidate { path, kind });
        }
    }

    candidates.sort_unstable_by(|left, right| left.path.cmp(&right.path));
    Ok(candidates)
}
