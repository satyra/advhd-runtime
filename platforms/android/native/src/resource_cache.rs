//! Reuse a content fingerprint while the resource file identities are unchanged.
//! This detects ordinary file edits/replacement, not hostile metadata forgery.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

const CACHE_FILENAME: &str = ".advhd-resource-fingerprint-v1";
const RECORD_VERSION: &str = "2";
const SHA256_HEX_LEN: usize = 64;
const RECORD_LEN: usize = RECORD_VERSION.len() + 3 * (1 + SHA256_HEX_LEN);

fn cached_digest<'a>(record: &'a str, key: &str) -> Option<&'a str> {
    if record.len() != RECORD_LEN {
        return None;
    }
    let (body, checksum) = record.rsplit_once('\n')?;
    let (version, entry) = body.split_once('\n')?;
    let (cached_key, digest) = entry.split_once('\n')?;
    (version == RECORD_VERSION
        && cached_key == key
        && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
        && checksum == format!("{:x}", Sha256::digest(body)))
    .then_some(digest)
}

fn manifest(root: &Path) -> io::Result<String> {
    let mut files = fs::read_dir(root)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<Vec<_>>>()?;
    files.retain(|path| {
        path.extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("arc") || s.eq_ignore_ascii_case("cmv"))
    });
    files.sort();
    let mut hash = Sha256::new();
    hash.update(b"advhd-resource-cache-v1");
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy();
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        let meta = fs::metadata(&path)?;
        hash.update(meta.len().to_le_bytes());
        hash.update(format!("{:?}", meta.modified()?).as_bytes());
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            for value in [
                meta.dev(),
                meta.ino(),
                meta.ctime() as u64,
                meta.ctime_nsec() as u64,
            ] {
                hash.update(value.to_le_bytes());
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            hash.update(meta.creation_time().to_le_bytes());
        }
    }
    Ok(format!("{:x}", hash.finalize()))
}

#[derive(Debug)]
pub(crate) enum CacheStatus {
    Hit {
        write_error: Option<io::Error>,
    },
    Miss {
        read_error: Option<io::Error>,
        write_error: Option<io::Error>,
    },
}

#[cfg(test)]
pub(crate) fn load_or_compute(
    root: &Path,
    compute: impl FnOnce() -> io::Result<String>,
) -> io::Result<(String, CacheStatus)> {
    load_or_compute_paths(root, &root.join(CACHE_FILENAME), None, compute)
}

/// Store optimization data with the application, even for read-only game roots.
/// The original game-directory record remains a valid migration source.
pub(crate) fn load_or_compute_private(
    root: &Path,
    cache_directory: &Path,
    compute: impl FnOnce() -> io::Result<String>,
) -> io::Result<(String, CacheStatus)> {
    let root_key = format!("{:x}", Sha256::digest(root.as_os_str().as_encoded_bytes()));
    let cache = cache_directory.join(root_key);
    load_or_compute_paths(root, &cache, Some(&root.join(CACHE_FILENAME)), compute)
}

fn load_or_compute_paths(
    root: &Path,
    cache: &Path,
    legacy_cache: Option<&Path>,
    compute: impl FnOnce() -> io::Result<String>,
) -> io::Result<(String, CacheStatus)> {
    let before = manifest(root)?;
    let mut record = String::new();
    let read_result = fs::File::open(cache).and_then(|file| {
        file.take((RECORD_LEN + 1) as u64)
            .read_to_string(&mut record)
    });
    let read_error = match read_result {
        Ok(_) => {
            if let Some(digest) = cached_digest(&record, &before) {
                return Ok((digest.to_owned(), CacheStatus::Hit { write_error: None }));
            }
            None
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => Some(error),
    };
    if let Some(legacy) = legacy_cache {
        // Only a fully validated current-version record may avoid content I/O.
        let mut legacy_record = String::new();
        let legacy_read = fs::File::open(legacy).and_then(|file| {
            file.take((RECORD_LEN + 1) as u64)
                .read_to_string(&mut legacy_record)
        });
        if legacy_read.is_ok() {
            if let Some(digest) = cached_digest(&legacy_record, &before) {
                let digest = digest.to_owned();
                let write_error = write_record(cache, &legacy_record).err();
                return Ok((digest, CacheStatus::Hit { write_error }));
            }
        }
    }
    let digest = compute()?;
    if manifest(root)? != before {
        return Err(io::Error::other(
            "game resources changed during fingerprinting",
        ));
    }
    // Keep the checksum separate from the full-content hash used by the journal.
    let body = format!("{RECORD_VERSION}\n{before}\n{digest}");
    let checksum = Sha256::digest(&body);
    let write_error = write_record(cache, &format!("{body}\n{checksum:x}")).err();
    Ok((
        digest,
        CacheStatus::Miss {
            read_error,
            write_error,
        },
    ))
}

fn write_record(cache: &Path, record: &str) -> io::Result<()> {
    fs::create_dir_all(cache.parent().expect("cache file has a parent"))?;
    fs::write(cache, record)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache_hit(root: &Path, compute: impl FnOnce() -> io::Result<String>) -> bool {
        match load_or_compute(root, compute).unwrap().1 {
            CacheStatus::Hit { write_error: None } => true,
            CacheStatus::Miss {
                read_error: None,
                write_error: None,
            } => false,
            status => panic!("unexpected cache error: {status:?}"),
        }
    }

    #[test]
    fn persists_and_invalidates_on_resource_changes() {
        let root = std::env::temp_dir().join(format!("advhd-fingerprint-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let arc = root.join("script.arc");
        fs::write(&arc, b"original").unwrap();
        let compute = || Ok("a".repeat(64));
        assert!(!cache_hit(&root, compute));
        assert!(cache_hit(&root, || panic!("must not read contents")));
        fs::write(root.join("save.dat"), b"unrelated").unwrap();
        assert!(cache_hit(&root, || panic!("non-resource changed")));
        fs::write(&arc, b"changed length").unwrap();
        assert!(!cache_hit(&root, compute));
        fs::write(&arc, b"CHANGED LENGTH").unwrap();
        fs::File::options()
            .write(true)
            .open(&arc)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))
            .unwrap();
        assert!(!cache_hit(&root, compute));
        let renamed = root.join("renamed.arc");
        fs::rename(&arc, &renamed).unwrap();
        assert!(!cache_hit(&root, compute));
        fs::rename(&renamed, &arc).unwrap();
        assert!(!cache_hit(&root, compute));
        fs::write(root.join("movie.CMV"), b"movie").unwrap();
        assert!(!cache_hit(&root, compute));
        fs::remove_file(root.join("movie.CMV")).unwrap();
        assert!(!cache_hit(&root, compute));
        fs::write(root.join(CACHE_FILENAME), "partial").unwrap();
        assert!(!cache_hit(&root, compute));
        assert!(cache_hit(&root, || panic!("cache hit")));
        fs::remove_file(root.join(CACHE_FILENAME)).unwrap();
        assert!(load_or_compute(&root, || {
            fs::write(&arc, b"concurrent change")?;
            compute()
        })
        .is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rebuilds_corrupt_and_legacy_cache_records() {
        let root =
            std::env::temp_dir().join(format!("advhd-fingerprint-rebuild-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let cache = root.join(CACHE_FILENAME);
        let arc = root.join("script.arc");
        fs::write(&arc, b"original").unwrap();
        let compute = || Ok(format!("{:x}", Sha256::digest(fs::read(&arc)?)));
        let expected = compute().unwrap();
        assert!(!cache_hit(&root, compute));
        let record = fs::read_to_string(&cache).unwrap();
        let mut wrong_digest = expected.clone();
        let replacement = if expected.starts_with('0') { '1' } else { '0' };
        wrong_digest.replace_range(..1, &replacement.to_string());
        for (kind, invalid_record) in [
            (
                "hex substitution",
                record.replacen(&expected, &wrong_digest, 1),
            ),
            ("truncated", record[..record.len() - 1].to_owned()),
            (
                "legacy",
                format!("{}\n{expected}", manifest(&root).unwrap()),
            ),
            ("oversized", format!("{record}0")),
        ] {
            fs::write(&cache, invalid_record).unwrap();
            let (digest, status) = load_or_compute(&root, compute).unwrap();
            assert!(
                matches!(
                    status,
                    CacheStatus::Miss {
                        read_error: None,
                        write_error: None
                    }
                ),
                "{kind}: {status:?}"
            );
            assert_eq!(digest, expected, "{kind}");
            assert!(cache_hit(&root, || panic!("rebuilt cache must hit")));
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn private_cache_survives_unwritable_game_cache_and_migrates_valid_records() {
        let root =
            std::env::temp_dir().join(format!("advhd-private-fingerprint-{}", std::process::id()));
        let game = root.join("game");
        let private = root.join("private");
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("script.arc"), b"original").unwrap();
        // A directory at the old file path reliably reproduces an unwritable
        // game cache on Windows and Unix without permission/administrator rules.
        fs::create_dir(game.join(CACHE_FILENAME)).unwrap();
        let expected = format!("{:x}", Sha256::digest(b"original"));
        let (digest, status) =
            load_or_compute_private(&game, &private, || Ok(expected.clone())).unwrap();
        assert_eq!(digest, expected);
        assert!(matches!(
            status,
            CacheStatus::Miss {
                write_error: None,
                ..
            }
        ));
        let (_, status) =
            load_or_compute_private(&game, &private, || panic!("private hit must avoid rehash"))
                .unwrap();
        assert!(matches!(status, CacheStatus::Hit { write_error: None }));
        fs::remove_dir(game.join(CACHE_FILENAME)).unwrap();
        load_or_compute(&game, || Ok(expected.clone())).unwrap();
        let migrated = root.join("migrated");
        let (digest, status) = load_or_compute_private(&game, &migrated, || {
            panic!("valid legacy must migrate without rehash")
        })
        .unwrap();
        assert_eq!(digest, expected);
        assert!(matches!(status, CacheStatus::Hit { write_error: None }));
        fs::remove_file(game.join(CACHE_FILENAME)).unwrap();
        let (_, status) = load_or_compute_private(&game, &migrated, || {
            panic!("migration must persist privately")
        })
        .unwrap();
        assert!(matches!(status, CacheStatus::Hit { write_error: None }));
        fs::write(game.join("script.arc"), b"changed content").unwrap();
        let (_, status) = load_or_compute_private(&game, &migrated, || Ok("f".repeat(64))).unwrap();
        assert!(matches!(status, CacheStatus::Miss { .. }));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unavailable_cache_does_not_mask_the_content_result() {
        let root = std::env::temp_dir().join(format!(
            "advhd-fingerprint-unavailable-{}",
            std::process::id()
        ));
        let cache = root.join(CACHE_FILENAME);
        fs::create_dir_all(&cache).unwrap();
        let arc = root.join("script.arc");
        fs::write(&arc, b"original").unwrap();
        let expected = format!("{:x}", Sha256::digest(b"original"));
        let (digest, status) = load_or_compute(&root, || {
            Ok(format!("{:x}", Sha256::digest(fs::read(&arc)?)))
        })
        .unwrap();
        assert_eq!(digest, expected);
        assert!(matches!(
            status,
            CacheStatus::Miss {
                read_error: Some(_),
                write_error: Some(_),
            }
        ));
        assert_eq!(
            load_or_compute(&root, || {
                Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "resource read failed",
                ))
            })
            .unwrap_err()
            .kind(),
            io::ErrorKind::UnexpectedEof,
        );
        fs::remove_dir_all(root).unwrap();
    }
}
