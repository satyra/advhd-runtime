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

pub(crate) fn load_or_compute(
    root: &Path,
    compute: impl FnOnce() -> io::Result<String>,
) -> io::Result<(String, bool)> {
    let before = manifest(root)?;
    let cache = root.join(".advhd-resource-fingerprint-v1");
    match fs::read_to_string(&cache) {
        Ok(record) => {
            if let Some((key, digest)) = record.split_once('\n') {
                if key == before
                    && digest.len() == 64
                    && digest.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return Ok((digest.to_owned(), true));
                }
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let digest = compute()?;
    if manifest(root)? != before {
        return Err(io::Error::other(
            "game resources changed during fingerprinting",
        ));
    }
    // A truncated write is a cache miss next time; the journal still uses the
    // original full-content hash, never the metadata key.
    fs::write(cache, format!("{before}\n{digest}"))?;
    Ok((digest, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persists_and_invalidates_on_resource_changes() {
        let root = std::env::temp_dir().join(format!("advhd-fingerprint-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let arc = root.join("script.arc");
        fs::write(&arc, b"original").unwrap();
        let compute = || Ok("a".repeat(64));
        assert!(!load_or_compute(&root, compute).unwrap().1);
        assert!(
            load_or_compute(&root, || panic!("must not read contents"))
                .unwrap()
                .1
        );
        fs::write(root.join("save.dat"), b"unrelated").unwrap();
        assert!(
            load_or_compute(&root, || panic!("non-resource changed"))
                .unwrap()
                .1
        );
        fs::write(&arc, b"changed length").unwrap();
        assert!(!load_or_compute(&root, compute).unwrap().1);
        fs::write(&arc, b"CHANGED LENGTH").unwrap();
        fs::File::options()
            .write(true)
            .open(&arc)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))
            .unwrap();
        assert!(!load_or_compute(&root, compute).unwrap().1);
        let renamed = root.join("renamed.arc");
        fs::rename(&arc, &renamed).unwrap();
        assert!(!load_or_compute(&root, compute).unwrap().1);
        fs::rename(&renamed, &arc).unwrap();
        assert!(!load_or_compute(&root, compute).unwrap().1);
        fs::write(root.join("movie.CMV"), b"movie").unwrap();
        assert!(!load_or_compute(&root, compute).unwrap().1);
        fs::remove_file(root.join("movie.CMV")).unwrap();
        assert!(!load_or_compute(&root, compute).unwrap().1);
        fs::write(root.join(".advhd-resource-fingerprint-v1"), "partial").unwrap();
        assert!(!load_or_compute(&root, compute).unwrap().1);
        let result = load_or_compute(&root, || panic!("cache hit"));
        assert!(result.unwrap().1);
        fs::remove_file(root.join(".advhd-resource-fingerprint-v1")).unwrap();
        assert!(load_or_compute(&root, || {
            fs::write(&arc, b"concurrent change")?;
            compute()
        })
        .is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
