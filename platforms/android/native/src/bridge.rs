use crate::choice_history::parse_replay_choices;
use crate::frame_pacing::FramePacing;
use crate::quiet_events::QuietEvents;
use crate::replay_journal::Journal;
use crate::snapshot_cache::{self, HostAnchor, Snapshot, Target};
use jni::{
    objects::{JIntArray, JObject, JString},
    sys::{jboolean, jint, jintArray, jlong, jstring},
    JNIEnv,
};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

struct PendingSnapshot {
    script: String,
    pc: usize,
    next_pc: usize,
    encode: Rc<dyn Fn() -> Result<Vec<u8>, String>>,
    host: HostAnchor,
    events_len: usize,
    journal_cursor: crate::replay_journal::JournalCursor,
}

trait PlaybackInputs {
    fn recv(&self) -> Result<Input, mpsc::RecvError>;
    fn try_recv(&self) -> Result<Input, TryRecvError>;
    fn recv_timeout(&self, timeout: Duration) -> Result<Input, RecvTimeoutError>;
}
impl PlaybackInputs for Receiver<Input> {
    fn recv(&self) -> Result<Input, mpsc::RecvError> {
        Receiver::recv(self)
    }
    fn try_recv(&self) -> Result<Input, TryRecvError> {
        Receiver::try_recv(self)
    }
    fn recv_timeout(&self, timeout: Duration) -> Result<Input, RecvTimeoutError> {
        Receiver::recv_timeout(self, timeout)
    }
}
struct SnapshotInputs<F> {
    receiver: Receiver<Input>,
    cache: F,
}
impl<F: Fn(Target)> PlaybackInputs for SnapshotInputs<F> {
    fn recv(&self) -> Result<Input, mpsc::RecvError> {
        loop {
            match self.receiver.recv()? {
                Input::CacheSnapshot(target) => (self.cache)(target),
                other => return Ok(other),
            }
        }
    }
    fn try_recv(&self) -> Result<Input, TryRecvError> {
        loop {
            match self.receiver.try_recv()? {
                Input::CacheSnapshot(target) => (self.cache)(target),
                other => return Ok(other),
            }
        }
    }
    fn recv_timeout(&self, timeout: Duration) -> Result<Input, RecvTimeoutError> {
        let deadline = Instant::now() + timeout;
        loop {
            match self
                .receiver
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))?
            {
                Input::CacheSnapshot(target) => (self.cache)(target),
                other => return Ok(other),
            }
        }
    }
}
fn validate_snapshot_choices(
    target: &Target,
    consumed: &[(String, usize, u16)],
) -> Result<(), String> {
    let choices = parse_replay_choices(&target.choices)?;
    if choices.len() < consumed.len() || !choices.iter().take(consumed.len()).eq(consumed.iter()) {
        return Err("snapshot choices differ from target prefix".into());
    }
    Ok(())
}
fn write_snapshot_request(
    root: &Path,
    entry: &str,
    resources: &str,
    pending: &Option<PendingSnapshot>,
    source_journal: &Journal,
    source_events: &QuietEvents,
    mut target: Target,
) -> Result<String, String> {
    if target.record_id.is_empty() {
        return Err("snapshot request has no save record identity".into());
    }
    if target.entry != entry || resources.is_empty() {
        return Err("snapshot request entry/resources unavailable".into());
    }
    if !target.resources.is_empty() && target.resources != resources {
        return Err("snapshot request resources differ".into());
    }
    let pending = pending
        .as_ref()
        .ok_or("no supported pretext snapshot boundary")?;
    if pending.script != target.script {
        return Err("snapshot target has no retained pretext in the same script".into());
    }
    validate_snapshot_choices(&target, &pending.host.consumed_choices)?;
    let journal = Journal::new_session(&target.journal, target.pc > 0)?;
    let prefix = source_journal.prefix_at(pending.journal_cursor)?;
    journal.validate_prefix(&prefix)?;
    if target.journal.is_empty()
        && (target.script != pending.script || target.pc != pending.next_pc || target.marker != 0)
    {
        return Err("PC-only target is not the retained pretext boundary".into());
    }
    target.resources = resources.to_owned();
    let snapshot = Snapshot {
        format: snapshot_cache::FORMAT,
        target,
        anchor_script: pending.script.clone(),
        anchor_pc: pending.pc,
        anchor_next_pc: pending.next_pc,
        core: (pending.encode)()?,
        host: pending.host.clone(),
        journal: prefix,
        presentation: source_events.state_prefix(pending.events_len)?,
    };
    snapshot_cache::store(root, &snapshot)
}
fn scope_with_journal(
    mut scope: advhd_probe::ProbeScope,
    journal: &Journal,
) -> advhd_probe::ProbeScope {
    scope.timer_input_enabled = journal.timer_input_enabled();
    scope.pna_input_enabled = journal.pna_input_enabled();
    scope.window_effects_enabled = journal.window_effects_enabled();
    scope.parallel_callbacks_enabled = journal.window_effects_enabled();
    scope.parallel_skip_enabled = journal.parallel_skip_enabled();
    scope.phase_checkpoint_enabled = journal.phase_checkpoint_enabled();
    scope.scene_phase_checkpoint_enabled = journal.scene_phase_checkpoint_enabled();
    scope.mixed_scene_phase_checkpoint_enabled = journal.mixed_scene_phase_checkpoint_enabled();
    scope.staged_scene_capture_enabled = journal.staged_scene_capture_enabled();
    scope
}
fn snapshot_resource_identity(
    root: &Path,
    checkpoint_root: &Path,
    events: &QuietEvents,
) -> Result<String, String> {
    let directory = checkpoint_root
        .parent()
        .ok_or("checkpoint directory has no parent")?
        .join("resource-fingerprints");
    let (identity, status) =
        crate::resource_cache::load_or_compute_private(root, &directory, || {
            resource_fingerprint(root, |percent| {
                events.send((format!("Y\t{percent}"), None)).map_err(|_| {
                    std::io::Error::new(
                        std::io::ErrorKind::Interrupted,
                        "snapshot resource verification canceled",
                    )
                })
            })
        })
        .map_err(|e| e.to_string())?;
    if let crate::resource_cache::CacheStatus::Miss {
        read_error: Some(error),
        ..
    } = status
    {
        native_progress(&format!(
            "snapshot resource identity cache rebuilt: {error}"
        ));
    }
    Ok(identity)
}

enum Input {
    Advance(u64),
    SavePhase { id: u64, slot: i32, epoch: u64 },
    AnimationAdvance(u64),
    Choice(usize, u16),
    Foreground(bool),
    Movie(Result<Option<advhd_probe::Frame>, String>),
    Cancel,
    CacheSnapshot(Target),
}
struct Session {
    id: u64,
    parallel_skip: Arc<AtomicBool>,
    canceled: Arc<AtomicBool>,
    input: Sender<Input>,
    events: Receiver<(String, Option<advhd_probe::Frame>)>,
    status_events: mpsc::SyncSender<(String, Option<advhd_probe::Frame>)>,
    frame: Option<advhd_probe::Frame>,
}
static NEXT_SESSION_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_PHASE_EPOCH: AtomicU64 = AtomicU64::new(1);
static EFFECT_SPEED: AtomicU8 = AtomicU8::new(0);
static CLICK_VOICE: AtomicBool = AtomicBool::new(false);
static SESSION: OnceLock<Mutex<Option<Session>>> = OnceLock::new();
fn session() -> &'static Mutex<Option<Session>> {
    SESSION.get_or_init(|| Mutex::new(None))
}

// These fields mirror the JNI startup contract, including the private checkpoint directory.
#[allow(clippy::too_many_arguments)]
fn start(
    root: String,
    restore_script: String,
    restore_to: jint,
    restore_marker: jint,
    choices: String,
    initially_foreground: bool,
    journal: String,
    checkpoint_root: String,
    entry: advhd_probe::StoryEntry,
    expected_resources: String,
    record_id: String,
    restore_started: Instant,
) -> Result<u64, String> {
    if restore_to < 0 || restore_marker < 0 {
        return Err("Negative checkpoint PC or marker ordinal".into());
    }
    let original_target = Target {
        entry: entry.encode(),
        resources: String::new(),
        script: restore_script.clone(),
        pc: restore_to as usize,
        marker: restore_marker as u32,
        choices: choices.clone(),
        journal: journal.clone(),
        record_id,
    };
    let journal_started = Instant::now();
    let replay_choices = parse_replay_choices(&choices)?;
    let journal = Journal::new_session(&journal, restore_to > 0)?;
    journal.validate_restore_target(&restore_script, restore_to as usize, restore_marker as u32)?;
    let restore_anchor = if journal.restoring() {
        journal.restore_anchor_location(&restore_script)?
    } else if restore_to > 0 && restore_marker == 0 {
        Some((restore_script.clone(), restore_to as usize))
    } else {
        None
    };
    restore_profile(
        restore_started,
        "journal_validate",
        &format!("duration_us={}", journal_started.elapsed().as_micros()),
    );
    entry.validate()?;
    let entry_token = entry.encode();
    let gallery_entry = entry != advhd_probe::StoryEntry::Opening;
    let mut current = session().lock().map_err(|e| e.to_string())?;
    if current.is_some() {
        return Err("Session already running; close this activity before restarting".into());
    }
    for name in [
        "AdvHD.cmv",
        "Chip1.arc",
        "Chip2.arc",
        "Chip3.arc",
        "Chip4.arc",
        "Chip7.arc",
        "Rio.arc",
        "Bgm.arc",
        "Se.arc",
        "Voice.arc",
    ] {
        if !Path::new(&root).join(name).is_file() {
            return Err(format!("Missing {name} in {root}"));
        }
    }
    let (tx, input) = mpsc::channel();
    // Backpressure keeps full-resolution frames bounded if UI polling falls behind.
    let (events, rx) = mpsc::sync_channel(4);
    let status_events = events.clone();
    let id = NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed);
    let parallel_skip = Arc::new(AtomicBool::new(false));
    let worker_parallel_skip = Arc::clone(&parallel_skip);
    let canceled = Arc::new(AtomicBool::new(false));
    let worker_canceled = Arc::clone(&canceled);
    let spawn_started = Instant::now();
    restore_profile(restore_started, "worker_spawn", &format!("session={id}"));
    std::thread::spawn(move || {
        restore_profile(
            restore_started,
            "worker_started",
            &format!(
                "session={id} dispatch_us={}",
                spawn_started.elapsed().as_micros()
            ),
        );
        let first_target_text_sent = Cell::new(false);
        // Assertions belong to the shared regression probe. Catch only at this
        // development worker boundary, and expose failures to the UI explicitly.
        // Android restores via script replay and does not retain decoded scenes in history.
        let has_movie = Path::new(&root).join("OP.cmv").is_file();
        let mut scope = advhd_probe::ProbeScope {
            retain_history_checkpoints: false,
            delegate_audio_playback: true,
            timer_input_enabled: journal.timer_input_enabled(),
            pna_input_enabled: journal.pna_input_enabled(),
            window_effects_enabled: journal.window_effects_enabled(),
            parallel_callbacks_enabled: journal.window_effects_enabled(),
            parallel_skip_enabled: journal.parallel_skip_enabled(),
            phase_checkpoint_enabled: journal.phase_checkpoint_enabled(),
            scene_phase_checkpoint_enabled: journal.scene_phase_checkpoint_enabled(),
            mixed_scene_phase_checkpoint_enabled: journal.mixed_scene_phase_checkpoint_enabled(),
            staged_scene_capture_enabled: journal.staged_scene_capture_enabled(),
            follow_script_transfers: has_movie,
            transferred_text_limit: None,
            extended_stop: if has_movie { 0x35b36 } else { 0x359d1 },
            ..advhd_probe::ProbeScope::through_composited_transitions()
        };
        let end_pc = Cell::new(scope.extended_stop);
        let foreground = Cell::new(initially_foreground);
        let journal = RefCell::new(journal);
        let journal_restore = Cell::new(journal.borrow().restoring());
        let events = QuietEvents {
            inner: events,
            quiet: Cell::new(journal_restore.get()),
            base_host_state: RefCell::new(crate::host_state::HostState::default()),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        let window_command = RefCell::new(None::<String>);
        let last_text = RefCell::new(None::<String>);
        let replay_history_page = RefCell::new(None::<String>);
        let current_speaker = RefCell::new(String::new());
        let replaying = Cell::new(restore_to > 0 && !journal_restore.get());
        let replay_choices = RefCell::new(replay_choices);
        let consumed_choices = RefCell::new(Vec::<(String, usize, u16)>::new());
        let deferred_advance = Cell::new(None);
        let deferred_animation_advance = Cell::new(None);
        let parallel_text_id = Cell::new(None);
        let parallel_checkpoint_id = Cell::new(None);
        let phase_checkpoint_id = Cell::new(None);
        let phase_root = RefCell::new(None::<(String, usize, u64)>);
        let animation_phase_root = RefCell::new(None::<(String, usize, u64)>);
        let last_animation = RefCell::new(None::<String>);
        let text_phase_frame = RefCell::new(None::<advhd_probe::Frame>);
        let phase_ordinal = Cell::new(0u64);
        let phase_epoch = Cell::new(0u64);
        let phase_requests = RefCell::new(Vec::<(u64, i32, u64)>::new());
        let idle_text_id = Cell::new(None);
        let pacing = FramePacing::default();
        let send_motion = |pc, frame, started: Instant, logical_ms: Option<u64>| {
            let elapsed = started.elapsed();
            let timing = logical_ms
                .map(|value| format!("\t{value}"))
                .unwrap_or_default();
            let sent = events
                .send((
                    format!("M\t{pc}\t{}{timing}", elapsed.as_micros()),
                    Some(frame),
                ))
                .is_ok();
            // Include time blocked by the UI queue, not just composition.
            pacing.account_work(started.elapsed());
            sent
        };
        let journal_steps = Cell::new(0u64);
        let restored_pages = Cell::new(0u64);
        let fingerprinted = Cell::new(false);
        let resource_identity = RefCell::new(String::new());
        let snapshot_root = Path::new(&checkpoint_root)
            .parent()
            .expect("checkpoint parent")
            .join("engine-snapshots");
        let latest_anchor = RefCell::new(None::<PendingSnapshot>);
        native_progress("worker entered");
        let ensure_fingerprint = || {
            if !fingerprinted.get() {
                native_progress("fingerprint start at first callback registration");
                let fingerprint_started = Instant::now();
                let receiver_closed = Cell::new(false);
                let result = crate::resource_cache::load_or_compute_private(
                    Path::new(&root),
                    &Path::new(&checkpoint_root)
                        .parent()
                        .expect("checkpoint directory has parent")
                        .join("resource-fingerprints"),
                    || {
                        resource_fingerprint(Path::new(&root), |percent| {
                            events.send((format!("Y\t{percent}"), None)).map_err(|_| {
                                receiver_closed.set(true);
                                std::io::Error::new(
                                std::io::ErrorKind::Interrupted,
                                "checkpoint resource fingerprint canceled: event receiver closed",
                            )
                            })
                        })
                    },
                );
                if receiver_closed.get() {
                    return false;
                }
                let (fingerprint, cache_status) = result.expect("checkpoint resource fingerprint");
                let cached = matches!(cache_status, crate::resource_cache::CacheStatus::Hit { .. });
                if let crate::resource_cache::CacheStatus::Hit {
                    write_error: Some(ref error),
                } = cache_status
                {
                    native_progress(&format!(
                        "resource fingerprint cache migration write failed: {error}"
                    ));
                }
                if let crate::resource_cache::CacheStatus::Miss {
                    read_error,
                    write_error,
                } = cache_status
                {
                    if let Some(error) = read_error {
                        native_progress(&format!(
                            "resource fingerprint cache read failed: {error}"
                        ));
                    }
                    if let Some(error) = write_error {
                        native_progress(&format!(
                            "resource fingerprint cache write failed: {error}"
                        ));
                    }
                }
                native_progress(&format!(
                    "fingerprint end elapsed_ms={} cached={cached}",
                    fingerprint_started.elapsed().as_millis()
                ));
                *resource_identity.borrow_mut() = fingerprint.clone();
                journal
                    .borrow_mut()
                    .observe(&format!("resources:{fingerprint}"));
                if gallery_entry {
                    assert!(
                        expected_resources.is_empty() || expected_resources == fingerprint,
                        "Gallery story checkpoint resources differ from the saved fingerprint"
                    );
                    let _ = events.send((format!("RESOURCE\t{fingerprint}"), None));
                }
                fingerprinted.set(true);
            }
            true
        };
        let mut captured = None;
        let mut masked_transition: Option<(
            advhd_probe::MaskedTransition,
            advhd_probe::Frame,
            advhd_probe::Frame,
            Vec<u8>,
        )> = None;
        let mut captured_transition: Option<(
            advhd_probe::CapturedTransition,
            advhd_probe::Frame,
            advhd_probe::Frame,
        )> = None;
        let input = SnapshotInputs {
            receiver: input,
            cache: |request| {
                if resource_identity.borrow().is_empty() {
                    match snapshot_resource_identity(
                        Path::new(&root),
                        Path::new(&checkpoint_root),
                        &events,
                    ) {
                        Ok(identity) => *resource_identity.borrow_mut() = identity,
                        Err(error) => {
                            native_progress(&format!("CACHE_ERROR resource={error}"));
                            return;
                        }
                    }
                }
                let result = write_snapshot_request(
                    &snapshot_root,
                    &entry_token,
                    &resource_identity.borrow(),
                    &latest_anchor.borrow(),
                    &journal.borrow(),
                    &events,
                    request,
                );
                let event = match result {
                    Ok(key) => format!("CACHE_READY\t{key}"),
                    Err(error) => format!("CACHE_ERROR\t{error}"),
                };
                native_progress(&event);
                let _ = events.send((event, None));
            },
        };
        let original_cache_written = Cell::new(false);
        let cache_original_target = || {
            if !original_target.record_id.is_empty() && !original_cache_written.replace(true) {
                (input.cache)(original_target.clone());
            }
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut resumed = None;
            if restore_to > 0 && !original_target.record_id.is_empty() {
                let fingerprint_started = Instant::now();
                let fingerprint = snapshot_resource_identity(
                    Path::new(&root),
                    Path::new(&checkpoint_root),
                    &events,
                );
                restore_profile(
                    restore_started,
                    "resource_fingerprint",
                    &format!(
                        "duration_us={} ok={}",
                        fingerprint_started.elapsed().as_micros(),
                        fingerprint.is_ok()
                    ),
                );
                match fingerprint.and_then(|fingerprint| {
                    *resource_identity.borrow_mut() = fingerprint.clone();
                    let mut target = original_target.clone();
                    if gallery_entry
                        && !expected_resources.is_empty()
                        && expected_resources != fingerprint
                    {
                        return Err(
                            "snapshot resources differ from saved gallery fingerprint".into()
                        );
                    }
                    target.resources = fingerprint;
                    snapshot_cache::load_profiled(
                        &snapshot_root,
                        &target,
                        |stage, duration_us, bytes| {
                            restore_profile(
                                restore_started,
                                stage,
                                &format!("duration_us={duration_us} bytes={bytes}"),
                            );
                        },
                    )
                }) {
                    Ok(Some(mut snapshot)) => {
                        let candidate_started = Instant::now();
                        let mut candidate =
                            Journal::new_session(&original_target.journal, restore_to > 0)
                                .expect("validated target journal");
                        restore_profile(
                            restore_started,
                            "journal_candidate",
                            &format!("duration_us={}", candidate_started.elapsed().as_micros()),
                        );
                        let prefix_started = Instant::now();
                        let prefix_result =
                            candidate.resume_prefix(std::mem::take(&mut snapshot.journal));
                        restore_profile(
                            restore_started,
                            "journal_prefix",
                            &format!(
                                "duration_us={} ok={}",
                                prefix_started.elapsed().as_micros(),
                                prefix_result.is_ok()
                            ),
                        );
                        let validate_started = Instant::now();
                        let validated = prefix_result
                            .and_then(|_| {
                                validate_snapshot_choices(
                                    &original_target,
                                    &snapshot.host.consumed_choices,
                                )
                            })
                            .and_then(|_| {
                                advhd_probe::validate_scene_snapshot(
                                    scope_with_journal(scope, &candidate),
                                    &entry,
                                    &snapshot.core,
                                )
                            });
                        restore_profile(
                            restore_started,
                            "snapshot_validate",
                            &format!(
                                "duration_us={} core_bytes={} ok={}",
                                validate_started.elapsed().as_micros(),
                                snapshot.core.len(),
                                validated.is_ok()
                            ),
                        );
                        match validated {
                            Ok(()) => {
                                scope = scope_with_journal(scope, &candidate);
                                *journal.borrow_mut() = candidate;
                                // The target already has a validated, complete sidecar.
                                // Do not block the newly restored worker rewriting it.
                                original_cache_written.set(true);
                                resumed = Some(snapshot);
                            }
                            Err(error) => {
                                native_progress(&format!("SNAPSHOT_REBUILD validation={error}"));
                                let _ = events
                                    .send((format!("CACHE_ERROR\tvalidation: {error}"), None));
                                *journal.borrow_mut() =
                                    Journal::new_session(&original_target.journal, restore_to > 0)
                                        .expect("validated target journal");
                            }
                        }
                    }
                    Ok(None) => {
                        native_progress("SNAPSHOT_MISS");
                        let _ = events.send(("SNAPSHOT_MISS".into(), None));
                    }
                    Err(error) => {
                        native_progress(&format!("SNAPSHOT_REBUILD cache={error}"));
                        let _ = events.send((format!("CACHE_ERROR\tread: {error}"), None));
                    }
                }
            }
            if let Some(snapshot) = &mut resumed {
                let host_started = Instant::now();
                let host = &snapshot.host;
                *window_command.borrow_mut() = host.window.clone();
                *last_text.borrow_mut() = host.last_text.clone();
                *replay_history_page.borrow_mut() = host.history_page.clone();
                *current_speaker.borrow_mut() = host.speaker.clone();
                parallel_text_id.set(host.parallel_text);
                parallel_checkpoint_id.set(host.parallel_checkpoint);
                phase_checkpoint_id.set(host.phase_checkpoint);
                *phase_root.borrow_mut() = host.phase_root.clone();
                *animation_phase_root.borrow_mut() = host.animation_root.clone();
                *last_animation.borrow_mut() = host.last_animation.clone();
                *text_phase_frame.borrow_mut() = host.text_phase_frame.clone();
                phase_ordinal.set(host.phase_ordinal);
                phase_epoch.set(NEXT_PHASE_EPOCH.fetch_add(1, Ordering::Relaxed));
                idle_text_id.set(host.idle_text);
                captured = host.captured.clone();
                masked_transition = host.masked.clone();
                captured_transition = host.transition.clone();
                fingerprinted.set(host.fingerprinted);
                *consumed_choices.borrow_mut() = host.consumed_choices.clone();
                if replaying.get() {
                    for _ in &host.consumed_choices {
                        replay_choices.borrow_mut().pop_front();
                    }
                }
                restore_profile(
                    restore_started,
                    "host_restore",
                    &format!("duration_us={}", host_started.elapsed().as_micros()),
                );
                let state = std::mem::take(&mut snapshot.presentation);
                let history_count = state.history.len();
                let sound_count = state.sounds.len();
                restore_profile(
                    restore_started,
                    "host_state_begin",
                    &format!(
                        "history={} sounds={} loops={} voices={} gallery={}",
                        history_count,
                        sound_count,
                        state.loop_ordinals.len(),
                        state.voice_ordinals.len(),
                        state.gallery.len()
                    ),
                );
                let install_started = Instant::now();
                if events.restore_host_state(state).is_err() {
                    return false;
                }
                restore_profile(
                    restore_started,
                    "host_state_sent",
                    &format!(
                        "duration_us={} history={} sounds={}",
                        install_started.elapsed().as_micros(),
                        history_count,
                        sound_count
                    ),
                );
                let hit = format!(
                    "SNAPSHOT_HIT\t{}\t{}\t{}",
                    snapshot.anchor_script, snapshot.anchor_pc, snapshot.anchor_next_pc
                );
                native_progress(&hit);
                if events.send((hit, None)).is_err() {
                    return false;
                }
            }
            if gallery_entry && resumed.is_none() {
                journal
                    .borrow_mut()
                    .observe(&format!("entry:{entry_token}"));
                if !ensure_fingerprint() {
                    return false;
                }
            }
            native_progress(&format!(
                "probe enter journal_restore={}",
                journal_restore.get()
            ));
            restore_profile(
                restore_started,
                "probe_enter",
                &format!(
                    "snapshot={} journal_restore={}",
                    resumed.is_some(),
                    journal_restore.get()
                ),
            );
            let completed = advhd_probe::run_scene_probe_with_state(
                &advhd_probe::OpeningFiles::sample_directory(Path::new(&root)),
                scope,
                &entry,
                resumed.as_ref().map(|snapshot| snapshot.core.as_slice()),
                |text, wait, can_continue, render| {
                    phase_epoch.set(NEXT_PHASE_EPOCH.fetch_add(1, Ordering::Relaxed));
                    let phase_frame = text_phase_frame.borrow_mut().take();
                    *animation_phase_root.borrow_mut() = None;
                    for (_, slot, epoch) in phase_requests.borrow_mut().drain(..) {
                        let _ = events.send((format!("PX\t{slot}\t{epoch}"), None));
                    }
                    let script =
                        String::from_utf16(&text.script).expect("validated script identity");
                    let restored_pc_target = replaying.get()
                        && restore_marker == 0
                        && wait.next_pc == restore_to as usize
                        && script == restore_script;
                    if restored_pc_target {
                        assert!(replay_choices.borrow().is_empty(), "unused saved choices");
                        replaying.set(false);
                        pacing.reset();
                    }
                    journal
                        .borrow_mut()
                        .observe(&format!("T:{script}:{}:{}", wait.next_pc, wait.id));
                    if parallel_checkpoint_id.get() == Some(wait.id) {
                        *phase_root.borrow_mut() = Some((script.clone(), wait.next_pc, wait.id));
                        phase_ordinal.set(0);
                    } else {
                        *phase_root.borrow_mut() = None;
                    }
                    let target = journal.borrow().at_target();
                    if replaying.get() || (journal_restore.get() && !target) {
                        let pages = restored_pages.get() + 1;
                        restored_pages.set(pages);
                        if pages.is_multiple_of(100)
                            && events.send((format!("RP\t{pages}"), None)).is_err()
                        {
                            return false;
                        }
                    }
                    native_progress(&format!(
                        "text script={script} pc={} id={} journal_restore={} target={target}",
                        wait.next_pc,
                        wait.id,
                        journal_restore.get()
                    ));
                    if restore_to > 0
                        && (target || restored_pc_target)
                        && !first_target_text_sent.get()
                    {
                        restore_profile(
                            restore_started,
                            "target_reached",
                            &format!("script={script} pc={} id={}", wait.next_pc, wait.id),
                        );
                    }
                    if (target || restored_pc_target)
                        && events
                            .publish_restore_boundary(window_command.borrow().as_deref())
                            .is_err()
                    {
                        return false;
                    }
                    let parallel_text = parallel_text_id.get() == Some(wait.id);
                    let body = String::from_utf16(&text.markup.text).expect("validated text");
                    let spans = text
                        .markup
                        .x_spans
                        .iter()
                        .map(|span| {
                            format!(
                                "{}:{}:{}:{}",
                                span.range.start,
                                span.range.end,
                                span.logical_font_height(),
                                span.font_weight()
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(";");
                    let text_event = format!(
                        "T\t{}\t{}\t{}\t{script}\t{parallel_text}\t{spans}\t{body}",
                        wait.id, wait.next_pc, can_continue
                    );
                    if replaying.get() {
                        // PC-only saves already prescribe advancing every prior text
                        // boundary. Keep that decision in the worker instead of an
                        // Android T -> nativeAdvance round trip for every old page.
                        assert!(
                            can_continue,
                            "saved location is beyond the supported story boundary"
                        );
                        let speaker = current_speaker.borrow();
                        let history = if speaker.is_empty() {
                            body.clone()
                        } else {
                            format!("{speaker}\n{body}")
                        };
                        if events.send((format!("H\t{history}"), None)).is_err() {
                            return false;
                        }
                        if idle_text_id.get() == Some(wait.id) {
                            return true;
                        }
                        loop {
                            let command = if foreground.get() {
                                match input.try_recv() {
                                    Ok(command) => command,
                                    Err(TryRecvError::Empty) => break,
                                    Err(TryRecvError::Disconnected) => return false,
                                }
                            } else {
                                match input.recv() {
                                    Ok(command) => command,
                                    Err(_) => return false,
                                }
                            };
                            match command {
                                Input::Foreground(value) => foreground.set(value),
                                Input::Cancel => return false,
                                Input::SavePhase { slot, epoch, .. } => {
                                    let _ = events.send((format!("PX\t{slot}\t{epoch}"), None));
                                }
                                _ => {}
                            }
                        }
                        journal
                            .borrow_mut()
                            .exchange(&format!("a:{}", wait.id), "true");
                        return !worker_canceled.load(Ordering::Relaxed);
                    }
                    if journal_restore.get() {
                        if let Some(previous) = replay_history_page.borrow_mut().take() {
                            let _ = events.send((format!("H\t{previous}"), None));
                        }
                        if !target {
                            let speaker = current_speaker.borrow();
                            *replay_history_page.borrow_mut() = Some(if speaker.is_empty() {
                                body.clone()
                            } else {
                                format!("{speaker}\n{body}")
                            });
                        }
                    }
                    *last_text.borrow_mut() = Some(text_event.clone());
                    let profile_target = restore_to > 0
                        && (target || restored_pc_target)
                        && !first_target_text_sent.get();
                    let text_send_started = Instant::now();
                    if profile_target {
                        restore_profile(
                            restore_started,
                            "target_text_begin",
                            &format!("script={script} pc={} id={}", wait.next_pc, wait.id),
                        );
                    }
                    let presentation_frame = if replaying.get() {
                        None
                    } else {
                        phase_frame.or_else(|| events.presentation_frame(render))
                    };
                    let has_frame = presentation_frame.is_some();
                    if profile_target {
                        restore_profile(
                            restore_started,
                            "target_frame_ready",
                            &format!(
                                "render_us={} has_frame={has_frame}",
                                text_send_started.elapsed().as_micros()
                            ),
                        );
                    }
                    if events.send((text_event, presentation_frame)).is_err() {
                        return false;
                    }
                    if profile_target {
                        first_target_text_sent.set(true);
                        restore_profile(
                            restore_started,
                            "target_text_sent",
                            &format!(
                                "duration_us={} has_frame={has_frame} script={script} pc={} id={}",
                                text_send_started.elapsed().as_micros(),
                                wait.next_pc,
                                wait.id
                            ),
                        );
                    }
                    if fingerprinted.get()
                        && ((!journal_restore.get() && !replaying.get()) || target)
                    {
                        send_snapshot(&events, &journal.borrow(), "T");
                        if parallel_checkpoint_id.get() == Some(wait.id)
                            && journal.borrow().window_effects_enabled()
                            && journal.borrow().available()
                        {
                            let _ = events.send((
                                phase_capability_event(
                                    wait.id,
                                    journal.borrow().phase_checkpoint_enabled(),
                                    phase_epoch.get(),
                                ),
                                None,
                            ));
                        }
                    }
                    if target {
                        journal.borrow_mut().finish_restore();
                        journal_restore.set(false);
                        cache_original_target();
                        pacing.reset();
                        let _ = events.send(("O".into(), None));
                    }
                    if restore_to > 0
                        && !original_target.record_id.is_empty()
                        && script == restore_script
                        && wait.next_pc == restore_to as usize
                        && !journal_restore.get()
                        && !replaying.get()
                    {
                        cache_original_target();
                    }
                    if !can_continue {
                        end_pc.set(wait.next_pc);
                        return false;
                    }
                    if idle_text_id.get() == Some(wait.id) {
                        return true;
                    }
                    if journal_restore.get() {
                        assert_eq!(
                            journal.borrow_mut().exchange(&format!("a:{}", wait.id), ""),
                            "true"
                        );
                        return true;
                    }
                    pacing.reset();
                    loop {
                        match input.recv() {
                            Ok(Input::Advance(id)) if foreground.get() && id == wait.id => {
                                journal
                                    .borrow_mut()
                                    .exchange(&format!("a:{}", wait.id), "true");
                                return true;
                            }
                            Ok(
                                Input::Advance(_)
                                | Input::AnimationAdvance(_)
                                | Input::Choice(..)
                                | Input::Movie(_)
                                | Input::CacheSnapshot(_),
                            ) => continue,
                            Ok(Input::SavePhase { slot, epoch, .. }) => {
                                let _ = events.send((format!("PX\t{slot}\t{epoch}"), None));
                            }
                            Ok(Input::Foreground(value)) => foreground.set(value),
                            Ok(Input::Cancel) | Err(_) => return false,
                        }
                    }
                },
                |bgm| {
                    let event = match bgm {
                        advhd_probe::AudioEvent::Play(track) => audio_play_event(track),
                        advhd_probe::AudioEvent::Stop { slot, fade_ticks } => {
                            format!("F\t{slot}\t{fade_ticks}")
                        }
                        advhd_probe::AudioEvent::Volume {
                            slot,
                            base_volume,
                            fade_ticks,
                        } => format!("AV\t{slot}\t{base_volume}\t{fade_ticks}"),
                        advhd_probe::AudioEvent::ArchivedText { text } => format!("H\t{text}"),
                        advhd_probe::AudioEvent::Speaker { name } => {
                            *current_speaker.borrow_mut() = name.clone();
                            format!("N\t{name}")
                        }
                        advhd_probe::AudioEvent::Pan {
                            slot,
                            value,
                            associated,
                        } => format!("P\t{slot}\t{value}\t{}", u8::from(associated)),
                    };
                    let started = Instant::now();
                    let _ = events.send((event, None));
                    if !replaying.get() {
                        pacing.account_work(started.elapsed());
                    }
                },
                |update| {
                    if let advhd_probe::SceneUpdate::SnapshotOpportunity {
                        script,
                        next_pc,
                        capture,
                        ..
                    } = update
                    {
                        if !snapshot_cache::capture_location_matches(
                            replaying.get() || journal_restore.get(),
                            restore_anchor.as_ref(),
                            script,
                            next_pc,
                        ) {
                            *capture = false;
                            return true;
                        }
                        // In-flight user input is outside the retained deterministic boundary.
                        *capture = phase_requests.borrow().is_empty()
                            && deferred_advance.get().is_none()
                            && deferred_animation_advance.get().is_none()
                            && journal.borrow().available();
                        if !*capture {
                            native_progress(
                                "SNAPSHOT_UNAVAILABLE pending input/request or unavailable journal",
                            );
                        }
                        return true;
                    }
                    if let advhd_probe::SceneUpdate::SnapshotBoundary {
                        script,
                        pc,
                        next_pc,
                        encode,
                    } = update
                    {
                        native_progress(&format!(
                            "SNAPSHOT_ANCHOR script={script} pc={pc} next={next_pc}"
                        ));
                        *latest_anchor.borrow_mut() = Some(PendingSnapshot {
                            script: script.to_owned(),
                            pc,
                            next_pc,
                            encode,
                            events_len: events.state_cursor(),
                            journal_cursor: journal.borrow().cursor(),
                            host: HostAnchor {
                                window: window_command.borrow().clone(),
                                last_text: last_text.borrow().clone(),
                                history_page: replay_history_page.borrow().clone(),
                                speaker: current_speaker.borrow().clone(),
                                parallel_text: parallel_text_id.get(),
                                parallel_checkpoint: parallel_checkpoint_id.get(),
                                phase_checkpoint: phase_checkpoint_id.get(),
                                phase_root: phase_root.borrow().clone(),
                                animation_root: animation_phase_root.borrow().clone(),
                                last_animation: last_animation.borrow().clone(),
                                text_phase_frame: text_phase_frame.borrow().clone(),
                                phase_ordinal: phase_ordinal.get(),
                                idle_text: idle_text_id.get(),
                                captured: captured.clone(),
                                masked: masked_transition.clone(),
                                transition: captured_transition.clone(),
                                consumed_choices: consumed_choices.borrow().clone(),
                                fingerprinted: fingerprinted.get(),
                            },
                        });
                        return true;
                    }
                    if matches!(update, advhd_probe::SceneUpdate::PollCancellation) {
                        return !worker_canceled.load(Ordering::Relaxed);
                    }
                    if let advhd_probe::SceneUpdate::UnstartedCapturedTransition { pc } = update {
                        if journal.borrow_mut().replay_unstarted_capture(pc) == Some(false) {
                            captured
                                .take()
                                .expect("legacy transition observation requires capture");
                        }
                        return true;
                    }
                    if let advhd_probe::SceneUpdate::ParallelSkip(value) = update {
                        *value = journal
                            .borrow_mut()
                            .exchange_parallel_skip(worker_parallel_skip.load(Ordering::Relaxed));
                        return !*value || ensure_fingerprint();
                    }
                    if let advhd_probe::SceneUpdate::TransitionCanceled { pc } = update {
                        journal.borrow_mut().observe_transition_canceled(pc);
                        captured = None;
                        captured_transition = None;
                        masked_transition = None;
                        text_phase_frame.borrow_mut().take();
                        return events.quiet.get() || events.send(("VCANCEL".into(), None)).is_ok();
                    }
                    if let advhd_probe::SceneUpdate::WindowOpacity {
                        alphas,
                        open,
                        active,
                        close_name,
                    } = &update
                    {
                        *window_command.borrow_mut() = Some(format!(
                            "WF\t{open}\t{active}\t{close_name}\t{}",
                            alphas
                                .iter()
                                .map(|a| a.to_string())
                                .collect::<Vec<_>>()
                                .join("\t")
                        ));
                    }
                    if let advhd_probe::SceneUpdate::TextPhaseTransition {
                        transition,
                        render,
                        finish_render,
                    } = &update
                    {
                        *text_phase_frame.borrow_mut() = if transition.is_none()
                            && finish_render.is_none()
                        {
                            None
                        } else {
                            Some(compose_and_finish_frame(
                                || match transition {
                                    None => render(),
                                    Some(advhd_probe::ScenePhaseTransition::Captured {
                                        progress,
                                    }) => {
                                        let (effect, previous, _) = captured_transition
                                            .as_ref()
                                            .expect("text phase requires captured transition");
                                        previous.compose_transition(&render(), *effect, *progress)
                                    }
                                    Some(advhd_probe::ScenePhaseTransition::Masked {
                                        progress,
                                    }) => {
                                        let (effect, previous, _, mask) = masked_transition
                                            .as_ref()
                                            .expect("text phase requires masked transition");
                                        previous.compose_masked_transition(
                                            &render(),
                                            mask,
                                            *effect,
                                            *progress,
                                        )
                                    }
                                },
                                *finish_render,
                            ))
                        };
                        return true;
                    }
                    if let advhd_probe::SceneUpdate::PhaseCheckpointEnd { id } = &update {
                        return end_text_phase_checkpoint(
                            *id,
                            &phase_root,
                            &phase_checkpoint_id,
                            &parallel_checkpoint_id,
                            &phase_requests,
                            &events,
                        );
                    }
                    let phase = match &update {
                        advhd_probe::SceneUpdate::ParallelPhase {
                            id,
                            can_checkpoint,
                            transition,
                            render,
                            finish_render,
                        } => Some((
                            *id,
                            *can_checkpoint,
                            *transition,
                            *render,
                            *finish_render,
                            false,
                            false,
                        )),
                        advhd_probe::SceneUpdate::AnimationPhase {
                            id,
                            can_checkpoint,
                            transition,
                            render,
                            finish_render,
                            scene_effect_history,
                        } => Some((
                            *id,
                            *can_checkpoint,
                            *transition,
                            *render,
                            *finish_render,
                            *scene_effect_history,
                            true,
                        )),
                        _ => None,
                    };
                    if let Some((
                        id,
                        can_checkpoint,
                        transition,
                        render,
                        finish_render,
                        scene_effect_history,
                        animation,
                    )) = phase
                    {
                        if animation {
                            journal
                                .borrow_mut()
                                .mark_mixed_animation(scene_effect_history);
                        }
                        let epoch = phase_epoch.get();
                        let ordinal = phase_ordinal.get() + 1;
                        phase_ordinal.set(ordinal);
                        let root = if animation {
                            animation_phase_root.borrow()
                        } else {
                            phase_root.borrow()
                        };
                        let (script, pc, root_id) =
                            root.as_ref().expect("phase requires a published root wait");
                        assert_eq!(id, *root_id);
                        if !journal_restore.get() && !replaying.get() {
                            loop {
                                match input.try_recv() {
                                    Ok(Input::SavePhase { id, slot, epoch }) => {
                                        phase_requests.borrow_mut().push((id, slot, epoch))
                                    }
                                    Ok(Input::Advance(id)) => deferred_advance.set(Some(id)),
                                    Ok(Input::AnimationAdvance(id)) => {
                                        deferred_animation_advance.set(Some(id))
                                    }
                                    Ok(Input::Foreground(value)) => {
                                        foreground.set(value);
                                        if !value {
                                            pacing.reset();
                                        }
                                    }
                                    Ok(
                                        Input::Movie(_)
                                        | Input::Choice(..)
                                        | Input::CacheSnapshot(_),
                                    ) => {}
                                    Ok(Input::Cancel) | Err(TryRecvError::Disconnected) => {
                                        return false
                                    }
                                    Err(TryRecvError::Empty) => break,
                                }
                            }
                        }
                        let mut slots = Vec::new();
                        for (request_id, slot, request_epoch) in
                            phase_requests.borrow_mut().drain(..)
                        {
                            if request_id == id
                                && request_epoch == epoch
                                && can_checkpoint
                                && phase_checkpoint_id.get() == Some(id)
                                && journal.borrow().available()
                            {
                                slots.push(slot);
                            } else {
                                if !can_checkpoint {
                                    native_progress(&format!(
                                        "phase save rejected script={script} pc={pc} wait_id={id} ordinal={ordinal} reason=unsupported scene-shake/transition combination for this journal version"
                                    ));
                                }
                                let _ = events.send((format!("PX\t{slot}\t{request_epoch}"), None));
                            }
                        }
                        let save = if animation {
                            journal.borrow_mut().exchange_animation_phase_save(
                                script,
                                *pc,
                                id,
                                ordinal,
                                !slots.is_empty(),
                            )
                        } else {
                            journal.borrow_mut().exchange_phase_save(
                                script,
                                *pc,
                                id,
                                ordinal,
                                !slots.is_empty(),
                            )
                        };
                        if !save {
                            return true;
                        }
                        assert!(
                            can_checkpoint,
                            "checkpoint phase presentation is unsupported"
                        );
                        let Some(snapshot) = journal.borrow().snapshot() else {
                            for slot in slots {
                                let _ = events.send((format!("PX\t{slot}\t{epoch}"), None));
                            }
                            let _ =
                                events.send((journal.borrow().unavailable_snapshot_event(), None));
                            return true;
                        };
                        let target = journal.borrow().at_target();
                        if journal_restore.get() && !target {
                            return true;
                        }
                        if (target)
                            && events
                                .publish_restore_boundary(window_command.borrow().as_deref())
                                .is_err()
                        {
                            return false;
                        }
                        let target_frame = render();
                        let frame = compose_and_finish_frame(
                            || match transition {
                                None => target_frame,
                                Some(advhd_probe::ScenePhaseTransition::Captured { progress }) => {
                                    let (effect, previous, _) = captured_transition
                                        .as_ref()
                                        .expect("phase requires captured transition");
                                    previous.compose_transition(&target_frame, *effect, progress)
                                }
                                Some(advhd_probe::ScenePhaseTransition::Masked { progress }) => {
                                    let (effect, previous, _, mask) = masked_transition
                                        .as_ref()
                                        .expect("phase requires masked transition");
                                    previous.compose_masked_transition(
                                        &target_frame,
                                        mask,
                                        *effect,
                                        progress,
                                    )
                                }
                            },
                            finish_render,
                        );
                        if target {
                            let _ = events.send((
                                if animation {
                                    last_animation
                                        .borrow()
                                        .clone()
                                        .expect("phase requires cached Z")
                                } else {
                                    last_text.borrow().clone().expect("phase requires cached T")
                                },
                                Some(frame.clone()),
                            ));
                            slots.push(-1);
                        }
                        for slot in slots {
                            if events
                                .send((
                                    format!("PF\t{id}\t{slot}\t{epoch}\t{snapshot}"),
                                    Some(frame.clone()),
                                ))
                                .is_err()
                            {
                                return false;
                            }
                        }
                        if target {
                            journal.borrow_mut().finish_restore();
                            journal_restore.set(false);
                            cache_original_target();
                            pacing.reset();
                            let _ = events.send(("O".into(), None));
                        }
                        return true;
                    }
                    if let advhd_probe::SceneUpdate::GalleryFlags { flags } = &update {
                        let value = flags
                            .iter()
                            .map(u16::to_string)
                            .collect::<Vec<_>>()
                            .join(",");
                        return events.send((format!("GAL\t{value}"), None)).is_ok();
                    }
                    if matches!(&update, advhd_probe::SceneUpdate::TextPageConsumed) {
                        parallel_checkpoint_id.set(None);
                        phase_checkpoint_id.set(None);
                        *phase_root.borrow_mut() = None;
                        for (_, slot, epoch) in phase_requests.borrow_mut().drain(..) {
                            let _ = events.send((format!("PX\t{slot}\t{epoch}"), None));
                        }
                        // This deterministic text effect has no journal identity.
                        return events.send(("VC".into(), None)).is_ok();
                    }
                    if matches!(&update, advhd_probe::SceneUpdate::AnimationInputAccepted) {
                        // The text a:/p: decision is already in J1/J2. This is a
                        // deterministic VM effect, not a new replay identity.
                        if !ensure_fingerprint() {
                            return false;
                        }
                        journal.borrow_mut().mark_animation_input_accepted();
                        let previous_credit = pacing.reset_for_input();
                        native_progress(&format!(
                            "text-derived animation input accepted previous_credit_us={} journal_restore={}",
                            previous_credit.as_micros(), journal_restore.get()
                        ));
                        return events
                            .send((journal.borrow().unavailable_snapshot_event(), None))
                            .is_ok();
                    }
                    if let advhd_probe::SceneUpdate::TransitionPresentation { pc, presentation } =
                        &update
                    {
                        // Read-only samples between historical presentation boundaries.
                        // Never add identities or skip decisions to old replay journals.
                        if replaying.get()
                            || journal_restore.get()
                            || events.quiet.get()
                            || !pacing.present_idle(false)
                        {
                            return true;
                        }
                        let started = Instant::now();
                        let frame = match presentation {
                            advhd_probe::TransitionPresentation::Masked { progress } => {
                                let (effect, previous, next, mask) = masked_transition
                                    .as_ref()
                                    .expect("masked transition started");
                                previous.compose_masked_transition(next, mask, *effect, *progress)
                            }
                            advhd_probe::TransitionPresentation::Captured { progress } => {
                                let (effect, previous, next) = captured_transition
                                    .as_ref()
                                    .expect("captured transition started");
                                previous.compose_transition(next, *effect, *progress)
                            }
                            advhd_probe::TransitionPresentation::Zoom { render }
                            | advhd_probe::TransitionPresentation::Frame { render } => render(),
                            advhd_probe::TransitionPresentation::MaskedTarget {
                                progress,
                                render,
                            } => {
                                let (effect, previous, _, mask) = masked_transition
                                    .as_ref()
                                    .expect("masked transition started");
                                // The extra target is local. Historical publications
                                // alone update the retained target/capture state.
                                previous.compose_masked_transition(
                                    &render(),
                                    mask,
                                    *effect,
                                    *progress,
                                )
                            }
                            advhd_probe::TransitionPresentation::CapturedTarget {
                                progress,
                                render,
                            } => {
                                let (effect, previous, _) = captured_transition
                                    .as_ref()
                                    .expect("captured transition started");
                                previous.compose_transition(&render(), *effect, *progress)
                            }
                        };
                        return send_motion(*pc, frame, started, None);
                    }
                    let animation_event = matches!(
                        &update,
                        advhd_probe::SceneUpdate::AnimationWait { .. }
                            | advhd_probe::SceneUpdate::PollAnimationWait { .. }
                            | advhd_probe::SceneUpdate::AnimationWaitEnd { .. }
                            | advhd_probe::SceneUpdate::AnimationTick(_)
                            | advhd_probe::SceneUpdate::AnimationMotion { .. }
                    );
                    if animation_event && journal.borrow().legacy() && journal_restore.get() {
                        if let advhd_probe::SceneUpdate::PollAnimationWait { advance, .. } = update
                        {
                            *advance = false;
                        }
                        return true;
                    }
                    journal_steps.set(journal_steps.get() + 1);
                    if journal_restore.get()
                        && (journal_steps.get() <= 8 || journal_steps.get().is_multiple_of(128))
                    {
                        native_progress(&format!(
                            "replay scene_step={} event={}",
                            journal_steps.get(),
                            update_identity(&update)
                        ));
                    }
                    let legacy_animation = animation_event && journal.borrow().legacy();
                    if !legacy_animation {
                        journal.borrow_mut().observe(&update_identity(&update));
                    }
                    let legacy_skip = replaying.get()
                        && !matches!(
                            &update,
                            advhd_probe::SceneUpdate::MoviePrepare { .. }
                                | advhd_probe::SceneUpdate::MoviePlay { .. }
                                | advhd_probe::SceneUpdate::Choice { .. }
                                | advhd_probe::SceneUpdate::AutoSave { .. }
                                | advhd_probe::SceneUpdate::ShortcutRestrictions { .. }
                                | advhd_probe::SceneUpdate::ParallelTextVisible { .. }
                                | advhd_probe::SceneUpdate::PollParallelText { .. }
                                | advhd_probe::SceneUpdate::ClearTextHistory
                                | advhd_probe::SceneUpdate::CheckpointAvailability(_)
                        );
                    let skip: bool = if legacy_animation {
                        false
                    } else {
                        journal
                            .borrow_mut()
                            .exchange("skip", &legacy_skip.to_string())
                            .parse()
                            .expect("invalid journal skip decision")
                    };
                    if skip {
                        if let advhd_probe::SceneUpdate::ClickVoice(value) = &update {
                            journal.borrow_mut().exchange("click", &value.to_string());
                        }
                        return true;
                    }
                    match update {
                        advhd_probe::SceneUpdate::SnapshotOpportunity { .. }
                        | advhd_probe::SceneUpdate::SnapshotBoundary { .. }
                        | advhd_probe::SceneUpdate::ParallelPhase { .. }
                        | advhd_probe::SceneUpdate::AnimationPhase { .. }
                        | advhd_probe::SceneUpdate::PhaseCheckpointEnd { .. }
                        | advhd_probe::SceneUpdate::TextPhaseTransition { .. }
                        | advhd_probe::SceneUpdate::PollCancellation
                        | advhd_probe::SceneUpdate::ParallelSkip(_)
                        | advhd_probe::SceneUpdate::UnstartedCapturedTransition { .. }
                        | advhd_probe::SceneUpdate::TransitionCanceled { .. } => {
                            unreachable!("phase handled before journal event")
                        }
                        advhd_probe::SceneUpdate::TransitionPresentation { .. } => {
                            unreachable!("presentation handled before journal observation")
                        }
                        advhd_probe::SceneUpdate::WindowOpacity { .. } => events
                            .send((window_command.borrow().as_ref().unwrap().clone(), None))
                            .is_ok(),
                        advhd_probe::SceneUpdate::TextPageConsumed => {
                            unreachable!("text effect handled before journal observation")
                        }
                        advhd_probe::SceneUpdate::AnimationInputAccepted => {
                            unreachable!("input effect handled before journal observation")
                        }
                        advhd_probe::SceneUpdate::ClickVoice(value) => {
                            *value = journal
                                .borrow_mut()
                                .exchange("click", &CLICK_VOICE.load(Ordering::Relaxed).to_string())
                                .parse()
                                .expect("invalid journal click decision");
                            true
                        }
                        advhd_probe::SceneUpdate::Capture {
                            render,
                            replace_active_source,
                        } => {
                            let frame = render();
                            store_scene_capture(
                                &frame,
                                replace_active_source,
                                &mut captured,
                                &mut captured_transition,
                                &mut masked_transition,
                            );
                            events.send(("C".into(), Some(frame))).is_ok()
                        }
                        advhd_probe::SceneUpdate::Picture { pc, fade, render } => {
                            let (duration, delay) = fade
                                .map(|fade| (fade.duration_ticks, fade.delay_ticks))
                                .unwrap_or_default();
                            events
                                .send((
                                    format!("V\t{pc}\t{duration}\t{delay}"),
                                    events.presentation_frame(render),
                                ))
                                .is_ok()
                        }
                        advhd_probe::SceneUpdate::IdleMotion { final_frame, .. }
                            if !pacing.present_idle(final_frame) =>
                        {
                            true
                        }
                        advhd_probe::SceneUpdate::MaskedProgress { complete, .. }
                        | advhd_probe::SceneUpdate::CapturedTransitionProgress {
                            complete, ..
                        } if journal.borrow().mixed_scene_phase_checkpoint_enabled()
                            && !pacing.present_idle(complete) =>
                        {
                            // Core clocks, draw RNG and the event's journal entry
                            // already advanced. Only optional host composition/upload
                            // is omitted; complete frames always refresh the target.
                            true
                        }
                        advhd_probe::SceneUpdate::Motion { pc, render }
                        | advhd_probe::SceneUpdate::AnimationMotion { pc, render } => {
                            if events.quiet.get() {
                                advhd_probe::prepare_discarded_frame(render);
                                return true;
                            }
                            let started = Instant::now();
                            let frame = render();
                            send_motion(pc, frame, started, None)
                        }
                        advhd_probe::SceneUpdate::IdleMotion {
                            pc,
                            render,
                            logical_elapsed_ms,
                            ..
                        } => {
                            if events.quiet.get() {
                                advhd_probe::prepare_discarded_frame(render);
                                return true;
                            }
                            let started = Instant::now();
                            let frame = render();
                            send_motion(pc, frame, started, Some(logical_elapsed_ms))
                        }
                        advhd_probe::SceneUpdate::MaskedStart {
                            pc,
                            effect,
                            mask,
                            render,
                        } => {
                            let previous =
                                captured.take().expect("masked transition requires capture");
                            assert_eq!(
                                (mask.width(), mask.height()),
                                (previous.width, previous.height)
                            );
                            let mask_red = mask
                                .rgba()
                                .as_chunks::<4>()
                                .0
                                .iter()
                                .map(|pixel| pixel[0])
                                .collect::<Vec<_>>();
                            let initial = previous.clone();
                            masked_transition = Some((effect, previous, render(), mask_red));
                            events
                                .send((format!("V\t{pc}\t0\t0"), Some(initial)))
                                .is_ok()
                        }
                        advhd_probe::SceneUpdate::MaskedProgress {
                            pc,
                            progress,
                            complete,
                            target,
                            finish_render,
                        } => {
                            let started = Instant::now();
                            if let Some(render) = target {
                                masked_transition
                                    .as_mut()
                                    .expect("masked transition started")
                                    .2 = render();
                            }
                            let frame = compose_and_finish_frame(
                                || {
                                    if complete {
                                        masked_transition
                                            .take()
                                            .expect("masked transition started")
                                            .2
                                    } else {
                                        let (effect, previous, next, mask) = masked_transition
                                            .as_ref()
                                            .expect("masked transition started");
                                        previous.compose_masked_transition(
                                            next, mask, *effect, progress,
                                        )
                                    }
                                },
                                finish_render,
                            );
                            send_motion(pc, frame, started, None)
                        }
                        advhd_probe::SceneUpdate::CapturedTransitionStart {
                            pc,
                            effect,
                            render,
                        } => {
                            let previous = captured.take().expect("transition requires capture");
                            let next = render();
                            let initial = previous.compose_transition(&next, effect, 0.0);
                            captured_transition = Some((effect, previous, next));
                            events
                                .send((format!("V\t{pc}\t0\t0"), Some(initial)))
                                .is_ok()
                        }
                        advhd_probe::SceneUpdate::CapturedTransitionProgress {
                            pc,
                            progress,
                            complete,
                            target,
                            finish_render,
                        } => {
                            let started = Instant::now();
                            if let Some(render) = target {
                                captured_transition
                                    .as_mut()
                                    .expect("captured transition started")
                                    .2 = render();
                            }
                            let frame = compose_and_finish_frame(
                                || {
                                    if complete {
                                        captured_transition
                                            .take()
                                            .expect("captured transition started")
                                            .2
                                    } else {
                                        let (effect, previous, next) = captured_transition
                                            .as_ref()
                                            .expect("captured transition started");
                                        previous.compose_transition(next, *effect, progress)
                                    }
                                },
                                finish_render,
                            );
                            send_motion(pc, frame, started, None)
                        }
                        advhd_probe::SceneUpdate::ParallelTextVisible {
                            id,
                            parallel,
                            root_checkpoint,
                        } => {
                            // A later page's scene can depend on this page's idle
                            // ticks without any animation-interrupting input.
                            journal.borrow_mut().mark_timed_text();
                            let scene_checkpoint = root_checkpoint
                                && journal.borrow().scene_phase_checkpoint_enabled();
                            if scene_checkpoint && !ensure_fingerprint() {
                                return false;
                            }
                            idle_text_id.set(Some(id));
                            parallel_text_id.set(parallel.then_some(id));
                            parallel_checkpoint_id.set(root_checkpoint.then_some(id));
                            phase_checkpoint_id.set(
                                (root_checkpoint && journal.borrow().phase_checkpoint_enabled())
                                    .then_some(id),
                            );
                            true
                        }
                        advhd_probe::SceneUpdate::AnimationWait {
                            script,
                            pc,
                            id,
                            render,
                            transition,
                            finish_render,
                            scene_effect_history,
                        } => {
                            journal
                                .borrow_mut()
                                .mark_mixed_animation(scene_effect_history);
                            if !legacy_animation {
                                if !ensure_fingerprint() {
                                    return false;
                                }
                                journal
                                    .borrow_mut()
                                    .observe_animation_boundary(script, pc, id);
                            }
                            if journal.borrow().scene_phase_checkpoint_enabled() {
                                phase_epoch.set(NEXT_PHASE_EPOCH.fetch_add(1, Ordering::Relaxed));
                                *phase_root.borrow_mut() = None;
                                *animation_phase_root.borrow_mut() =
                                    Some((script.to_owned(), pc, id));
                                phase_checkpoint_id.set(Some(id));
                                phase_ordinal.set(0);
                            }
                            let animation_event =
                                format!("Z\t{id}\t{pc}\t{script}\t{}", !legacy_animation);
                            *last_animation.borrow_mut() = Some(animation_event.clone());
                            let target = journal.borrow().at_target();
                            if (target)
                                && events
                                    .publish_restore_boundary(window_command.borrow().as_deref())
                                    .is_err()
                            {
                                return false;
                            }
                            let frame = if events.quiet.get()
                                && transition.is_none()
                                && finish_render.is_none()
                            {
                                advhd_probe::prepare_discarded_frame(render);
                                None
                            } else {
                                Some(compose_and_finish_frame(
                                    || {
                                        let target_frame = render();
                                        match transition {
                                            None => target_frame,
                                            Some(advhd_probe::ScenePhaseTransition::Captured {
                                                progress,
                                            }) => {
                                                let (effect, previous, _) = captured_transition.as_ref().expect("animation boundary requires captured transition");
                                                previous.compose_transition(
                                                    &target_frame,
                                                    *effect,
                                                    progress,
                                                )
                                            }
                                            Some(advhd_probe::ScenePhaseTransition::Masked {
                                                progress,
                                            }) => {
                                                let (effect, previous, _, mask) =
                                                masked_transition.as_ref().expect(
                                                    "animation boundary requires masked transition",
                                                );
                                                previous.compose_masked_transition(
                                                    &target_frame,
                                                    mask,
                                                    *effect,
                                                    progress,
                                                )
                                            }
                                        }
                                    },
                                    finish_render,
                                ))
                            };
                            let sent = events.send((animation_event, frame)).is_ok();
                            if legacy_animation {
                                let _ = events.send(("S\t-\tfalse\t".into(), None));
                            } else if (!journal_restore.get() && !replaying.get()) || target {
                                send_snapshot(&events, &journal.borrow(), "B");
                                if journal.borrow().scene_phase_checkpoint_enabled()
                                    && journal.borrow().available()
                                {
                                    let _ = events.send((
                                        phase_capability_event(id, true, phase_epoch.get()),
                                        None,
                                    ));
                                }
                            }
                            if target {
                                journal.borrow_mut().finish_restore();
                                journal_restore.set(false);
                                cache_original_target();
                                pacing.reset();
                                let _ = events.send(("O".into(), None));
                            }
                            sent
                        }
                        advhd_probe::SceneUpdate::AnimationWaitEnd { id } => {
                            if animation_phase_root
                                .borrow()
                                .as_ref()
                                .is_some_and(|root| root.2 == id)
                            {
                                *animation_phase_root.borrow_mut() = None;
                                phase_checkpoint_id.set(None);
                                for (_, slot, epoch) in phase_requests.borrow_mut().drain(..) {
                                    let _ = events.send((format!("PX\t{slot}\t{epoch}"), None));
                                }
                            }
                            deferred_animation_advance.set(None);
                            let sent = events.send((format!("Z-\t{id}"), None)).is_ok();
                            let _ =
                                events.send((journal.borrow().unavailable_snapshot_event(), None));
                            sent
                        }
                        advhd_probe::SceneUpdate::PollAnimationWait { id, advance } => {
                            if replaying.get() {
                                // A PC-only restore records no accepted non-text input.
                                // Advance its waits naturally on the original logical clock.
                                *advance = false;
                            } else if !journal_restore.get() {
                                loop {
                                    match input.try_recv() {
                                        Ok(Input::AnimationAdvance(value)) => {
                                            deferred_animation_advance.set(Some(value))
                                        }
                                        Ok(Input::SavePhase { id, slot, epoch }) => {
                                            if phase_checkpoint_id.get() == Some(id)
                                                && phase_epoch.get() == epoch
                                            {
                                                phase_requests.borrow_mut().push((id, slot, epoch));
                                            } else {
                                                let _ = events
                                                    .send((format!("PX\t{slot}\t{epoch}"), None));
                                            }
                                        }
                                        Ok(Input::Foreground(value)) => {
                                            foreground.set(value);
                                            if !value {
                                                pacing.reset();
                                            }
                                        }
                                        Ok(
                                            Input::Advance(_)
                                            | Input::Movie(_)
                                            | Input::Choice(..)
                                            | Input::CacheSnapshot(_),
                                        ) => {}
                                        Ok(Input::Cancel) | Err(TryRecvError::Disconnected) => {
                                            return false
                                        }
                                        Err(TryRecvError::Empty) => break,
                                    }
                                }
                                *advance = foreground.get()
                                    && deferred_animation_advance.get() == Some(id);
                            }
                            if legacy_animation {
                                if *advance {
                                    journal.borrow_mut().disable();
                                    let _ = events.send(("L\tfalse".into(), None));
                                    let _ = events.send(("S\t-\tfalse\t".into(), None));
                                }
                            } else {
                                *advance =
                                    journal.borrow_mut().exchange_animation_input(id, *advance);
                            }
                            if *advance {
                                deferred_animation_advance.set(None);
                                let previous_credit = pacing.reset_for_input();
                                native_progress(&format!(
                                    "animation input accepted id={id} previous_credit_us={} journal_restore={}",
                                    previous_credit.as_micros(), journal_restore.get()
                                ));
                            }
                            true
                        }
                        advhd_probe::SceneUpdate::CheckpointAvailability(allowed) => {
                            if !allowed && !ensure_fingerprint() {
                                return false;
                            }
                            events
                                .send((
                                    format!("L\t{}", allowed && journal.borrow().available()),
                                    None,
                                ))
                                .is_ok()
                        }
                        advhd_probe::SceneUpdate::TextWaitRemaining {
                            id,
                            clear_page,
                            render,
                        } => {
                            idle_text_id.set(Some(id));
                            journal
                                .borrow_mut()
                                .observe(&format!("W:{id}:{clear_page}"));
                            let target = journal.borrow().at_target();
                            let staged_frame = journal
                                .borrow()
                                .staged_scene_capture_enabled()
                                .then(|| take_prepared_scene_frame(&text_phase_frame, render));
                            if target {
                                if events
                                    .publish_restore_boundary(window_command.borrow().as_deref())
                                    .is_err()
                                {
                                    return false;
                                }
                                let _ = events.send((
                                    last_text.borrow().clone().expect("W requires published T"),
                                    Some(staged_frame.as_ref().cloned().unwrap_or_else(render)),
                                ));
                            }
                            let sent = events
                                .send((
                                    format!("W\t{id}\t{clear_page}"),
                                    staged_frame.or_else(|| events.presentation_frame(render)),
                                ))
                                .is_ok();
                            if fingerprinted.get()
                                && ((!journal_restore.get() && !replaying.get()) || target)
                            {
                                send_snapshot(&events, &journal.borrow(), "W");
                            }
                            if target {
                                journal.borrow_mut().finish_restore();
                                journal_restore.set(false);
                                cache_original_target();
                                pacing.reset();
                                let _ = events.send(("O".into(), None));
                            }
                            sent
                        }
                        advhd_probe::SceneUpdate::PollParallelText {
                            id,
                            advance,
                            can_auto_advance,
                        } => {
                            if replaying.get() {
                                *advance = can_auto_advance;
                                journal
                                    .borrow_mut()
                                    .exchange(&format!("p:{id}"), &advance.to_string());
                                if *advance {
                                    idle_text_id.set(None);
                                    parallel_text_id.set(None);
                                }
                                return true;
                            }
                            if journal_restore.get() {
                                *advance = journal
                                    .borrow_mut()
                                    .exchange(&format!("p:{id}"), "")
                                    .parse()
                                    .expect("invalid journal poll decision");
                                if *advance {
                                    idle_text_id.set(None);
                                    parallel_text_id.set(None);
                                }
                                return true;
                            }
                            loop {
                                match input.try_recv() {
                                    Ok(Input::Advance(value)) => deferred_advance.set(Some(value)),
                                    Ok(Input::SavePhase { id, slot, epoch }) => {
                                        if phase_checkpoint_id.get() == Some(id)
                                            && phase_epoch.get() == epoch
                                        {
                                            phase_requests.borrow_mut().push((id, slot, epoch));
                                        } else {
                                            let _ =
                                                events.send((format!("PX\t{slot}\t{epoch}"), None));
                                        }
                                    }
                                    Ok(Input::Foreground(value)) => {
                                        foreground.set(value);
                                        if !value {
                                            pacing.reset();
                                        }
                                    }
                                    Ok(
                                        Input::AnimationAdvance(_)
                                        | Input::Movie(_)
                                        | Input::Choice(..)
                                        | Input::CacheSnapshot(_),
                                    ) => {}
                                    Ok(Input::Cancel) | Err(TryRecvError::Disconnected) => {
                                        return false
                                    }
                                    Err(TryRecvError::Empty) => break,
                                }
                            }
                            *advance = foreground.get() && deferred_advance.get() == Some(id);
                            journal
                                .borrow_mut()
                                .exchange(&format!("p:{id}"), &advance.to_string());
                            if *advance {
                                deferred_advance.set(None);
                                idle_text_id.set(None);
                                parallel_text_id.set(None);
                            }
                            true
                        }
                        advhd_probe::SceneUpdate::ShortcutRestrictions {
                            gestures_disabled,
                            data_disabled,
                        } => events
                            .send((format!("G\t{gestures_disabled}\t{data_disabled}"), None))
                            .is_ok(),
                        advhd_probe::SceneUpdate::AutoSave {
                            script,
                            pc,
                            ordinal,
                            enabled,
                            render,
                        } => {
                            let restored = replaying.get()
                                && restore_marker > 0
                                && ordinal == restore_marker as u32;
                            if restored {
                                assert_eq!(
                                    (script, pc),
                                    (restore_script.as_str(), restore_to as usize),
                                    "autosave marker identity changed"
                                );
                                assert!(
                                    replay_choices.borrow().is_empty(),
                                    "unused choices before autosave marker"
                                );
                            }
                            journal
                                .borrow_mut()
                                .observe_marker_boundary(script, pc, ordinal, enabled);
                            if replaying.get() && !restored {
                                return true;
                            }
                            if restored {
                                replaying.set(false);
                                pacing.reset();
                                cache_original_target();
                            }
                            let target = journal.borrow().at_target();
                            if target || restored {
                                assert_eq!(
                                    (script, pc, ordinal),
                                    (
                                        restore_script.as_str(),
                                        restore_to as usize,
                                        restore_marker as u32
                                    ),
                                    "autosave journal marker identity changed"
                                );
                                if events
                                    .publish_restore_boundary(window_command.borrow().as_deref())
                                    .is_err()
                                {
                                    return false;
                                }
                            }
                            // The marker frame and its exact journal cut travel atomically.
                            let boundary = if journal.borrow().marker_boundary_enabled() {
                                format!(
                                    "\t{}\t{}",
                                    journal.borrow().requires_input_replay(),
                                    journal.borrow().snapshot().unwrap_or_default()
                                )
                            } else {
                                String::new()
                            };
                            let sent = events
                                .send((
                                    format!(
                                        "B\t{script}\t{pc}\t{}\t{ordinal}{boundary}",
                                        enabled && !restored && !journal_restore.get()
                                    ),
                                    events.presentation_frame(render),
                                ))
                                .is_ok();
                            if target {
                                journal.borrow_mut().finish_restore();
                                journal_restore.set(false);
                                cache_original_target();
                                pacing.reset();
                                let _ = events.send(("O".into(), None));
                            }
                            sent
                        }
                        advhd_probe::SceneUpdate::Choice {
                            script,
                            pc,
                            options,
                            autosave,
                            selection,
                            render,
                        } => {
                            if journal_restore.get() {
                                let id = journal
                                    .borrow_mut()
                                    .exchange(&format!("choice:{script}:{pc}"), "")
                                    .parse()
                                    .expect("invalid journal choice");
                                assert!(
                                    options.iter().any(|(option, _)| *option == id),
                                    "journal choice no longer exists"
                                );
                                *selection = Some(id);
                                consumed_choices
                                    .borrow_mut()
                                    .push((script.to_owned(), pc, id));
                                return true;
                            }
                            let restore_choice = replaying.get()
                                && restore_marker == 0
                                && script == restore_script
                                && pc == restore_to as usize
                                && replay_choices.borrow().is_empty();
                            if restore_choice {
                                replaying.set(false);
                                pacing.reset();
                                if events
                                    .publish_restore_boundary(window_command.borrow().as_deref())
                                    .is_err()
                                {
                                    return false;
                                }
                            } else if replaying.get() {
                                let (saved_script, saved_pc, id) = replay_choices
                                    .borrow_mut()
                                    .pop_front()
                                    .expect("missing route choice in checkpoint");
                                assert_eq!((saved_script.as_str(), saved_pc), (script, pc));
                                *selection = Some(id);
                                consumed_choices
                                    .borrow_mut()
                                    .push((script.to_owned(), pc, id));
                                journal
                                    .borrow_mut()
                                    .exchange(&format!("choice:{script}:{pc}"), &id.to_string());
                                return true;
                            }
                            use std::fmt::Write;
                            let mut message =
                                format!("K\t{script}\t{pc}\t{}", autosave && !restore_choice);
                            for (id, label) in options {
                                assert!(!label.contains('\t'), "unverified choice label");
                                write!(&mut message, "\t{id}\t{label}").unwrap();
                            }
                            if events.send((message, Some(render()))).is_err() {
                                return false;
                            }
                            loop {
                                match input.recv() {
                                    Ok(Input::Choice(received, id))
                                        if received == pc
                                            && options.iter().any(|(option, _)| *option == id) =>
                                    {
                                        *selection = Some(id);
                                        consumed_choices.borrow_mut().push((
                                            script.to_owned(),
                                            pc,
                                            id,
                                        ));
                                        journal.borrow_mut().exchange(
                                            &format!("choice:{script}:{pc}"),
                                            &id.to_string(),
                                        );
                                        return true;
                                    }
                                    Ok(Input::SavePhase { slot, epoch, .. }) => {
                                        let _ = events.send((format!("PX\t{slot}\t{epoch}"), None));
                                    }
                                    Ok(Input::Foreground(value)) => foreground.set(value),
                                    Ok(
                                        Input::Advance(_)
                                        | Input::AnimationAdvance(_)
                                        | Input::Choice(..)
                                        | Input::Movie(_)
                                        | Input::CacheSnapshot(_),
                                    ) => {}
                                    Ok(Input::Cancel) | Err(_) => return false,
                                }
                            }
                        }
                        advhd_probe::SceneUpdate::MoviePrepare { resource } => {
                            if journal_restore.get() {
                                // The recorded EOF frame supplies the movie layer on replay.
                                return true;
                            }
                            if events.send((format!("Q\t{resource}"), None)).is_err() {
                                return false;
                            }
                            match wait_movie(&input, &foreground, &events) {
                                Some(Ok(None)) => true,
                                Some(Err(error)) => panic!("{error}"),
                                None => false,
                                _ => unreachable!("movie preparation has no frame"),
                            }
                        }
                        advhd_probe::SceneUpdate::MoviePlay { pc, mode, last } => {
                            let identity = format!("movie-result:{pc}:{mode}");
                            if journal_restore.get() {
                                let token = journal.borrow_mut().exchange(&identity, "");
                                *last = crate::movie_checkpoint::load(
                                    Path::new(&checkpoint_root),
                                    &token,
                                )
                                .unwrap_or_else(|error| {
                                    panic!("movie checkpoint at PC{pc}: {error}")
                                });
                                native_progress(&format!(
                                    "movie checkpoint restored pc={pc} token={token}"
                                ));
                                return true;
                            }
                            if events
                                .send((format!("U\t{pc}\t{mode}\t{}", replaying.get()), None))
                                .is_err()
                            {
                                return false;
                            }
                            match wait_movie(&input, &foreground, &events) {
                                Some(Ok(frame)) => {
                                    let token = crate::movie_checkpoint::store(
                                        Path::new(&checkpoint_root),
                                        frame.as_ref(),
                                    )
                                    .unwrap_or_else(|error| {
                                        panic!("movie checkpoint at PC{pc}: {error}")
                                    });
                                    journal.borrow_mut().exchange(&identity, &token);
                                    native_progress(&format!(
                                        "movie checkpoint stored pc={pc} token={token}"
                                    ));
                                    *last = frame;
                                    true
                                }
                                Some(Err(error)) => panic!("{error}"),
                                None => false,
                            }
                        }
                        advhd_probe::SceneUpdate::ClearDialogue => {
                            events.send(("J".into(), None)).is_ok()
                        }
                        advhd_probe::SceneUpdate::ClearTextHistory => {
                            replay_history_page.borrow_mut().take();
                            current_speaker.borrow_mut().clear();
                            events.send(("I".into(), None)).is_ok()
                        }
                        advhd_probe::SceneUpdate::GalleryFlags { .. } => {
                            unreachable!("gallery progress handled before journal")
                        }
                        advhd_probe::SceneUpdate::SceneGallery { frame } => {
                            events.send(("RG".into(), Some(frame))).is_ok()
                        }
                        advhd_probe::SceneUpdate::TitleMenu {
                            completed_anna,
                            frame,
                        } => events
                            .send((format!("R\t{completed_anna}"), Some(frame)))
                            .is_ok(),
                        advhd_probe::SceneUpdate::Tick(delta)
                        | advhd_probe::SceneUpdate::EffectTick(delta)
                        | advhd_probe::SceneUpdate::AnimationTick(delta) => {
                            if journal_restore.get() {
                                return true;
                            }
                            // Rendering runs on this worker and already occupies part of
                            // the wall-clock budget. The VM still advances by the full tick.
                            let interval = if matches!(
                                update,
                                advhd_probe::SceneUpdate::EffectTick(_)
                                    | advhd_probe::SceneUpdate::AnimationTick(_)
                            ) {
                                Duration::from_secs_f64(
                                    f64::from(delta) * current_effect_rate() / 1000.0,
                                )
                            } else {
                                Duration::from_millis(u64::from(delta))
                            };
                            wait_scene_tick(
                                &input,
                                &foreground,
                                &deferred_advance,
                                &deferred_animation_advance,
                                &pacing,
                                &events,
                                &phase_checkpoint_id,
                                &phase_epoch,
                                &phase_requests,
                                pacing.tick_delay(interval),
                            )
                        }
                    }
                },
            );
            assert!(
                !journal_restore.get() || worker_canceled.load(Ordering::Relaxed),
                "checkpoint journal endpoint was not reached"
            );
            completed
        }));
        let outcome = match result {
            Ok(true) => format!("D\t已到达 PC{}", end_pc.get()),
            Ok(false) => "D\t已停止".into(),
            Err(error) => format!(
                "E\tProbe failed: {}",
                error
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| error.downcast_ref::<&str>().copied())
                    .unwrap_or("non-string panic")
            ),
        };
        // Activity closure intentionally drops the receiver.
        native_progress(&format!("worker outcome {outcome}"));
        if !worker_canceled.load(Ordering::Relaxed) {
            let _ = events.send((outcome, None));
        }
    });
    *current = Some(Session {
        id,
        parallel_skip,
        canceled,
        input: tx,
        events: rx,
        status_events,
        frame: None,
    });
    Ok(id)
}

#[link(name = "log")]
extern "C" {
    fn __android_log_write(
        priority: std::ffi::c_int,
        tag: *const std::ffi::c_char,
        text: *const std::ffi::c_char,
    ) -> std::ffi::c_int;
}
fn restore_profile(started: Instant, stage: &str, details: &str) {
    native_progress(&format!(
        "RESTORE_PROFILE stage={stage} elapsed_us={} {details}",
        started.elapsed().as_micros()
    ));
}

pub(crate) fn native_progress(message: &str) {
    let message = std::ffi::CString::new(message).expect("native progress log contains NUL");
    unsafe {
        __android_log_write(3, c"AdvHDNative".as_ptr(), message.as_ptr());
    }
}

fn resource_fingerprint(
    root: &Path,
    mut progress: impl FnMut(u8) -> Result<(), std::io::Error>,
) -> Result<String, std::io::Error> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut files = std::fs::read_dir(root)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()?;
    files.retain(|path| {
        path.extension().is_some_and(|extension| {
            extension.to_str().is_some_and(|value| {
                value.eq_ignore_ascii_case("arc") || value.eq_ignore_ascii_case("cmv")
            })
        })
    });
    files.sort();
    let mut hash = Sha256::new();
    let total_bytes = files
        .iter()
        .map(|path| path.metadata().map(|metadata| metadata.len()))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .sum::<u64>();
    native_progress(&format!(
        "fingerprint files={} total_bytes={total_bytes}",
        files.len()
    ));
    progress(0)?;
    let mut read_bytes = 0u64;
    let mut reported_bytes = 0u64;
    let mut buffer = vec![0; 1024 * 1024];
    for path in files {
        let name = path
            .file_name()
            .unwrap()
            .to_str()
            .expect("resource filename encoding");
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        let mut file = std::fs::File::open(&path)?;
        let file_size = file.metadata()?.len();
        native_progress(&format!("fingerprint file={name} bytes={file_size} start"));
        hash.update(file_size.to_le_bytes());
        loop {
            let count = file.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
            read_bytes += count as u64;
            if read_bytes - reported_bytes >= 32 * 1024 * 1024 {
                native_progress(&format!(
                    "fingerprint progress bytes={read_bytes}/{total_bytes}"
                ));
                progress(((read_bytes as u128 * 100) / total_bytes as u128) as u8)?;
                reported_bytes = read_bytes;
            }
        }
        native_progress(&format!("fingerprint file={name} end"));
    }
    progress(100)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn send_snapshot(events: &QuietEvents, journal: &Journal, kind: &str) {
    let event = journal.snapshot_event(kind);
    let _ = events.send((event, None));
}
fn update_identity(update: &advhd_probe::SceneUpdate<'_>) -> String {
    use advhd_probe::SceneUpdate::*;
    match update {
        SnapshotOpportunity { .. } | SnapshotBoundary { .. } => {
            unreachable!("snapshot events have no journal identity")
        }
        WindowOpacity {
            alphas,
            open,
            active,
            close_name,
        } => format!(
            "window:{open}:{active}:{close_name}:{}",
            alphas
                .iter()
                .map(|a| a.to_bits().to_string())
                .collect::<Vec<_>>()
                .join("/")
        ),
        GalleryFlags { .. } => unreachable!("gallery progress has no journal identity"),
        TextPageConsumed => unreachable!("text effect has no journal identity"),
        AnimationInputAccepted => unreachable!("input effect has no journal identity"),
        TransitionPresentation { .. } => unreachable!("presentation has no journal identity"),
        ParallelSkip(_) => unreachable!("E6 skip is recorded as a host decision"),
        PollCancellation => unreachable!("cancellation poll has no journal identity"),
        UnstartedCapturedTransition { .. } => {
            unreachable!("historical capture observation handled separately")
        }
        TransitionCanceled { .. } => {
            unreachable!("transition cancellation has versioned observation")
        }
        Capture { .. } => "capture".into(),
        Picture { pc, .. } => format!("picture:{pc}"),
        Motion { pc, .. } => format!("motion:{pc}"),
        AnimationMotion { pc, .. } => format!("animation-motion:{pc}"),
        IdleMotion {
            pc, final_frame, ..
        } => format!("idle:{pc}:{final_frame}"),
        MaskedStart { pc, .. } => format!("mask-start:{pc}"),
        MaskedProgress {
            pc,
            progress,
            complete,
            ..
        } => format!("mask:{pc}:{}:{complete}", progress.to_bits()),
        CapturedTransitionStart { pc, .. } => format!("transition-start:{pc}"),
        CapturedTransitionProgress {
            pc,
            progress,
            complete,
            ..
        } => format!("transition:{pc}:{}:{complete}", progress.to_bits()),
        ParallelPhase { .. }
        | AnimationPhase { .. }
        | PhaseCheckpointEnd { .. }
        | TextPhaseTransition { .. } => {
            unreachable!("phase has its own journal decisions")
        }
        ParallelTextVisible { id, parallel, .. } => format!("visible:{id}:{parallel}"),
        PollParallelText { id, .. } => format!("poll:{id}"),
        TextWaitRemaining { id, clear_page, .. } => format!("remaining:{id}:{clear_page}"),
        AnimationWait { script, pc, id, .. } => format!("animation-wait:{script}:{pc}:{id}"),
        PollAnimationWait { id, .. } => format!("animation-poll:{id}"),
        AnimationWaitEnd { id } => format!("animation-end:{id}"),
        CheckpointAvailability(value) => format!("checkpoint:{value}"),
        AutoSave {
            script,
            pc,
            ordinal,
            enabled,
            ..
        } => format!("auto:{script}:{pc}:{ordinal}:{enabled}"),
        Choice {
            script,
            pc,
            options,
            ..
        } => format!(
            "options:{script}:{pc}:{}",
            options
                .iter()
                .map(|(id, _)| id.to_string())
                .collect::<Vec<_>>()
                .join("/")
        ),
        ShortcutRestrictions {
            gestures_disabled,
            data_disabled,
        } => format!("restrictions:{gestures_disabled}:{data_disabled}"),
        MoviePrepare { resource } => format!("prepare:{resource}"),
        MoviePlay { pc, mode, .. } => format!("movie:{pc}:{mode}"),
        ClearDialogue => "clear".into(),
        ClearTextHistory => "history-clear".into(),
        ClickVoice(_) => "click-query".into(),
        SceneGallery { .. } => "scene-gallery".into(),
        TitleMenu { completed_anna, .. } => format!("title:{completed_anna}"),
        Tick(delta) => format!("tick:{delta}"),
        EffectTick(delta) => format!("effect:{delta}"),
        AnimationTick(delta) => format!("animation-tick:{delta}"),
    }
}

fn take_prepared_scene_frame(
    prepared: &RefCell<Option<advhd_probe::Frame>>,
    render: &dyn Fn() -> advhd_probe::Frame,
) -> advhd_probe::Frame {
    prepared.borrow_mut().take().unwrap_or_else(render)
}

fn store_scene_capture(
    frame: &advhd_probe::Frame,
    replace_active_source: Option<advhd_probe::ScenePhaseTransition>,
    captured: &mut Option<advhd_probe::Frame>,
    active_captured: &mut Option<(
        advhd_probe::CapturedTransition,
        advhd_probe::Frame,
        advhd_probe::Frame,
    )>,
    active_masked: &mut Option<(
        advhd_probe::MaskedTransition,
        advhd_probe::Frame,
        advhd_probe::Frame,
        Vec<u8>,
    )>,
) {
    match replace_active_source {
        Some(advhd_probe::ScenePhaseTransition::Captured { .. }) => {
            active_captured
                .as_mut()
                .expect("capture requires active captured transition")
                .1 = frame.clone();
        }
        Some(advhd_probe::ScenePhaseTransition::Masked { .. }) => {
            active_masked
                .as_mut()
                .expect("capture requires active masked transition")
                .1 = frame.clone();
        }
        None => {}
    }
    // The native stage-1 surface is also the source for a subsequent transition.
    // Existing target/effect/mask state and the core-owned clock stay untouched.
    *captured = Some(frame.clone());
}

fn compose_and_finish_frame(
    compose: impl FnOnce() -> advhd_probe::Frame,
    finish_render: Option<&dyn Fn(advhd_probe::Frame) -> advhd_probe::Frame>,
) -> advhd_probe::Frame {
    let frame = compose();
    match finish_render {
        Some(finish) => finish(frame),
        None => frame,
    }
}

fn phase_capability_event(id: u64, enabled: bool, epoch: u64) -> String {
    if enabled {
        format!("PS\t{id}\ttrue\t{epoch}")
    } else {
        format!("PS\t{id}\tfalse")
    }
}

fn end_text_phase_checkpoint(
    id: u64,
    phase_root: &RefCell<Option<(String, usize, u64)>>,
    phase_checkpoint_id: &Cell<Option<u64>>,
    parallel_checkpoint_id: &Cell<Option<u64>>,
    phase_requests: &RefCell<Vec<(u64, i32, u64)>>,
    events: &QuietEvents,
) -> bool {
    // Text and animation waits can have the same numeric ID. A new B clears
    // phase_root, so an older T's end must not invalidate that B's capability.
    if phase_root
        .borrow()
        .as_ref()
        .is_some_and(|root| root.2 == id)
    {
        *phase_root.borrow_mut() = None;
        if phase_checkpoint_id.get() == Some(id) {
            phase_checkpoint_id.set(None);
        }
        if parallel_checkpoint_id.get() == Some(id) {
            parallel_checkpoint_id.set(None);
        }
        let mut requests = phase_requests.borrow_mut();
        for &(_, slot, epoch) in requests
            .iter()
            .filter(|(request_id, _, _)| *request_id == id)
        {
            let _ = events.send((format!("PX\t{slot}\t{epoch}"), None));
        }
        requests.retain(|(request_id, _, _)| *request_id != id);
    }
    events.send((format!("PE\t{id}"), None)).is_ok()
}

#[allow(clippy::too_many_arguments)]
fn wait_scene_tick(
    input: &impl PlaybackInputs,
    foreground: &Cell<bool>,
    deferred_advance: &Cell<Option<u64>>,
    deferred_animation_advance: &Cell<Option<u64>>,
    pacing: &FramePacing,
    events: &QuietEvents,
    checkpoint_id: &Cell<Option<u64>>,
    checkpoint_epoch: &Cell<u64>,
    phase_requests: &RefCell<Vec<(u64, i32, u64)>>,
    mut remaining: Duration,
) -> bool {
    // A phase request may already have been collected by the input poll just
    // before this tick. Complete this tick even while the menu pauses playback.
    if !phase_requests.borrow().is_empty() {
        return true;
    }
    loop {
        let message = if foreground.get() {
            let started = Instant::now();
            let result = input.recv_timeout(remaining);
            remaining = remaining.saturating_sub(started.elapsed());
            match result {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => return true,
                Err(RecvTimeoutError::Disconnected) => return false,
            }
        } else {
            match input.recv() {
                Ok(message) => message,
                Err(_) => return false,
            }
        };
        match message {
            Input::SavePhase { id, slot, epoch } => {
                if checkpoint_id.get() == Some(id) && checkpoint_epoch.get() == epoch {
                    phase_requests.borrow_mut().push((id, slot, epoch));
                    return true;
                }
                let _ = events.send((format!("PX\t{slot}\t{epoch}"), None));
            }
            Input::Cancel => return false,
            Input::Foreground(value) => {
                foreground.set(value);
                if !value {
                    pacing.reset();
                }
            }
            Input::Advance(id) => deferred_advance.set(Some(id)),
            Input::AnimationAdvance(id) => deferred_animation_advance.set(Some(id)),
            Input::Movie(_) | Input::Choice(..) | Input::CacheSnapshot(_) => {}
        }
    }
}

fn wait_movie(
    input: &impl PlaybackInputs,
    foreground: &Cell<bool>,
    events: &QuietEvents,
) -> Option<Result<Option<advhd_probe::Frame>, String>> {
    loop {
        match input.recv().ok()? {
            Input::SavePhase { slot, epoch, .. } => {
                let _ = events.send((format!("PX\t{slot}\t{epoch}"), None));
            }
            Input::Movie(result) => return Some(result),
            Input::Foreground(value) => foreground.set(value),
            Input::Advance(_)
            | Input::AnimationAdvance(_)
            | Input::Choice(..)
            | Input::CacheSnapshot(_) => {}
            Input::Cancel => return None,
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeMovieResult(
    mut env: JNIEnv,
    _: JObject,
    pixels: JIntArray,
    error: JString,
) {
    let result = (|| -> Result<Option<advhd_probe::Frame>, String> {
        if !error.is_null() {
            return Err(env
                .get_string(&error)
                .map(String::from)
                .map_err(|e| e.to_string())?);
        }
        if pixels.is_null() {
            return Ok(None);
        }
        let length = env.get_array_length(&pixels).map_err(|e| e.to_string())?;
        if length != 1280 * 720 {
            return Err(format!("invalid movie frame size {length}"));
        }
        let mut argb = vec![0; length as usize];
        env.get_int_array_region(&pixels, 0, &mut argb)
            .map_err(|e| e.to_string())?;
        Ok(Some(advhd_probe::Frame {
            width: 1280,
            height: 720,
            argb,
        }))
    })();
    if let Ok(current) = session().lock() {
        if let Some(session) = &*current {
            let _ = session.input.send(Input::Movie(result));
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeForeground(
    _: JNIEnv,
    _: JObject,
    foreground: jboolean,
) {
    if let Ok(current) = session().lock() {
        if let Some(session) = &*current {
            let _ = session.input.send(Input::Foreground(foreground != 0));
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeParallelSkip(
    _: JNIEnv,
    _: JObject,
    session_id: jlong,
    active: jboolean,
) {
    if let Ok(current) = session().lock() {
        if let Some(session) = current
            .as_ref()
            .filter(|session| session.id == session_id as u64)
        {
            session.parallel_skip.store(active != 0, Ordering::Relaxed);
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeAudioSample(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    action: jint,
    character: jint,
) -> jstring {
    let result = (|| {
        let root: String = env.get_string(&root).map_err(|e| e.to_string())?.into();
        let track =
            advhd_probe::settings_audio_sample(Path::new(&root), action as u32, character as u8)?;
        env.new_string(audio_play_event(track))
            .map(|s| s.into_raw())
            .map_err(|e| e.to_string())
    })();
    match result {
        Ok(value) => value,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

pub(crate) fn audio_play_event(track: advhd_probe::AudioPlayback) -> String {
    format!(
        "A\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        track.slot,
        track.archive,
        track.offset,
        track.length,
        track.repeats,
        track.base_volume,
        track.fade_in_ticks,
        track.delay_ticks,
        track.pan,
        track.source_channels,
        u8::from(track.associated_pan)
    )
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeVoiceCharacter(
    mut env: JNIEnv,
    _: JObject,
    slot: JString,
) -> jint {
    match env.get_string(&slot) {
        Ok(value) => {
            let slot: String = value.into();
            advhd_probe::settings_voice_character(&slot) as jint
        }
        Err(error) => {
            throw(&mut env, error.to_string());
            0
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeTitleEntrance(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    effect: jint,
) -> jstring {
    let result = (|| -> Result<jstring, String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        let entrance = advhd_probe::opening_title_entrance(Path::new(&root), effect as u8)?;
        env.new_string(format!(
            "{}\n{}",
            entrance.duration_ms,
            audio_play_event(entrance.music)
        ))
        .map(|s| s.into_raw())
        .map_err(|e| e.to_string())
    })();
    match result {
        Ok(value) => value,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeSystemSound(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    cue: JString,
) -> jstring {
    let result = (|| -> Result<jstring, String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        let cue = String::from(env.get_string(&cue).map_err(|e| e.to_string())?);
        let track = advhd_probe::opening_system_sound(Path::new(&root), &cue)?;
        env.new_string(audio_play_event(track))
            .map(|s| s.into_raw())
            .map_err(|e| e.to_string())
    })();
    match result {
        Ok(value) => value,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

pub(crate) fn throw(env: &mut JNIEnv<'_>, message: String) {
    // If allocating the Java exception fails, JNI already leaves an exception
    // pending. Never unwind through the JNI ABI.
    let _ = env.throw_new("java/lang/IllegalStateException", message);
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeStart(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    restore_script: JString,
    restore_to: jint,
    restore_marker: jint,
    choices: JString,
    foreground: jboolean,
    journal: JString,
    checkpoint_root: JString,
    entry: JString,
    expected_resources: JString,
    record_id: JString,
) -> jlong {
    let restore_started = Instant::now();
    restore_profile(
        restore_started,
        "native_start",
        &format!("pc={restore_to} marker={restore_marker}"),
    );
    native_progress("nativeStart entered");
    let result = (|| -> Result<u64, String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        let script = String::from(env.get_string(&restore_script).map_err(|e| e.to_string())?);
        let choices = String::from(env.get_string(&choices).map_err(|e| e.to_string())?);
        let journal = String::from(env.get_string(&journal).map_err(|e| e.to_string())?);
        let checkpoint_root = String::from(
            env.get_string(&checkpoint_root)
                .map_err(|e| e.to_string())?,
        );
        let entry = advhd_probe::StoryEntry::parse(&String::from(
            env.get_string(&entry).map_err(|e| e.to_string())?,
        ))?;
        let expected_resources = String::from(
            env.get_string(&expected_resources)
                .map_err(|e| e.to_string())?,
        );
        let record_id = String::from(env.get_string(&record_id).map_err(|e| e.to_string())?);
        native_progress(&format!(
            "nativeStart parsed journal_bytes={} pc={restore_to}",
            journal.len()
        ));
        start(
            root,
            script,
            restore_to,
            restore_marker,
            choices,
            foreground != 0,
            journal,
            checkpoint_root,
            entry,
            expected_resources,
            record_id,
            restore_started,
        )
    })();
    match result {
        Ok(id) => id as jlong,
        Err(error) => {
            throw(&mut env, error);
            0
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeChoose(
    _: JNIEnv,
    _: JObject,
    pc: jint,
    id: jint,
) {
    if let (Ok(pc), Ok(id), Ok(current)) =
        (usize::try_from(pc), u16::try_from(id), session().lock())
    {
        if let Some(session) = current.as_ref() {
            let _ = session.input.send(Input::Choice(pc, id));
        }
    }
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativePoll(
    mut env: JNIEnv,
    _: JObject,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let mut current = session().lock().map_err(|e| e.to_string())?;
        let Some(s) = current.as_mut() else {
            return Ok(String::new());
        };
        match s.events.try_recv() {
            Ok((event, frame)) => {
                s.frame = frame;
                Ok(event)
            }
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => Ok(String::new()),
        }
    })();
    match result.and_then(|s| {
        env.new_string(s)
            .map(|s| s.into_raw())
            .map_err(|e| e.to_string())
    }) {
        Ok(s) => s,
        Err(e) => {
            throw(&mut env, e);
            std::ptr::null_mut()
        }
    }
}
/// Consume the frame paired with the most recent visual or text event. Header: width,
/// height; remaining integers are ARGB. No commercial resources in APK.
pub(crate) fn frame_array(
    env: &mut JNIEnv,
    frame: advhd_probe::Frame,
) -> Result<jintArray, String> {
    let len = i32::try_from(frame.argb.len() + 2).map_err(|e| e.to_string())?;
    let array = env.new_int_array(len).map_err(|e| e.to_string())?;
    env.set_int_array_region(&array, 0, &[frame.width as i32, frame.height as i32])
        .map_err(|e| e.to_string())?;
    env.set_int_array_region(&array, 2, &frame.argb)
        .map_err(|e| e.to_string())?;
    Ok(array.into_raw())
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeOpacityScreen(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
) -> jintArray {
    let result = (|| -> Result<jintArray, String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        let screen = advhd_probe::opening_opacity_screen(Path::new(&root))?;
        let mut data = Vec::new();
        data.extend(screen.hit);
        data.extend(screen.travel);
        for (rect, frame) in [
            ([0, 0, 1280, 720], screen.background),
            screen.preview,
            screen.knob,
            screen.fill,
        ] {
            data.extend(rect);
            data.extend(frame.argb);
        }
        for speed in screen.speeds {
            data.push(speed.action as jint);
            data.extend(speed.hit);
            data.extend(speed.travel);
            data.extend(speed.knob.0);
            data.extend(speed.knob.1.argb);
        }
        let array = env
            .new_int_array(data.len() as jint)
            .map_err(|e| e.to_string())?;
        env.set_int_array_region(&array, 0, &data)
            .map_err(|e| e.to_string())?;
        Ok(array.into_raw())
    })();
    match result {
        Ok(array) => array,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeTextSpeed(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    action: jint,
    percent: jint,
) -> jint {
    let result = (|| -> Result<u8, String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        let percent = u8::try_from(percent).map_err(|e| e.to_string())?;
        advhd_probe::settings_text_speed(Path::new(&root), action as u32, percent)
    })();
    match result {
        Ok(value) => i32::from(value),
        Err(error) => {
            throw(&mut env, error);
            -1
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeAutoWait(
    _: JNIEnv,
    _: JObject,
    percent: jint,
    units: jint,
) -> jlong {
    advhd_probe::auto_text_wait(percent as u8, units as u32) as jlong
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGlyphDelay(
    _: JNIEnv,
    _: JObject,
    percent: jint,
) -> jint {
    advhd_probe::message_glyph_delay(percent as u8) as jint
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeOpacityCallback(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    percent: jint,
) -> jintArray {
    let result = (|| -> Result<jintArray, String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        let percent = u8::try_from(percent).map_err(|e| e.to_string())?;
        let update = advhd_probe::opening_opacity_callback(Path::new(&root), percent)?;
        let array = env.new_int_array(2).map_err(|e| e.to_string())?;
        env.set_int_array_region(
            &array,
            0,
            &[
                (update.alpha * 255.0).round() as jint,
                update.fill_width.round() as jint,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(array.into_raw())
    })();
    match result {
        Ok(values) => values,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeSystemArtwork(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    title: jboolean,
) -> jintArray {
    let result = (|| {
        let root: String = env.get_string(&root).map_err(|e| e.to_string())?.into();
        let frame = if title == 0 {
            advhd_probe::opening_message_background(Path::new(&root))
        } else {
            advhd_probe::opening_title_background(Path::new(&root))
        }?;
        frame_array(&mut env, frame)
    })();
    match result {
        Ok(array) => array,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeMenu(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    title: jboolean,
) -> jintArray {
    let result = (|| {
        let root: String = env.get_string(&root).map_err(|e| e.to_string())?.into();
        let buttons = advhd_probe::opening_menu(Path::new(&root), title != 0)?;
        menu_array(&mut env, buttons)
    })();
    match result {
        Ok(array) => array,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeTakeFrame(
    mut env: JNIEnv,
    _: JObject,
    reuse: JIntArray,
) -> jintArray {
    let result = (|| -> Result<jintArray, String> {
        let frame = session()
            .lock()
            .map_err(|e| e.to_string())?
            .as_mut()
            .ok_or("No session")?
            .frame
            .take()
            .ok_or("No frame for event")?;
        let length = i32::try_from(frame.argb.len() + 2).map_err(|error| error.to_string())?;
        if !reuse.is_null()
            && env
                .get_array_length(&reuse)
                .map_err(|error| error.to_string())?
                == length
        {
            env.set_int_array_region(&reuse, 0, &[frame.width as i32, frame.height as i32])
                .map_err(|error| error.to_string())?;
            env.set_int_array_region(&reuse, 2, &frame.argb)
                .map_err(|error| error.to_string())?;
            Ok(reuse.into_raw())
        } else {
            frame_array(&mut env, frame)
        }
    })();
    match result {
        Ok(array) => array,
        Err(e) => {
            throw(&mut env, e);
            std::ptr::null_mut()
        }
    }
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeAdvance(
    mut env: JNIEnv,
    _: JObject,
    id: jlong,
) {
    let result = (|| -> Result<(), String> {
        let id = u64::try_from(id).map_err(|e| e.to_string())?;
        let current = session().lock().map_err(|e| e.to_string())?;
        current
            .as_ref()
            .ok_or("No session")?
            .input
            .send(Input::Advance(id))
            .map_err(|e| e.to_string())
    })();
    if let Err(e) = result {
        throw(&mut env, e);
    }
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativePruneSnapshots(
    mut env: JNIEnv,
    _: JObject,
    cache_root: JString,
    live_records: JString,
) {
    let result = (|| -> Result<(), String> {
        let root = std::path::PathBuf::from(String::from(
            env.get_string(&cache_root).map_err(|e| e.to_string())?,
        ));
        let records = String::from(env.get_string(&live_records).map_err(|e| e.to_string())?);
        if records.len() > 1024 * 1024 {
            return Err("snapshot live record list exceeds limit".into());
        }
        let record_ids = records.lines().map(str::to_owned).collect::<Vec<_>>();
        // Publish the committed live set synchronously before queuing a new save;
        // old cleanup workers and deleted queued writes cannot race publication.
        let generation = snapshot_cache::set_live_records(&root, &record_ids)?;
        let status = session()
            .lock()
            .map_err(|e| e.to_string())?
            .as_ref()
            .map(|session| session.status_events.clone());
        std::thread::spawn(move || {
            let event = match snapshot_cache::prune_generation(&root, generation) {
                Ok(removed) => format!("CACHE_PRUNED\t{removed}\t{generation}"),
                Err(error) => format!("CACHE_ERROR\tprune: {error}"),
            };
            native_progress(&event);
            if let Some(status) = status {
                let _ = status.send((event, None));
            }
        });
        Ok(())
    })();
    if let Err(error) = result {
        throw(&mut env, error);
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeCacheSnapshot(
    mut env: JNIEnv,
    _: JObject,
    id: jlong,
    script: JString,
    pc: jint,
    marker: jint,
    choices: JString,
    journal: JString,
    entry: JString,
    resources: JString,
    record_id: JString,
) {
    let result = (|| -> Result<(), String> {
        if pc < 0 || marker < 0 {
            return Err("negative snapshot target".into());
        }
        let target = Target {
            script: String::from(env.get_string(&script).map_err(|e| e.to_string())?),
            pc: pc as usize,
            marker: marker as u32,
            choices: String::from(env.get_string(&choices).map_err(|e| e.to_string())?),
            journal: String::from(env.get_string(&journal).map_err(|e| e.to_string())?),
            entry: String::from(env.get_string(&entry).map_err(|e| e.to_string())?),
            resources: String::from(env.get_string(&resources).map_err(|e| e.to_string())?),
            record_id: String::from(env.get_string(&record_id).map_err(|e| e.to_string())?),
        };
        let current = session().lock().map_err(|e| e.to_string())?;
        let session = current
            .as_ref()
            .filter(|session| session.id == id as u64)
            .ok_or("snapshot session no longer active")?;
        session
            .input
            .send(Input::CacheSnapshot(target))
            .map_err(|e| e.to_string())
    })();
    if let Err(error) = result {
        throw(&mut env, error);
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeSavePhase(
    mut env: JNIEnv,
    _: JObject,
    id: jlong,
    slot: jint,
    epoch: jlong,
) {
    let result = (|| -> Result<(), String> {
        let id = u64::try_from(id).map_err(|e| e.to_string())?;
        let epoch = u64::try_from(epoch).map_err(|e| e.to_string())?;
        let current = session().lock().map_err(|e| e.to_string())?;
        current
            .as_ref()
            .ok_or("No session")?
            .input
            .send(Input::SavePhase { id, slot, epoch })
            .map_err(|e| e.to_string())
    })();
    if let Err(error) = result {
        throw(&mut env, error);
    }
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeAdvanceAnimation(
    mut env: JNIEnv,
    _: JObject,
    id: jlong,
) {
    let result = (|| -> Result<(), String> {
        let id = u64::try_from(id).map_err(|e| e.to_string())?;
        let current = session().lock().map_err(|e| e.to_string())?;
        current
            .as_ref()
            .ok_or("No session")?
            .input
            .send(Input::AnimationAdvance(id))
            .map_err(|e| e.to_string())
    })();
    if let Err(e) = result {
        throw(&mut env, e);
    }
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeStop(mut env: JNIEnv, _: JObject) {
    native_progress(&format!(
        "nativeStop entered thread={:?}",
        std::thread::current().id()
    ));
    match session().lock() {
        Ok(mut current) => {
            if let Some(s) = current.take() {
                native_progress(
                    "nativeStop took active session; sending Cancel and dropping event receiver",
                );
                s.canceled.store(true, Ordering::Relaxed);
                let _ = s.input.send(Input::Cancel);
            }
        }
        Err(e) => throw(&mut env, e.to_string()),
    }
}

pub(crate) fn menu_array(
    env: &mut JNIEnv,
    buttons: Vec<advhd_probe::MenuButton>,
) -> Result<jintArray, String> {
    let mut data = vec![buttons.len() as i32];
    for button in buttons {
        data.push(button.action);
        data.extend(button.bounds);
        for sprite in [Some(button.normal), Some(button.focused), button.disabled] {
            if let Some(sprite) = sprite {
                data.extend([
                    sprite.frame.width as i32,
                    sprite.frame.height as i32,
                    sprite.x,
                    sprite.y,
                ]);
                data.extend(sprite.frame.argb);
            } else {
                data.push(0);
            }
        }
    }
    let array = env
        .new_int_array(data.len() as i32)
        .map_err(|e| e.to_string())?;
    env.set_int_array_region(&array, 0, &data)
        .map_err(|e| e.to_string())?;
    Ok(array.into_raw())
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeSettingsButtons(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    page: jint,
    effect: jint,
    skip_all: jboolean,
    read_color: jboolean,
    release_options: jint,
    click_voice: jboolean,
    draw_skip_icon: jboolean,
    secondary_button: jint,
    aspect: jint,
    cursor: jint,
    character: jint,
    data_page: jint,
    gesture_disabled: jboolean,
    fullscreen: jboolean,
    edit_mask: jint,
    play_in_background: jboolean,
    enable_pan: jboolean,
    confirm_mask: jint,
    mouse_auto_move: jboolean,
) -> jintArray {
    let result = (|| -> Result<jintArray, String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        let buttons = advhd_probe::settings_buttons(
            Path::new(&root),
            advhd_probe::SettingsButtonState {
                page: page as u8,
                effect: effect as u8,
                skip_all: skip_all != 0,
                read_color: read_color != 0,
                release_options: release_options as u8,
                click_voice: click_voice != 0,
                draw_skip_icon: draw_skip_icon != 0,
                secondary_button: secondary_button as u8,
                aspect: aspect as u8,
                cursor: cursor as u8,
                character: character as u8,
                data_page: data_page as u8,
                gesture_disabled: gesture_disabled != 0,
                fullscreen: fullscreen != 0,
                edit_mask,
                play_in_background: play_in_background != 0,
                enable_pan: enable_pan != 0,
                confirm_mask: confirm_mask as u16,
                mouse_auto_move: mouse_auto_move != 0,
            },
        )?;
        menu_array(&mut env, buttons)
    })();
    match result {
        Ok(data) => data,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeShortcutArtwork(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
) -> jintArray {
    let result = (|| -> Result<jintArray, String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        frame_array(
            &mut env,
            advhd_probe::settings_shortcut_art(Path::new(&root))?,
        )
    })();
    match result {
        Ok(value) => value,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeDataPageArtwork(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    tab: jint,
) -> jintArray {
    let result = (|| {
        let root: String = env.get_string(&root).map_err(|e| e.to_string())?.into();
        let frame = advhd_probe::settings_data_art(Path::new(&root), tab as u8)?;
        frame_array(&mut env, frame)
    })();
    match result {
        Ok(data) => data,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeDeleteAction(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    tab: jint,
    page: jint,
    action: jint,
    editing: jboolean,
    marked: jni::objects::JIntArray,
) -> jintArray {
    let result = (|| {
        let root: String = env.get_string(&root).map_err(|e| e.to_string())?.into();
        let mut indices =
            vec![0; env.get_array_length(&marked).map_err(|e| e.to_string())? as usize];
        env.get_int_array_region(&marked, 0, &mut indices)
            .map_err(|e| e.to_string())?;
        let indices: Vec<_> = indices.into_iter().map(|index| index as u32).collect();
        let result = advhd_probe::settings_delete_action(
            Path::new(&root),
            tab as u8,
            page as u8,
            action as u32,
            editing != 0,
            &indices,
        )?;
        let result: Vec<_> = result.into_iter().map(|value| value as jint).collect();
        let array = env
            .new_int_array(result.len() as jint)
            .map_err(|e| e.to_string())?;
        env.set_int_array_region(&array, 0, &result)
            .map_err(|e| e.to_string())?;
        Ok(array.into_raw())
    })();
    match result {
        Ok(data) => data,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeDataPageAction(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    tab: jint,
    page: jint,
    action: jint,
    exists: jboolean,
) -> jintArray {
    let result = (|| {
        let root: String = env.get_string(&root).map_err(|e| e.to_string())?.into();
        let [operation, number] = advhd_probe::settings_data_action(
            Path::new(&root),
            tab as u8,
            page as u8,
            action as u32,
            exists != 0,
        )?;
        let array = env.new_int_array(2).map_err(|e| e.to_string())?;
        env.set_int_array_region(&array, 0, &[operation as jint, number as jint])
            .map_err(|e| e.to_string())?;
        Ok(array.into_raw())
    })();
    match result {
        Ok(data) => data,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGestureArtwork(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
) -> jintArray {
    let result = (|| {
        let root: String = env.get_string(&root).map_err(|e| e.to_string())?.into();
        let art = advhd_probe::settings_gesture_art(Path::new(&root))?;
        let mut data = Vec::new();
        data.extend(art.palette.into_iter().flatten());
        data.extend(art.drops.into_iter().flatten());
        data.extend(art.background.argb);
        for icon in art.icons {
            data.extend([icon.width as jint, icon.height as jint]);
            data.extend(icon.argb);
        }
        let array = env
            .new_int_array(data.len() as jint)
            .map_err(|e| e.to_string())?;
        env.set_int_array_region(&array, 0, &data)
            .map_err(|e| e.to_string())?;
        Ok(array.into_raw())
    })();
    match result {
        Ok(data) => data,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGestureAssign(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    current: JIntArray,
    before: jint,
    target: jint,
    action: jint,
) -> jintArray {
    let result = (|| {
        let root: String = env.get_string(&root).map_err(|e| e.to_string())?.into();
        let mut current_data = [0; 4];
        env.get_int_array_region(&current, 0, &mut current_data)
            .map_err(|e| e.to_string())?;
        let result = advhd_probe::settings_gesture_assign(
            Path::new(&root),
            current_data.map(|value| value as u8),
            before as i8,
            target as u8,
            action as u8,
        )?;
        let array = env.new_int_array(4).map_err(|e| e.to_string())?;
        env.set_int_array_region(&array, 0, &result.map(i32::from))
            .map_err(|e| e.to_string())?;
        Ok(array.into_raw())
    })();
    match result {
        Ok(data) => data,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeSettingsPageOne(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    has_resume: jboolean,
) -> jintArray {
    let result = (|| -> Result<jintArray, String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        let frame = advhd_probe::settings_page_artwork(Path::new(&root), has_resume != 0)?;
        frame_array(&mut env, frame)
    })();
    match result {
        Ok(data) => data,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeSettingsAction(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    action: jint,
    checked: jboolean,
) -> jint {
    let result = (|| -> Result<u32, String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        advhd_probe::settings_action(Path::new(&root), action as u32, checked != 0)
    })();
    match result {
        Ok(value) => value as jint,
        Err(error) => {
            throw(&mut env, error);
            -1
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeSettingsDefaults(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
) -> jstring {
    let result = (|| -> Result<jstring, String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        let values = advhd_probe::settings_defaults(Path::new(&root))?;
        let data = values
            .into_iter()
            .map(|(key, value)| format!("{key}\t{value}"))
            .collect::<Vec<_>>()
            .join("\n");
        env.new_string(data)
            .map(|s| s.into_raw())
            .map_err(|e| e.to_string())
    })();
    match result {
        Ok(value) => value,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeSkipIndicator(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    skip_all: jboolean,
    release_at_choice: jboolean,
) -> jintArray {
    let result = (|| {
        let root: String = env.get_string(&root).map_err(|e| e.to_string())?.into();
        let mut data = Vec::new();
        for sprite in advhd_probe::settings_skip_indicator(
            Path::new(&root),
            skip_all != 0,
            release_at_choice != 0,
        )? {
            data.extend([
                sprite.x,
                sprite.y,
                sprite.frame.width as i32,
                sprite.frame.height as i32,
            ]);
            data.extend(sprite.frame.argb);
        }
        let array = env
            .new_int_array(data.len() as jint)
            .map_err(|e| e.to_string())?;
        env.set_int_array_region(&array, 0, &data)
            .map_err(|e| e.to_string())?;
        Ok(array.into_raw())
    })();
    match result {
        Ok(value) => value,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

fn current_effect_rate() -> f64 {
    advhd_probe::scene_effect_rate(EFFECT_SPEED.load(Ordering::Relaxed))
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeClickVoice(
    _: JNIEnv,
    _: JObject,
    enabled: jboolean,
) {
    CLICK_VOICE.store(enabled != 0, Ordering::Relaxed);
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeEffectSpeed(
    _: JNIEnv,
    _: JObject,
    mode: jint,
) {
    EFFECT_SPEED.store(mode as u8, Ordering::Relaxed);
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeEffectDuration(
    _: JNIEnv,
    _: JObject,
    duration: jlong,
) -> jlong {
    (duration as f64 * current_effect_rate()).round() as jlong
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeVolumeScreen(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    character: jint,
) -> jintArray {
    let result = (|| -> Result<jintArray, String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        let screen = advhd_probe::settings_volume_screen(Path::new(&root), character as u8)?;
        let mut data = vec![screen.sliders.len() as jint];
        data.extend(screen.background.argb);
        for slider in screen.sliders {
            data.push(slider.action as jint);
            data.extend(slider.hit);
            data.extend(slider.travel);
            data.extend(slider.knob.0);
            data.extend(slider.knob.1.argb);
        }
        let array = env
            .new_int_array(data.len() as jint)
            .map_err(|e| e.to_string())?;
        env.set_int_array_region(&array, 0, &data)
            .map_err(|e| e.to_string())?;
        Ok(array.into_raw())
    })();
    match result {
        Ok(data) => data,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeVolumeAction(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    action: jint,
    percent: jint,
    character: jint,
) -> jint {
    let result = (|| -> Result<u32, String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        let percent = u8::try_from(percent).map_err(|e| e.to_string())?;
        advhd_probe::settings_volume_action(
            Path::new(&root),
            action as u32,
            percent,
            character as u8,
        )
    })();
    match result {
        Ok(value) => value as jint,
        Err(error) => {
            throw(&mut env, error);
            -1
        }
    }
}

#[cfg(test)]
mod phase_tick_tests {
    use super::*;

    #[test]
    fn staged_wait_consumes_one_prepared_frame_for_restored_text_and_wait() {
        use advhd_probe::Frame;
        let composed = Frame {
            width: 2,
            height: 1,
            argb: vec![-65536, -16711936],
        };
        let raw = Frame {
            width: 2,
            height: 1,
            argb: vec![-16777216; 2],
        };
        let prepared = RefCell::new(Some(composed.clone()));
        let calls = Cell::new(0);
        let render = || {
            calls.set(calls.get() + 1);
            raw.clone()
        };
        let wait = take_prepared_scene_frame(&prepared, &render);
        let restored_text = wait.clone();
        assert_eq!(restored_text.argb, wait.argb);
        assert_eq!(wait.argb, composed.argb);
        assert!(prepared.borrow().is_none());
        assert_eq!(calls.get(), 0);
        let fallback = take_prepared_scene_frame(&prepared, &render);
        assert_eq!(fallback.argb, raw.argb);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn staged_capture_replaces_active_source_without_composing_or_replacing_target() {
        use advhd_probe::{CapturedTransition, Frame, ScenePhaseTransition};
        let source = Frame {
            width: 2,
            height: 2,
            argb: vec![-16777216; 4],
        };
        let target = Frame {
            width: 2,
            height: 2,
            argb: vec![-1; 4],
        };
        let recaptured = Frame {
            width: 2,
            height: 2,
            argb: vec![-65536, -16711936, -16776961, -256],
        };
        for replace in [false, true] {
            let progress = 0.25;
            let mut active = Some((
                CapturedTransition::VerticalCrop,
                source.clone(),
                target.clone(),
            ));
            let before =
                source.compose_transition(&target, CapturedTransition::VerticalCrop, progress);
            let mut pending = None;
            store_scene_capture(
                &recaptured,
                replace.then_some(ScenePhaseTransition::Captured { progress }),
                &mut pending,
                &mut active,
                &mut None,
            );
            let (effect, current_source, current_target) = active.as_ref().unwrap();
            assert!(matches!(effect, CapturedTransition::VerticalCrop));
            assert_eq!(current_target.argb, target.argb);
            assert_eq!(pending.as_ref().unwrap().argb, recaptured.argb);
            assert_eq!(
                current_source.argb,
                if replace {
                    &recaptured.argb
                } else {
                    &source.argb
                }
                .to_vec()
            );
            let after = current_source.compose_transition(current_target, *effect, progress);
            assert_eq!(after.argb != before.argb, replace);
            assert_eq!(
                current_source
                    .compose_transition(current_target, *effect, 1.0)
                    .argb,
                target.argb
            );
        }
    }

    #[test]
    fn scene_finalizer_runs_once_after_captured_masked_and_completion_frames() {
        use advhd_probe::{CapturedTransition, Frame, MaskedTransition};
        let old = Frame {
            width: 2,
            height: 2,
            argb: vec![-16777216, -65536, -16711936, -16776961],
        };
        let next = Frame {
            width: 2,
            height: 2,
            argb: vec![-1, -256, -65281, -16711681],
        };
        for kind in 0..4 {
            let expected = match kind {
                0 => old.compose_transition(&next, CapturedTransition::VerticalCrop, 0.25),
                1 => old.compose_masked_transition(
                    &next,
                    &[0, 85, 170, 255],
                    MaskedTransition::Fade,
                    0.5,
                ),
                _ => next.clone(),
            };
            let order = RefCell::new(Vec::new());
            let finish = |mut frame: Frame| {
                order.borrow_mut().push("finish");
                assert_eq!(
                    frame.argb, expected.argb,
                    "finalizer must receive the completed compositor output"
                );
                frame.argb.rotate_right(1);
                frame
            };
            let result = compose_and_finish_frame(
                || {
                    order.borrow_mut().push("compose");
                    match kind {
                        0 => old.compose_transition(&next, CapturedTransition::VerticalCrop, 0.25),
                        1 => old.compose_masked_transition(
                            &next,
                            &[0, 85, 170, 255],
                            MaskedTransition::Fade,
                            0.5,
                        ),
                        _ => next.clone(),
                    }
                },
                Some(&finish),
            );
            let mut transformed = expected.argb.clone();
            transformed.rotate_right(1);
            assert_eq!(result.argb, transformed);
            assert_eq!(&*order.borrow(), &["compose", "finish"]);
        }
        let calls = Cell::new(0);
        let unchanged = compose_and_finish_frame(
            || {
                calls.set(calls.get() + 1);
                old.clone()
            },
            None,
        );
        assert_eq!(unchanged.argb, old.argb);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn late_old_b_request_cannot_save_new_t_with_the_same_id() {
        let (tx, input) = mpsc::channel();
        tx.send(Input::SavePhase {
            id: 0,
            slot: 5,
            epoch: 10,
        })
        .unwrap();
        tx.send(Input::Cancel).unwrap();
        let (events_tx, events_rx) = mpsc::sync_channel(4);
        let events = QuietEvents {
            inner: events_tx,
            quiet: Cell::new(false),
            base_host_state: RefCell::new(crate::host_state::HostState::default()),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        let requests = RefCell::new(Vec::new());
        assert!(!wait_scene_tick(
            &input,
            &Cell::new(false),
            &Cell::new(None),
            &Cell::new(None),
            &FramePacing::default(),
            &events,
            &Cell::new(Some(0)),
            &Cell::new(11),
            &requests,
            Duration::from_millis(16)
        ));
        assert!(requests.borrow().is_empty());
        assert_eq!(events_rx.try_recv().unwrap().0, "PX\t5\t10");
    }

    #[test]
    fn current_epoch_can_save_the_same_numeric_wait_id() {
        let (tx, input) = mpsc::channel();
        tx.send(Input::SavePhase {
            id: 0,
            slot: 5,
            epoch: 11,
        })
        .unwrap();
        let (events_tx, events_rx) = mpsc::sync_channel(4);
        let events = QuietEvents {
            inner: events_tx,
            quiet: Cell::new(false),
            base_host_state: RefCell::new(crate::host_state::HostState::default()),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        let requests = RefCell::new(Vec::new());
        assert!(wait_scene_tick(
            &input,
            &Cell::new(false),
            &Cell::new(None),
            &Cell::new(None),
            &FramePacing::default(),
            &events,
            &Cell::new(Some(0)),
            &Cell::new(11),
            &requests,
            Duration::from_millis(16)
        ));
        assert_eq!(&*requests.borrow(), &[(0, 5, 11)]);
        assert!(matches!(events_rx.try_recv(), Err(TryRecvError::Empty)));
        assert_eq!(phase_capability_event(0, true, 11), "PS\t0\ttrue\t11");
        assert_eq!(phase_capability_event(0, false, 11), "PS\t0\tfalse");
    }

    #[test]
    fn old_text_phase_end_preserves_same_id_new_animation_checkpoint() {
        let (events_tx, events_rx) = mpsc::sync_channel(3);
        let events = QuietEvents {
            inner: events_tx,
            quiet: Cell::new(false),
            base_host_state: RefCell::new(crate::host_state::HostState::default()),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        let root = RefCell::new(None);
        let phase_id = Cell::new(Some(0));
        let parallel_id = Cell::new(None);
        let requests = RefCell::new(vec![(0, 3, 11)]);
        assert!(end_text_phase_checkpoint(
            0,
            &root,
            &phase_id,
            &parallel_id,
            &requests,
            &events
        ));
        assert_eq!(phase_id.get(), Some(0));
        assert_eq!(&*requests.borrow(), &[(0, 3, 11)]);
        assert_eq!(events_rx.try_recv().unwrap().0, "PE\t0");
        assert!(matches!(events_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn matching_text_phase_end_rejects_only_its_own_pending_saves() {
        let (events_tx, events_rx) = mpsc::sync_channel(3);
        let events = QuietEvents {
            inner: events_tx,
            quiet: Cell::new(false),
            base_host_state: RefCell::new(crate::host_state::HostState::default()),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        let root = RefCell::new(Some(("ROOT".into(), 42, 0)));
        let phase_id = Cell::new(Some(0));
        let parallel_id = Cell::new(Some(0));
        let requests = RefCell::new(vec![(0, 3, 11), (1, 4, 11)]);
        assert!(end_text_phase_checkpoint(
            0,
            &root,
            &phase_id,
            &parallel_id,
            &requests,
            &events
        ));
        assert!(root.borrow().is_none());
        assert_eq!(phase_id.get(), None);
        assert_eq!(parallel_id.get(), None);
        assert_eq!(&*requests.borrow(), &[(1, 4, 11)]);
        assert_eq!(events_rx.try_recv().unwrap().0, "PX\t3\t11");
        assert_eq!(events_rx.try_recv().unwrap().0, "PE\t0");
    }

    #[test]
    fn queued_phase_save_releases_paused_tick_without_consuming_inputs() {
        let (tx, input) = mpsc::channel();
        tx.send(Input::Advance(7)).unwrap();
        tx.send(Input::Cancel).unwrap();
        let (events_tx, _events_rx) = mpsc::sync_channel(4);
        let events = QuietEvents {
            inner: events_tx,
            quiet: Cell::new(false),
            base_host_state: RefCell::new(crate::host_state::HostState::default()),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        let foreground = Cell::new(false);
        let advance = Cell::new(None);
        let animation_advance = Cell::new(None);
        let requests = RefCell::new(vec![(7, 3, 11)]);
        assert!(wait_scene_tick(
            &input,
            &foreground,
            &advance,
            &animation_advance,
            &FramePacing::default(),
            &events,
            &Cell::new(Some(7)),
            &Cell::new(11),
            &requests,
            Duration::from_millis(16)
        ));
        assert!(!foreground.get());
        assert_eq!(&*requests.borrow(), &[(7, 3, 11)]);
        assert_eq!(advance.get(), None);
        assert!(matches!(input.try_recv(), Ok(Input::Advance(7))));
    }

    #[test]
    fn save_received_during_paused_tick_preserves_following_animation_input() {
        let (tx, input) = mpsc::channel();
        tx.send(Input::SavePhase {
            id: 9,
            slot: 4,
            epoch: 11,
        })
        .unwrap();
        tx.send(Input::AnimationAdvance(9)).unwrap();
        let (events_tx, _events_rx) = mpsc::sync_channel(4);
        let events = QuietEvents {
            inner: events_tx,
            quiet: Cell::new(false),
            base_host_state: RefCell::new(crate::host_state::HostState::default()),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        let foreground = Cell::new(false);
        let requests = RefCell::new(Vec::new());
        assert!(wait_scene_tick(
            &input,
            &foreground,
            &Cell::new(None),
            &Cell::new(None),
            &FramePacing::default(),
            &events,
            &Cell::new(Some(9)),
            &Cell::new(11),
            &requests,
            Duration::from_millis(16)
        ));
        assert!(!foreground.get());
        assert_eq!(&*requests.borrow(), &[(9, 4, 11)]);
        assert!(matches!(input.try_recv(), Ok(Input::AnimationAdvance(9))));
    }

    #[test]
    fn stale_phase_save_during_paused_tick_is_rejected_without_queueing() {
        let (tx, input) = mpsc::channel();
        tx.send(Input::SavePhase {
            id: 8,
            slot: 5,
            epoch: 11,
        })
        .unwrap();
        tx.send(Input::Cancel).unwrap();
        let (events_tx, events_rx) = mpsc::sync_channel(4);
        let events = QuietEvents {
            inner: events_tx,
            quiet: Cell::new(false),
            base_host_state: RefCell::new(crate::host_state::HostState::default()),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        let requests = RefCell::new(Vec::new());
        assert!(!wait_scene_tick(
            &input,
            &Cell::new(false),
            &Cell::new(None),
            &Cell::new(None),
            &FramePacing::default(),
            &events,
            &Cell::new(Some(9)),
            &Cell::new(11),
            &requests,
            Duration::from_millis(16)
        ));
        assert!(requests.borrow().is_empty());
        assert_eq!(events_rx.try_recv().unwrap().0, "PX\t5\t11");
    }
}
