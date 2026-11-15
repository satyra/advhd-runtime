//! Actual host-delivered movie frames, retained independently of the source media.
use advhd_probe::Frame;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const MAGIC: &[u8; 8] = b"ADVHDMF1";
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const PIXELS: usize = WIDTH as usize * HEIGHT as usize;
const HEADER_BYTES: usize = 20;
const FILE_BYTES: usize = HEADER_BYTES + PIXELS * 4;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn frame_path(directory: &Path, token: &str) -> Result<PathBuf, String> {
    let hash = token
        .strip_prefix("F1:")
        .ok_or("Unsupported movie frame token")?;
    if hash.len() != 64
        || !hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err("Invalid movie frame digest".into());
    }
    Ok(directory.join(format!("{hash}.frame")))
}

fn create_temporary(directory: &Path, sequence: &AtomicU64) -> io::Result<(PathBuf, File)> {
    loop {
        let path = directory.join(format!(
            ".movie-{}-{}.tmp",
            std::process::id(),
            sequence.fetch_add(1, Ordering::Relaxed)
        ));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            // A killed process can leave this name behind before its PID is reused.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

/// Store the exact ARGB integers passed by the host, using a content-addressed file.
/// The caller must retain this directory for as long as any saved journal refers to it.
pub(crate) fn store(directory: &Path, frame: Option<&Frame>) -> Result<String, String> {
    let Some(frame) = frame else {
        return Ok("none".into());
    };
    if frame.width != WIDTH || frame.height != HEIGHT || frame.argb.len() != PIXELS {
        return Err("Invalid movie checkpoint frame dimensions or pixel count".into());
    }
    let mut bytes = Vec::with_capacity(FILE_BYTES);
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&WIDTH.to_le_bytes());
    bytes.extend_from_slice(&HEIGHT.to_le_bytes());
    bytes.extend_from_slice(&(PIXELS as u32 * 4).to_le_bytes());
    for pixel in &frame.argb {
        bytes.extend_from_slice(&pixel.to_le_bytes());
    }
    let token = format!("F1:{:x}", Sha256::digest(&bytes));
    let path = frame_path(directory, &token)?;
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    if path.try_exists().map_err(|error| error.to_string())? {
        load(directory, &token)?;
        return Ok(token);
    }
    let (temporary, mut file) =
        create_temporary(directory, &TEMP_SEQUENCE).map_err(|error| error.to_string())?;
    let result = (|| -> Result<(), String> {
        file.write_all(&bytes).map_err(|error| error.to_string())?;
        file.sync_all().map_err(|error| error.to_string())?;
        drop(file);
        if let Err(error) = fs::rename(&temporary, &path) {
            // Windows does not replace an existing destination. A concurrent
            // writer may have published these same bytes while we were writing.
            if !path.try_exists().map_err(|error| error.to_string())? {
                return Err(error.to_string());
            }
            load(directory, &token)?;
            fs::remove_file(&temporary).map_err(|error| error.to_string())?;
        }
        Ok(())
    })();
    if result.is_err() && temporary.try_exists().map_err(|error| error.to_string())? {
        fs::remove_file(&temporary).map_err(|error| error.to_string())?;
    }
    result?;
    Ok(token)
}

/// Load without decoding the original movie. Missing/corrupt frames fail restoration.
pub(crate) fn load(directory: &Path, token: &str) -> Result<Option<Frame>, String> {
    if token == "none" {
        return Ok(None);
    }
    let path = frame_path(directory, token)?;
    let mut bytes = Vec::with_capacity(FILE_BYTES);
    File::open(path)
        .map_err(|error| error.to_string())?
        .take((FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() != FILE_BYTES {
        return Err("Invalid movie checkpoint file length".into());
    }
    if &bytes[..8] != MAGIC
        || bytes[8..12] != WIDTH.to_le_bytes()
        || bytes[12..16] != HEIGHT.to_le_bytes()
        || bytes[16..20] != (PIXELS as u32 * 4).to_le_bytes()
    {
        return Err("Invalid movie checkpoint header".into());
    }
    if format!("F1:{:x}", Sha256::digest(&bytes)) != token {
        return Err("Movie checkpoint digest mismatch".into());
    }
    Ok(Some(Frame {
        width: WIDTH,
        height: HEIGHT,
        argb: bytes[HEADER_BYTES..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| i32::from_le_bytes(*pixel))
            .collect(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "advhd-movie-test-{}-{}",
                std::process::id(),
                TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    fn frame() -> Frame {
        Frame {
            width: WIDTH,
            height: HEIGHT,
            argb: (0..PIXELS)
                .map(|index| (index as i32).wrapping_mul(0x10203041))
                .collect(),
        }
    }
    #[test]
    fn argb_roundtrip_reuses_file_and_preserves_none() {
        let directory = Directory::new();
        let frame = frame();
        let token = store(&directory.0, Some(&frame)).unwrap();
        assert_eq!(store(&directory.0, Some(&frame)).unwrap(), token);
        assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 1);
        let restored = load(&directory.0, &token).unwrap().unwrap();
        assert_eq!((restored.width, restored.height), (WIDTH, HEIGHT));
        assert_eq!(restored.argb, frame.argb);
        assert_eq!(store(&directory.0, None).unwrap(), "none");
        assert!(load(&directory.0, "none").unwrap().is_none());
    }
    #[test]
    fn rejects_missing_invalid_tokens_and_invalid_frames() {
        let directory = Directory::new();
        for token in [
            "F2:abc",
            "F1:../escape",
            "F1:FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF",
        ] {
            assert!(load(&directory.0, token).is_err());
        }
        assert!(load(&directory.0, &format!("F1:{}", "0".repeat(64))).is_err());
        let mut invalid = frame();
        invalid.width -= 1;
        assert!(store(&directory.0, Some(&invalid)).is_err());
        invalid.width = WIDTH;
        invalid.argb.pop();
        assert!(store(&directory.0, Some(&invalid)).is_err());
    }

    #[test]
    fn abandoned_temporary_name_does_not_block_a_reused_pid() {
        let directory = Directory::new();
        let abandoned = directory
            .0
            .join(format!(".movie-{}-17.tmp", std::process::id()));
        fs::write(&abandoned, b"partial frame").unwrap();
        let (path, _) = create_temporary(&directory.0, &AtomicU64::new(17)).unwrap();
        assert_eq!(
            path,
            directory
                .0
                .join(format!(".movie-{}-18.tmp", std::process::id()))
        );
        assert_eq!(fs::read(abandoned).unwrap(), b"partial frame");
    }
    #[test]
    fn concurrent_writers_publish_one_complete_frame() {
        let directory = Directory::new();
        let frame = frame();
        let tokens = std::thread::scope(|scope| {
            let writers: Vec<_> = (0..4)
                .map(|_| scope.spawn(|| store(&directory.0, Some(&frame)).unwrap()))
                .collect();
            writers
                .into_iter()
                .map(|writer| writer.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert!(tokens.iter().all(|token| token == &tokens[0]));
        assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 1);
        assert_eq!(
            load(&directory.0, &tokens[0]).unwrap().unwrap().argb,
            frame.argb
        );
    }
    #[test]
    fn rejects_bad_headers_lengths_corruption_and_corrupt_reuse() {
        let directory = Directory::new();
        let frame = frame();
        let token = store(&directory.0, Some(&frame)).unwrap();
        let path = frame_path(&directory.0, &token).unwrap();
        let original = fs::read(&path).unwrap();
        for offset in [0, 8, 12, 16] {
            let mut damaged = original.clone();
            damaged[offset] ^= 1;
            fs::write(&path, damaged).unwrap();
            assert!(load(&directory.0, &token).err().unwrap().contains("header"));
        }
        fs::write(&path, &original[..original.len() - 1]).unwrap();
        assert!(load(&directory.0, &token).err().unwrap().contains("length"));
        let mut oversized = original.clone();
        oversized.push(0);
        fs::write(&path, oversized).unwrap();
        assert!(load(&directory.0, &token).err().unwrap().contains("length"));
        let mut damaged = original;
        damaged[HEADER_BYTES] ^= 1;
        fs::write(&path, damaged).unwrap();
        assert!(load(&directory.0, &token).err().unwrap().contains("digest"));
        assert!(store(&directory.0, Some(&frame)).is_err());
    }
}
