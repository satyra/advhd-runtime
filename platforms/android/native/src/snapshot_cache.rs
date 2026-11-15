//! Private, disposable acceleration state. Original save records remain authoritative.
use crate::host_state::HostState;
use bincode::Options;
use flate2::{write::ZlibEncoder, Compression, Decompress, FlushDecompress, Status};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock,
    },
    time::Instant,
};

static NEXT_WRITE: AtomicU64 = AtomicU64::new(1);
static NEXT_PRUNE: AtomicU64 = AtomicU64::new(1);
struct LiveRecords {
    generation: u64,
    digests: HashSet<String>,
}
static LIVE_RECORDS: OnceLock<Mutex<HashMap<PathBuf, LiveRecords>>> = OnceLock::new();
fn lifecycle() -> &'static Mutex<HashMap<PathBuf, LiveRecords>> {
    LIVE_RECORDS.get_or_init(|| Mutex::new(HashMap::new()))
}
pub(crate) fn set_live_records(root: &Path, record_ids: &[String]) -> Result<u64, String> {
    let generation = NEXT_PRUNE.fetch_add(1, Ordering::Relaxed);
    let digests = record_ids
        .iter()
        .map(|id| format!("{:x}", Sha256::digest(id.as_bytes())))
        .collect();
    lifecycle().lock().map_err(|e| e.to_string())?.insert(
        root.to_owned(),
        LiveRecords {
            generation,
            digests,
        },
    );
    Ok(generation)
}
/// Only this schema's two-digest names and magic can be removed. The 27MB
/// payload is never read. Publication and deletion share the live-set lock.
pub(crate) fn prune_generation(root: &Path, generation: u64) -> Result<usize, String> {
    let directory = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error.to_string()),
    };
    let mut removed = 0;
    let mut errors = Vec::new();
    for entry in directory {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                errors.push(error.to_string());
                continue;
            }
        };
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some((record, key)) = name
            .strip_suffix(".snapshot")
            .and_then(|stem| stem.split_once('-'))
        else {
            continue;
        };
        if ![record, key]
            .iter()
            .all(|part| part.len() == 64 && part.bytes().all(|byte| byte.is_ascii_hexdigit()))
        {
            continue;
        }
        let state = lifecycle().lock().map_err(|e| e.to_string())?;
        let Some(live) = state.get(root).filter(|live| live.generation == generation) else {
            return Ok(removed);
        };
        if live.digests.contains(record) {
            continue;
        }
        let path = entry.path();
        let mut header = [0; 8];
        match File::open(&path).and_then(|mut file| file.read_exact(&mut header)) {
            Ok(()) if &header == MAGIC || &header == JOURNAL_MAGIC => {
                match fs::remove_file(&path) {
                    Ok(()) => removed += 1,
                    Err(error) => errors.push(format!("{}: {error}", path.display())),
                }
            }
            Ok(()) => {}
            Err(error) => errors.push(format!("{}: {error}", path.display())),
        }
    }
    if errors.is_empty() {
        Ok(removed)
    } else {
        Err(format!("pruned={removed}; {}", errors.join("; ")))
    }
}
const MAGIC: &[u8; 8] = b"ADVHSN03";
// Disk containers retain their framing; the reconstructed payload starts with
// its explicit FORMAT3/FORMAT4 marker and uses the corresponding cache key.
const JOURNAL_MAGIC: &[u8; 8] = b"ADVHJC01";
const JOURNAL_METADATA: usize = 32;
const MAX_BYTES: u64 = 512 * 1024 * 1024;
const LEGACY_FORMAT: u32 = 3;
pub(crate) const FORMAT: u32 = 4;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Target {
    pub entry: String,
    pub resources: String,
    pub script: String,
    pub pc: usize,
    pub marker: u32,
    pub choices: String,
    pub journal: String,
    pub record_id: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct HostAnchor {
    pub window: Option<String>,
    pub last_text: Option<String>,
    pub history_page: Option<String>,
    pub speaker: String,
    pub parallel_text: Option<u64>,
    pub parallel_checkpoint: Option<u64>,
    pub phase_checkpoint: Option<u64>,
    pub phase_root: Option<(String, usize, u64)>,
    pub animation_root: Option<(String, usize, u64)>,
    pub last_animation: Option<String>,
    pub text_phase_frame: Option<advhd_probe::Frame>,
    pub phase_ordinal: u64,
    pub idle_text: Option<u64>,
    pub captured: Option<advhd_probe::Frame>,
    pub masked: Option<(
        advhd_probe::MaskedTransition,
        advhd_probe::Frame,
        advhd_probe::Frame,
        Vec<u8>,
    )>,
    pub transition: Option<(
        advhd_probe::CapturedTransition,
        advhd_probe::Frame,
        advhd_probe::Frame,
    )>,
    pub consumed_choices: Vec<(String, usize, u16)>,
    pub fingerprinted: bool,
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Snapshot {
    pub format: u32,
    pub target: Target,
    pub anchor_script: String,
    pub anchor_pc: usize,
    pub anchor_next_pc: usize,
    #[serde(deserialize_with = "deserialize_core_bytes")]
    pub core: Vec<u8>,
    pub host: HostAnchor,
    pub journal: crate::replay_journal::JournalPrefix,
    pub presentation: HostState,
}
#[derive(Serialize, Deserialize)]
struct LegacySnapshot {
    format: u32,
    target: Target,
    anchor_script: String,
    anchor_pc: usize,
    anchor_next_pc: usize,
    #[serde(deserialize_with = "deserialize_core_bytes")]
    core: Vec<u8>,
    host: HostAnchor,
    journal: crate::replay_journal::JournalPrefix,
    events: Vec<String>,
}

fn deserialize_core_bytes<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<u8>, D::Error> {
    struct CoreBytes;
    impl<'de> serde::de::Visitor<'de> for CoreBytes {
        type Value = Vec<u8>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("core snapshot bytes")
        }
        fn visit_byte_buf<E: serde::de::Error>(self, bytes: Vec<u8>) -> Result<Self::Value, E> {
            Ok(bytes)
        }
        fn visit_bytes<E: serde::de::Error>(self, bytes: &[u8]) -> Result<Self::Value, E> {
            Ok(bytes.to_vec())
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut sequence: A,
        ) -> Result<Self::Value, A::Error> {
            let mut bytes = Vec::new();
            while let Some(byte) = sequence.next_element()? {
                bytes.push(byte);
            }
            Ok(bytes)
        }
    }
    // The v3 fixed-integer Vec<u8> encoding already has this byte-buffer
    // layout. Retain its serializer and let bincode copy the core in bulk.
    deserializer.deserialize_byte_buf(CoreBytes)
}
pub(crate) fn capture_location_matches(
    restoring: bool,
    target: Option<&(String, usize)>,
    script: &str,
    next_pc: usize,
) -> bool {
    !restoring
        || target.is_some_and(|(target_script, target_pc)| {
            target_script == script && *target_pc == next_pc
        })
}
fn codec() -> impl Options {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(MAX_BYTES)
        .reject_trailing_bytes()
}
fn cache_path(root: &Path, target: &Target) -> Result<PathBuf, String> {
    cache_path_format(root, target, FORMAT)
}
fn cache_path_format(root: &Path, target: &Target, format: u32) -> Result<PathBuf, String> {
    let encoded = codec()
        .serialize(&(format, target))
        .map_err(|e| e.to_string())?;
    Ok(root.join(format!(
        "{:x}-{:x}.snapshot",
        Sha256::digest(target.record_id.as_bytes()),
        Sha256::digest(encoded)
    )))
}
#[cfg(test)]
pub(crate) fn load(root: &Path, target: &Target) -> Result<Option<Snapshot>, String> {
    load_profiled(root, target, |_, _, _| {})
}
pub(crate) fn load_profiled(
    root: &Path,
    target: &Target,
    mut profile: impl FnMut(&str, u128, u64),
) -> Result<Option<Snapshot>, String> {
    let read_started = Instant::now();
    let path = cache_path(root, target)?;
    let mut file = match File::open(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let legacy_path = cache_path_format(root, target, LEGACY_FORMAT)?;
            match File::open(&legacy_path) {
                Ok(file) => file,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(error) => return Err(format!("{}: {error}", legacy_path.display())),
            }
        }
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    if !(48..=MAX_BYTES + 48).contains(&size) {
        return Err("snapshot file length outside supported bounds".into());
    }
    let mut header = [0u8; 48];
    file.read_exact(&mut header).map_err(|e| e.to_string())?;
    let wrapped = &header[..8] == JOURNAL_MAGIC;
    if &header[..8] != MAGIC && !wrapped {
        return Err("snapshot magic/version mismatch".into());
    }
    let length = u64::from_le_bytes(header[8..16].try_into().unwrap());
    if length != size - 48 {
        return Err("snapshot payload length mismatch".into());
    }
    let mut bytes = Vec::with_capacity(length as usize);
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 != length {
        return Err("snapshot payload read length mismatch".into());
    }
    profile("snapshot_read", read_started.elapsed().as_micros(), size);
    let hash_started = Instant::now();
    let mut checksum = Sha256::new();
    if wrapped {
        checksum.update(&header[..16]);
    }
    checksum.update(&bytes);
    let digest = checksum.finalize();
    profile("snapshot_hash", hash_started.elapsed().as_micros(), length);
    if digest.as_slice() != &header[16..] {
        return Err("snapshot checksum mismatch".into());
    }
    if wrapped {
        let decompress_started = Instant::now();
        unwrap_journal(&mut bytes)?;
        profile(
            "snapshot_decompress",
            decompress_started.elapsed().as_micros(),
            bytes.len() as u64,
        );
    }
    let decode_started = Instant::now();
    let snapshot = decode_payload(&bytes)?;
    profile(
        "snapshot_decode",
        decode_started.elapsed().as_micros(),
        bytes.len() as u64,
    );
    if snapshot.format != FORMAT || snapshot.target != *target {
        return Err("snapshot identity mismatch".into());
    }
    Ok(Some(snapshot))
}
fn decode_payload(bytes: &[u8]) -> Result<Snapshot, String> {
    let format = bytes.get(..4).ok_or("snapshot decode: truncated format")?;
    match u32::from_le_bytes(format.try_into().unwrap()) {
        FORMAT => codec()
            .deserialize(bytes)
            .map_err(|error| format!("snapshot decode: {error}")),
        LEGACY_FORMAT => {
            let old: LegacySnapshot = codec()
                .deserialize(bytes)
                .map_err(|error| format!("snapshot decode: {error}"))?;
            Ok(Snapshot {
                format: FORMAT,
                target: old.target,
                anchor_script: old.anchor_script,
                anchor_pc: old.anchor_pc,
                anchor_next_pc: old.anchor_next_pc,
                core: old.core,
                host: old.host,
                journal: old.journal,
                presentation: HostState::from_events(&old.events)?,
            })
        }
        _ => Err("snapshot identity/version mismatch".into()),
    }
}
/// Expand only the journal in place. The compressed journal is copied aside;
/// prefix/core and suffix/events never need another full payload allocation.
fn unwrap_journal(bytes: &mut Vec<u8>) -> Result<(), String> {
    if bytes.len() < JOURNAL_METADATA {
        return Err("snapshot journal metadata truncated".into());
    }
    let field = |offset| u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap());
    let raw_length = field(0);
    let prefix_length = field(8);
    let journal_length = field(16);
    let stored_length = field(24);
    if raw_length > MAX_BYTES
        || prefix_length > raw_length
        || journal_length > raw_length - prefix_length
    {
        return Err("snapshot journal decoded length outside supported bounds".into());
    }
    let suffix_length = raw_length - prefix_length - journal_length;
    let expected = (JOURNAL_METADATA as u64)
        .checked_add(prefix_length)
        .and_then(|length| length.checked_add(stored_length))
        .and_then(|length| length.checked_add(suffix_length));
    if expected != Some(bytes.len() as u64) {
        return Err("snapshot journal stored length mismatch".into());
    }
    let raw_length = raw_length as usize;
    let prefix_length = prefix_length as usize;
    let journal_length = journal_length as usize;
    let stored_length = stored_length as usize;
    let journal_start = JOURNAL_METADATA + prefix_length;
    let suffix_start = journal_start + stored_length;
    let compressed = bytes[journal_start..suffix_start].to_vec();
    bytes.resize(raw_length.max(bytes.len()), 0);
    bytes.copy_within(JOURNAL_METADATA..journal_start, 0);
    bytes.copy_within(
        suffix_start..suffix_start + suffix_length as usize,
        prefix_length + journal_length,
    );
    bytes.truncate(raw_length);
    let mut decoder = Decompress::new(true);
    let status = decoder
        .decompress(
            &compressed,
            &mut bytes[prefix_length..prefix_length + journal_length],
            FlushDecompress::Finish,
        )
        .map_err(|error| format!("snapshot journal decompress: {error}"))?;
    if status != Status::StreamEnd
        || decoder.total_in() != stored_length as u64
        || decoder.total_out() != journal_length as u64
    {
        return Err("snapshot journal compressed stream length/trailing data mismatch".into());
    }
    Ok(())
}

pub(crate) fn store(root: &Path, snapshot: &Snapshot) -> Result<String, String> {
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let path = cache_path(root, &snapshot.target)?;
    let bytes = codec().serialize(snapshot).map_err(|e| e.to_string())?;
    // Measure the prefix without walking or copying the core's byte buffer.
    let prefix_length = codec()
        .serialized_size(&(
            snapshot.format,
            &snapshot.target,
            &snapshot.anchor_script,
            snapshot.anchor_pc,
            snapshot.anchor_next_pc,
        ))
        .map_err(|error| error.to_string())? as usize
        + 8
        + snapshot.core.len()
        + codec()
            .serialized_size(&snapshot.host)
            .map_err(|error| error.to_string())? as usize;
    let journal_length = codec()
        .serialized_size(&snapshot.journal)
        .map_err(|error| error.to_string())? as usize;
    let suffix_start = prefix_length + journal_length;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder
        .write_all(&bytes[prefix_length..suffix_start])
        .map_err(|error| error.to_string())?;
    let compressed = encoder.finish().map_err(|error| error.to_string())?;
    let wrapped = compressed.len() + JOURNAL_METADATA < journal_length;
    let mut metadata = [0u8; JOURNAL_METADATA];
    metadata[..8].copy_from_slice(&(bytes.len() as u64).to_le_bytes());
    metadata[8..16].copy_from_slice(&(prefix_length as u64).to_le_bytes());
    metadata[16..24].copy_from_slice(&(journal_length as u64).to_le_bytes());
    metadata[24..32].copy_from_slice(&(compressed.len() as u64).to_le_bytes());
    let segments: Vec<&[u8]> = if wrapped {
        vec![
            &metadata,
            &bytes[..prefix_length],
            &compressed,
            &bytes[suffix_start..],
        ]
    } else {
        vec![&bytes]
    };
    let mut header = [0u8; 48];
    header[..8].copy_from_slice(if wrapped { JOURNAL_MAGIC } else { MAGIC });
    header[8..16].copy_from_slice(
        &(segments.iter().map(|segment| segment.len()).sum::<usize>() as u64).to_le_bytes(),
    );
    let mut checksum = Sha256::new();
    if wrapped {
        checksum.update(&header[..16]);
    }
    for segment in &segments {
        checksum.update(segment);
    }
    header[16..].copy_from_slice(&checksum.finalize());
    let temporary = path.with_extension(format!(
        "{}-{}.tmp",
        std::process::id(),
        NEXT_WRITE.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = File::create(&temporary).map_err(|e| e.to_string())?;
    file.write_all(&header).map_err(|error| error.to_string())?;
    for segment in segments {
        file.write_all(segment).map_err(|error| error.to_string())?;
    }
    file.sync_all().map_err(|error| error.to_string())?;
    drop(file);
    let state = lifecycle().lock().map_err(|e| e.to_string())?;
    let record_digest = format!("{:x}", Sha256::digest(snapshot.target.record_id.as_bytes()));
    if state
        .get(root)
        .is_some_and(|live| !live.digests.contains(&record_digest))
    {
        fs::remove_file(&temporary).map_err(|e| e.to_string())?;
        return Err("snapshot record was deleted or overwritten before publication".into());
    }
    fs::rename(&temporary, &path).map_err(|e| e.to_string())?;
    Ok(path.file_stem().unwrap().to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_root(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "advhd-snapshot-{label}-{}-{}",
            std::process::id(),
            NEXT_WRITE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn compressed_example() -> Snapshot {
        let mut snapshot = example();
        snapshot.core = (0..128 * 1024).map(|index| (index % 251) as u8).collect();
        snapshot.presentation = HostState::from_events(&[
            "N\t名前😀".into(),
            "H\t冒号:制表\t换行\n空字符\0尾".into(),
            "I".into(),
            "GAL\t1,2".into(),
        ])
        .unwrap();
        snapshot.host.text_phase_frame = Some(advhd_probe::Frame {
            width: 2,
            height: 1,
            argb: vec![-1, 42],
        });
        let mut journal = crate::replay_journal::Journal::new_session("", false).unwrap();
        for index in 0..2000 {
            journal.observe(&format!("snapshot-storage-regression:{index}"));
        }
        snapshot.journal = journal.prefix();
        snapshot
    }

    fn legacy_bytes(snapshot: &Snapshot) -> Vec<u8> {
        let payload = codec().serialize(snapshot).unwrap();
        [
            MAGIC.as_slice(),
            &(payload.len() as u64).to_le_bytes(),
            Sha256::digest(&payload).as_slice(),
            &payload,
        ]
        .concat()
    }

    fn reseal_wrapper(bytes: &mut [u8]) {
        let length = (bytes.len() - 48) as u64;
        bytes[8..16].copy_from_slice(&length.to_le_bytes());
        let mut hash = Sha256::new();
        hash.update(&bytes[..16]);
        hash.update(&bytes[48..]);
        bytes[16..48].copy_from_slice(&hash.finalize());
    }

    #[test]
    fn journal_wrapper_small_journal_keeps_overlapping_prefix_and_suffix_exact() {
        let snapshot = example();
        let raw = codec().serialize(&snapshot).unwrap();
        let journal = codec().serialize(&snapshot.journal).unwrap();
        assert!(journal.len() < JOURNAL_METADATA);
        let suffix_length = codec().serialized_size(&snapshot.presentation).unwrap() as usize;
        let prefix_length = raw.len() - suffix_length - journal.len();
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&journal).unwrap();
        let compressed = encoder.finish().unwrap();
        let mut wrapped = Vec::new();
        for length in [raw.len(), prefix_length, journal.len(), compressed.len()] {
            wrapped.extend_from_slice(&(length as u64).to_le_bytes());
        }
        wrapped.extend_from_slice(&raw[..prefix_length]);
        wrapped.extend_from_slice(&compressed);
        wrapped.extend_from_slice(&raw[prefix_length + journal.len()..]);
        unwrap_journal(&mut wrapped).unwrap();
        assert_eq!(wrapped, raw);
    }

    #[test]
    fn journal_wrapper_reconstructs_identical_v3_and_reads_legacy_without_rewriting() {
        let root = test_root("journal-roundtrip");
        let snapshot = compressed_example();
        let expected = codec().serialize(&snapshot).unwrap();
        let key = store(&root, &snapshot).unwrap();
        let path = cache_path(&root, &snapshot.target).unwrap();
        assert_eq!(path.file_stem().unwrap(), key.as_str());
        let wrapped = fs::read(&path).unwrap();
        assert_eq!(&wrapped[..8], JOURNAL_MAGIC);
        assert!(wrapped.len() < expected.len());
        let mut raw = wrapped[48..].to_vec();
        unwrap_journal(&mut raw).unwrap();
        assert_eq!(raw, expected);
        let mut stages = Vec::new();
        let restored = load_profiled(&root, &snapshot.target, |stage, _, size| {
            stages.push((stage.to_owned(), size))
        })
        .unwrap()
        .unwrap();
        assert_eq!(codec().serialize(&restored).unwrap(), expected);
        assert_eq!(
            stages
                .iter()
                .map(|(stage, _)| stage.as_str())
                .collect::<Vec<_>>(),
            [
                "snapshot_read",
                "snapshot_hash",
                "snapshot_decompress",
                "snapshot_decode"
            ]
        );
        assert_eq!(stages[2].1, expected.len() as u64);
        assert_eq!(fs::read(&path).unwrap(), wrapped);
        let legacy = legacy_bytes(&snapshot);
        fs::write(&path, &legacy).unwrap();
        assert_eq!(
            codec()
                .serialize(&load(&root, &snapshot.target).unwrap().unwrap())
                .unwrap(),
            expected
        );
        assert_eq!(fs::read(&path).unwrap(), legacy);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn journal_wrapper_rejects_corruption_metadata_limits_stream_trailing_and_truncation() {
        let root = test_root("journal-corruption");
        let snapshot = compressed_example();
        store(&root, &snapshot).unwrap();
        let path = cache_path(&root, &snapshot.target).unwrap();
        let original = fs::read(&path).unwrap();
        let field = |offset| u64::from_le_bytes(original[offset..offset + 8].try_into().unwrap());
        let raw_length = field(48);
        let prefix_length = field(56) as usize;
        let packed_length = field(72) as usize;
        let packed_start = 48 + JOURNAL_METADATA + prefix_length;
        let packed_end = packed_start + packed_length;
        let reject = |bytes: &[u8], expected: &str| {
            fs::write(&path, bytes).unwrap();
            let error = load(&root, &snapshot.target).err().unwrap();
            assert!(error.contains(expected), "expected {expected}: {error}");
        };
        for offset in [
            16,
            48,
            56,
            64,
            72,
            packed_start,
            packed_end,
            original.len() - 1,
        ] {
            let mut malformed = original.clone();
            malformed[offset] ^= 1;
            reject(&malformed, "checksum");
        }
        for length in [0, 7, 47, 48, 79, original.len() - 1] {
            reject(
                &original[..length],
                if length < 48 {
                    "outside supported bounds"
                } else {
                    "length"
                },
            );
        }
        for (offset, value) in [
            (48, MAX_BYTES + 1),
            (48, u64::MAX),
            (56, raw_length + 1),
            (64, raw_length + 1),
            (72, u64::MAX),
        ] {
            let mut malformed = original.clone();
            malformed[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
            reseal_wrapper(&mut malformed);
            reject(
                &malformed,
                if offset == 72 {
                    "stored length"
                } else {
                    "outside supported bounds"
                },
            );
        }
        let mut malformed = original.clone();
        malformed[packed_start] ^= 0xff;
        reseal_wrapper(&mut malformed);
        reject(&malformed, "decompress");
        // Valid outer checksum must not hide a truncated or suffixed zlib stream.
        for trailing in [false, true] {
            let mut malformed = original.clone();
            let new_length = if trailing {
                malformed.insert(packed_end, 0);
                packed_length + 1
            } else {
                malformed.remove(packed_end - 1);
                packed_length - 1
            };
            malformed[72..80].copy_from_slice(&(new_length as u64).to_le_bytes());
            reseal_wrapper(&mut malformed);
            reject(&malformed, "compressed stream");
        }
        // The stream must produce exactly the declared journal byte count.
        for increment in [false, true] {
            let mut malformed = original.clone();
            let journal_length = field(64);
            let adjust = |value| if increment { value + 1 } else { value - 1 };
            malformed[48..56].copy_from_slice(&adjust(raw_length).to_le_bytes());
            malformed[64..72].copy_from_slice(&adjust(journal_length).to_le_bytes());
            reseal_wrapper(&mut malformed);
            reject(&malformed, "compressed stream");
        }
        let mut malformed = original.clone();
        malformed.push(0);
        malformed[48..56].copy_from_slice(&(raw_length + 1).to_le_bytes());
        reseal_wrapper(&mut malformed);
        reject(&malformed, "snapshot decode");
        // Reconstructed payload still enforces FORMAT and full target identity.
        let mut changed = compressed_example();
        changed.format = FORMAT + 1;
        store(&root, &changed).unwrap();
        assert!(load(&root, &snapshot.target)
            .err()
            .unwrap()
            .contains("identity"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn journal_wrapper_and_legacy_share_prune_and_atomic_publication_rules() {
        let root = test_root("journal-lifecycle");
        let snapshot = compressed_example();
        store(&root, &snapshot).unwrap();
        let path = cache_path(&root, &snapshot.target).unwrap();
        let before = fs::read(&path).unwrap();
        let mut legacy = example();
        legacy.target.record_id = "legacy-deleted".into();
        store(&root, &legacy).unwrap();
        assert_eq!(
            &fs::read(cache_path(&root, &legacy.target).unwrap()).unwrap()[..8],
            MAGIC
        );
        let stale = set_live_records(&root, &[]).unwrap();
        let generation =
            set_live_records(&root, std::slice::from_ref(&snapshot.target.record_id)).unwrap();
        assert_eq!(prune_generation(&root, stale).unwrap(), 0);
        assert_eq!(prune_generation(&root, generation).unwrap(), 1);
        assert_eq!(fs::read(&path).unwrap(), before);
        let removed = set_live_records(&root, &[]).unwrap();
        let mut changed = compressed_example();
        changed.core.push(7);
        assert!(store(&root, &changed)
            .err()
            .unwrap()
            .contains("before publication"));
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert_eq!(prune_generation(&root, removed).unwrap(), 1);
        fs::remove_dir(&root).unwrap();
    }

    #[test]
    fn legacy_v3_layout_converts_to_v4_presentation_without_losing_other_fields() {
        let snapshot = example();
        let legacy = LegacySnapshot {
            format: LEGACY_FORMAT,
            target: snapshot.target.clone(),
            anchor_script: snapshot.anchor_script.clone(),
            anchor_pc: snapshot.anchor_pc,
            anchor_next_pc: snapshot.anchor_next_pc,
            core: vec![7; 1024 * 1024],
            host: snapshot.host.clone(),
            journal: snapshot.journal.clone(),
            events: vec!["N\tname".into(), "H\tname\nprior".into()],
        };
        let bytes = codec().serialize(&legacy).unwrap();
        let restored = decode_payload(&bytes).unwrap();
        assert_eq!(restored.format, FORMAT);
        assert_eq!(restored.core, legacy.core);
        assert_eq!(restored.target, legacy.target);
        assert_eq!(
            restored.presentation,
            HostState::from_events(&legacy.events).unwrap()
        );
        let new_bytes = codec().serialize(&restored).unwrap();
        assert_eq!(
            decode_payload(&new_bytes).unwrap().presentation,
            restored.presentation
        );
    }

    #[test]
    fn old_v3_keys_raw_and_wrapped_load_without_rewriting_and_new_v4_takes_precedence() {
        for wrapped in [false, true] {
            let root = test_root("v3-key-migration");
            fs::create_dir_all(&root).unwrap();
            let new = compressed_example();
            let old = LegacySnapshot {
                format: LEGACY_FORMAT,
                target: new.target.clone(),
                anchor_script: new.anchor_script.clone(),
                anchor_pc: new.anchor_pc,
                anchor_next_pc: new.anchor_next_pc,
                core: new.core.clone(),
                host: new.host.clone(),
                journal: new.journal.clone(),
                events: vec![
                    "N\told name".into(),
                    "H\told history".into(),
                    "GAL\t7,8".into(),
                ],
            };
            let raw = codec().serialize(&old).unwrap();
            let payload = if wrapped {
                let journal = codec().serialize(&old.journal).unwrap();
                let suffix_length = codec().serialized_size(&old.events).unwrap() as usize;
                let prefix_length = raw.len() - journal.len() - suffix_length;
                let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
                encoder.write_all(&journal).unwrap();
                let compressed = encoder.finish().unwrap();
                let mut payload = Vec::new();
                for length in [raw.len(), prefix_length, journal.len(), compressed.len()] {
                    payload.extend_from_slice(&(length as u64).to_le_bytes());
                }
                payload.extend_from_slice(&raw[..prefix_length]);
                payload.extend_from_slice(&compressed);
                payload.extend_from_slice(&raw[prefix_length + journal.len()..]);
                payload
            } else {
                raw
            };
            let mut header = [0u8; 48];
            header[..8].copy_from_slice(if wrapped { JOURNAL_MAGIC } else { MAGIC });
            header[8..16].copy_from_slice(&(payload.len() as u64).to_le_bytes());
            let mut hash = Sha256::new();
            if wrapped {
                hash.update(&header[..16]);
            }
            hash.update(&payload);
            header[16..].copy_from_slice(&hash.finalize());
            let old_file = [header.as_slice(), payload.as_slice()].concat();
            let old_path = cache_path_format(&root, &new.target, LEGACY_FORMAT).unwrap();
            let new_path = cache_path(&root, &new.target).unwrap();
            assert_ne!(old_path, new_path);
            fs::write(&old_path, &old_file).unwrap();
            let migrated = load(&root, &new.target).unwrap().unwrap();
            assert_eq!(migrated.format, FORMAT);
            assert_eq!(
                migrated.presentation,
                HostState::from_events(&old.events).unwrap()
            );
            assert_eq!(migrated.core, old.core);
            assert_eq!(
                codec().serialize(&migrated.host).unwrap(),
                codec().serialize(&old.host).unwrap()
            );
            assert_eq!(
                codec().serialize(&migrated.journal).unwrap(),
                codec().serialize(&old.journal).unwrap()
            );
            assert_eq!(fs::read(&old_path).unwrap(), old_file);
            assert!(!new_path.exists());
            store(&root, &new).unwrap();
            assert_eq!(
                load(&root, &new.target).unwrap().unwrap().presentation,
                new.presentation
            );
            assert_eq!(fs::read(&old_path).unwrap(), old_file);
            // Both generations participate in the same live-record lifecycle.
            let live =
                set_live_records(&root, std::slice::from_ref(&new.target.record_id)).unwrap();
            assert_eq!(prune_generation(&root, live).unwrap(), 0);
            let removed = set_live_records(&root, &[]).unwrap();
            assert_eq!(prune_generation(&root, removed).unwrap(), 2);
            fs::remove_dir(&root).unwrap();
        }
    }

    #[test]
    fn core_bytes_reject_truncation_bad_lengths_and_preserve_512_mib_limit() {
        let snapshot = example();
        let bytes = codec().serialize(&snapshot).unwrap();
        let core_offset = codec()
            .serialized_size(&(
                snapshot.format,
                &snapshot.target,
                &snapshot.anchor_script,
                snapshot.anchor_pc,
                snapshot.anchor_next_pc,
            ))
            .unwrap() as usize;
        for length in 0..bytes.len() {
            assert!(codec().deserialize::<Snapshot>(&bytes[..length]).is_err());
        }
        for length in [0, 2, 4, u64::MAX] {
            let mut malformed = bytes.clone();
            malformed[core_offset..core_offset + 8].copy_from_slice(&length.to_le_bytes());
            assert!(codec().deserialize::<Snapshot>(&malformed).is_err());
        }
        for length in [MAX_BYTES, MAX_BYTES + 1] {
            let mut malformed = bytes.clone();
            malformed[core_offset..core_offset + 8].copy_from_slice(&length.to_le_bytes());
            assert!(codec().deserialize::<Snapshot>(&malformed).is_err());
            let error = codec()
                .deserialize_from::<_, Snapshot>(malformed.as_slice())
                .err()
                .unwrap();
            assert!(matches!(*error, bincode::ErrorKind::SizeLimit));
        }
        assert!(codec()
            .with_limit(bytes.len() as u64)
            .deserialize_from::<_, Snapshot>(bytes.as_slice())
            .is_ok());
        let error = codec()
            .with_limit(bytes.len() as u64 - 1)
            .deserialize_from::<_, Snapshot>(bytes.as_slice())
            .err()
            .unwrap();
        assert!(matches!(*error, bincode::ErrorKind::SizeLimit));
    }

    fn example() -> Snapshot {
        Snapshot {
            format: FORMAT,
            target: Target {
                entry: "S1:opening".into(),
                resources: "sha".into(),
                script: "S".into(),
                pc: 7,
                marker: 0,
                choices: String::new(),
                journal: String::new(),
                record_id: "one-save".into(),
            },
            anchor_script: "S".into(),
            anchor_pc: 3,
            anchor_next_pc: 7,
            core: vec![1, 2, 3],
            journal: crate::replay_journal::Journal::new_session("", true)
                .unwrap()
                .prefix(),
            presentation: HostState::from_events(&["H\tprior page".into()]).unwrap(),
            host: HostAnchor {
                window: None,
                last_text: None,
                history_page: None,
                speaker: String::new(),
                parallel_text: None,
                parallel_checkpoint: None,
                phase_checkpoint: None,
                phase_root: None,
                animation_root: None,
                last_animation: None,
                text_phase_frame: None,
                phase_ordinal: 0,
                idle_text: None,
                captured: None,
                masked: None,
                transition: None,
                consumed_choices: Vec::new(),
                fingerprinted: false,
            },
        }
    }
    #[test]
    fn lifecycle_retains_shared_records_cancels_old_prunes_and_rejects_deleted_queued_writes() {
        let root = std::env::temp_dir().join(format!(
            "advhd-snapshot-lifecycle-{}-{}",
            std::process::id(),
            NEXT_WRITE.fetch_add(1, Ordering::Relaxed)
        ));
        let live = example();
        let mut dead = example();
        dead.target.record_id = "deleted-save".into();
        store(&root, &live).unwrap();
        store(&root, &dead).unwrap();
        let live_path = cache_path(&root, &live.target).unwrap();
        let dead_path = cache_path(&root, &dead.target).unwrap();
        let stale = set_live_records(&root, &[]).unwrap();
        let current = set_live_records(
            &root,
            &[live.target.record_id.clone(), live.target.record_id.clone()],
        )
        .unwrap();
        assert_eq!(prune_generation(&root, stale).unwrap(), 0);
        assert!(live_path.exists() && dead_path.exists());
        let foreign = root.join(format!("{}-{}.snapshot", "f".repeat(64), "e".repeat(64)));
        fs::write(&foreign, b"OTHERFMT untouched").unwrap();
        assert_eq!(prune_generation(&root, current).unwrap(), 1);
        assert!(live_path.exists() && !dead_path.exists() && foreign.exists());
        assert!(store(&root, &dead)
            .err()
            .unwrap()
            .contains("deleted or overwritten"));
        assert!(!dead_path.exists());
        fs::remove_file(live_path).unwrap();
        fs::remove_file(foreign).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn deep_restore_captures_one_exact_pretext_but_live_play_keeps_current_anchor() {
        let target = ("ANNA_1_11".to_owned(), 16036);
        let count = (0..9231)
            .filter(|page| {
                capture_location_matches(
                    true,
                    Some(&target),
                    "ANNA_1_11",
                    if *page == 9230 { 16036 } else { *page },
                )
            })
            .count();
        assert_eq!(count, 1);
        assert!(!capture_location_matches(
            true,
            Some(&target),
            "OTHER",
            16036
        ));
        assert!(!capture_location_matches(true, None, "ANNA_1_11", 16036));
        assert!(capture_location_matches(false, None, "OTHER", 1));
    }
    #[test]
    fn private_file_roundtrip_detects_checksum_corruption_and_length_bombs() {
        let root = std::env::temp_dir().join(format!(
            "advhd-snapshot-test-{}-{}",
            std::process::id(),
            NEXT_WRITE.fetch_add(1, Ordering::Relaxed)
        ));
        let snapshot = example();
        store(&root, &snapshot).unwrap();
        let path = cache_path(&root, &snapshot.target).unwrap();
        let mut stages = Vec::new();
        let restored = load_profiled(&root, &snapshot.target, |stage, _, bytes| {
            stages.push((stage.to_owned(), bytes));
        })
        .unwrap()
        .unwrap();
        assert_eq!(
            stages
                .iter()
                .map(|(stage, _)| stage.as_str())
                .collect::<Vec<_>>(),
            ["snapshot_read", "snapshot_hash", "snapshot_decode"]
        );
        assert_eq!(stages[0].1, fs::metadata(&path).unwrap().len());
        assert_eq!(stages[1].1, stages[0].1 - 48);
        assert_eq!(stages[2].1, stages[1].1);
        assert_eq!(restored.target, snapshot.target);
        assert_eq!(restored.core, snapshot.core);
        assert_eq!(restored.presentation, snapshot.presentation);
        let mut bytes = fs::read(&path).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        fs::write(&path, &bytes).unwrap();
        assert!(load(&root, &snapshot.target)
            .err()
            .unwrap()
            .contains("checksum"));
        bytes[8..16].copy_from_slice(&u64::MAX.to_le_bytes());
        fs::write(&path, &bytes).unwrap();
        assert!(load(&root, &snapshot.target)
            .err()
            .unwrap()
            .contains("length"));
        // Bincode 1.3's slice decoder does not apply its configured size
        // limit. The file boundary therefore rejects oversized payloads
        // before reading or allocating them, independently of the visitor.
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(MAX_BYTES + 49)
            .unwrap();
        assert!(load(&root, &snapshot.target)
            .err()
            .unwrap()
            .contains("outside supported bounds"));
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn target_identity_includes_route_journal_resources_and_marker() {
        let root = Path::new("cache");
        let original = Target {
            entry: "S1:opening".into(),
            resources: "sha".into(),
            script: "S".into(),
            pc: 7,
            marker: 0,
            choices: "S:3:1".into(),
            journal: "J7;1,T:S:7:0=".into(),
            record_id: "record-1".into(),
        };
        let key = cache_path(root, &original).unwrap();
        for field in 0..8 {
            let mut changed = original.clone();
            match field {
                0 => changed.entry.push('x'),
                1 => changed.resources.push('x'),
                2 => changed.script.push('x'),
                3 => changed.pc += 1,
                4 => changed.marker += 1,
                5 => changed.choices.push('x'),
                6 => changed.journal.push('x'),
                _ => changed.record_id.push('x'),
            }
            assert_ne!(key, cache_path(root, &changed).unwrap());
        }
    }
}
