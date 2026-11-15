//! Private, disposable acceleration state. Original save records remain authoritative.
use bincode::Options;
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
            Ok(()) if &header == MAGIC => match fs::remove_file(&path) {
                Ok(()) => removed += 1,
                Err(error) => errors.push(format!("{}: {error}", path.display())),
            },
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
const MAX_BYTES: u64 = 512 * 1024 * 1024;
pub(crate) const FORMAT: u32 = 3;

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
    pub events: Vec<String>,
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
    let encoded = codec()
        .serialize(&(FORMAT, target))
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
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    if !(48..=MAX_BYTES + 48).contains(&size) {
        return Err("snapshot file length outside supported bounds".into());
    }
    let mut header = [0u8; 48];
    file.read_exact(&mut header).map_err(|e| e.to_string())?;
    if &header[..8] != MAGIC {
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
    profile("snapshot_read", read_started.elapsed().as_micros(), size);
    let hash_started = Instant::now();
    let digest = Sha256::digest(&bytes);
    profile("snapshot_hash", hash_started.elapsed().as_micros(), length);
    if digest.as_slice() != &header[16..] {
        return Err("snapshot checksum mismatch".into());
    }
    let decode_started = Instant::now();
    let snapshot: Snapshot = codec()
        .deserialize(&bytes)
        .map_err(|e| format!("snapshot decode: {e}"))?;
    profile(
        "snapshot_decode",
        decode_started.elapsed().as_micros(),
        length,
    );
    if snapshot.format != FORMAT || snapshot.target != *target {
        return Err("snapshot identity mismatch".into());
    }
    Ok(Some(snapshot))
}
pub(crate) fn store(root: &Path, snapshot: &Snapshot) -> Result<String, String> {
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let path = cache_path(root, &snapshot.target)?;
    let bytes = codec().serialize(snapshot).map_err(|e| e.to_string())?;
    let temporary = path.with_extension(format!(
        "{}-{}.tmp",
        std::process::id(),
        NEXT_WRITE.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = File::create(&temporary).map_err(|e| e.to_string())?;
    file.write_all(MAGIC)
        .and_then(|_| file.write_all(&(bytes.len() as u64).to_le_bytes()))
        .and_then(|_| file.write_all(&Sha256::digest(&bytes)))
        .and_then(|_| file.write_all(&bytes))
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())?;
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
    #[derive(Serialize, Deserialize)]
    struct LegacySnapshot {
        format: u32,
        target: Target,
        anchor_script: String,
        anchor_pc: usize,
        anchor_next_pc: usize,
        core: Vec<u8>,
        host: HostAnchor,
        journal: crate::replay_journal::JournalPrefix,
        events: Vec<String>,
    }

    #[test]
    fn core_bytes_keep_the_complete_v3_legacy_layout() {
        let mut snapshot = example();
        snapshot.core = (0..28 * 1024 * 1024)
            .map(|index| (index % 251) as u8)
            .collect();
        let bytes = codec().serialize(&snapshot).unwrap();
        let legacy: LegacySnapshot = codec().deserialize(&bytes).unwrap();
        assert_eq!(legacy.core, snapshot.core);
        assert_eq!(codec().serialize(&legacy).unwrap(), bytes);
        let restored: Snapshot = codec()
            .deserialize(&codec().serialize(&legacy).unwrap())
            .unwrap();
        assert_eq!(restored.core, snapshot.core);
        assert_eq!(restored.target, snapshot.target);
        assert_eq!(restored.events, snapshot.events);
        assert_eq!(codec().serialize(&restored).unwrap(), bytes);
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
            events: vec!["H\tprior page".into()],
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
        assert_eq!(restored.events, snapshot.events);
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
