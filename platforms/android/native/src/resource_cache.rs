//! Reuse a content fingerprint while the resource file identities are unchanged.
//! This detects ordinary file edits/replacement, not hostile metadata forgery.
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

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
    Hit,
    Miss {
        read_error: Option<io::Error>,
        write_error: Option<io::Error>,
    },
}

pub(crate) fn load_or_compute(
    root: &Path,
    compute: impl FnOnce() -> io::Result<String>,
) -> io::Result<(String, CacheStatus)> {
    let before = manifest(root)?;
    let cache = root.join(".advhd-resource-fingerprint-v1");
    let read_error = match fs::read_to_string(&cache) {
        Ok(record) => {
            if let Some((key, digest)) = record.split_once('\n') {
                if key == before
                    && digest.len() == 64
                    && digest.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return Ok((digest.to_owned(), CacheStatus::Hit));
                }
            }
            None
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => Some(error),
    };
    let digest = compute()?;
    if manifest(root)? != before {
        return Err(io::Error::other(
            "game resources changed during fingerprinting",
        ));
    }
    // A truncated write is a cache miss next time; the journal still uses the
    // original full-content hash, never the metadata key.
    let write_error = fs::write(cache, format!("{before}\n{digest}")).err();
    Ok((
        digest,
        CacheStatus::Miss {
            read_error,
            write_error,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache_hit(root: &Path, compute: impl FnOnce() -> io::Result<String>) -> bool {
        match load_or_compute(root, compute).unwrap().1 {
            CacheStatus::Hit => true,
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
        fs::write(root.join(".advhd-resource-fingerprint-v1"), "partial").unwrap();
        assert!(!cache_hit(&root, compute));
        assert!(cache_hit(&root, || panic!("cache hit")));
        fs::remove_file(root.join(".advhd-resource-fingerprint-v1")).unwrap();
        assert!(load_or_compute(&root, || {
            fs::write(&arc, b"concurrent change")?;
            compute()
        })
        .is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unavailable_cache_does_not_mask_the_content_result() {
        let root = std::env::temp_dir().join(format!(
            "advhd-fingerprint-unavailable-{}",
            std::process::id()
        ));
        let cache = root.join(".advhd-resource-fingerprint-v1");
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
