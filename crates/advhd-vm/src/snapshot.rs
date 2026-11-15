//! Owned VM state, independent of program allocation addresses.
//!
//! This is schema 1 of the Rust runtime, not the native engine save format.
//! Use a binary serde codec (the host uses bincode 1) to preserve float bits.
//! The host must bind origins to the same verified resource set and capture its
//! scene/audio/input state at the same boundary. No execution is replayed here.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{NativeControlVm, NativeProgram, NativeScriptVm};

pub const VM_SNAPSHOT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotError {
    UnsupportedVersion(u32),
    MissingProgramId,
    DuplicateProgramId(String),
    MissingProgram(String),
    OriginMismatch {
        id: String,
        expected: Option<String>,
        actual: Option<String>,
    },
    InvalidPc {
        origin: String,
        pc: usize,
    },
    InvalidCallbackDepth {
        depth: usize,
        frames: usize,
    },
    InvalidParallelRange,
}

impl std::fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VM snapshot: {self:?}")
    }
}

impl std::error::Error for SnapshotError {}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct CursorSnapshot {
    pub(crate) origin: String,
    pub(crate) pc: usize,
}

pub(crate) struct CaptureContext<'a, 'b> {
    identify: &'a mut dyn FnMut(&NativeProgram<'b>) -> Option<String>,
    programs: BTreeMap<String, usize>,
    origins: BTreeMap<String, Option<String>>,
}

impl<'b> CaptureContext<'_, 'b> {
    pub(crate) fn origin(&mut self, program: &NativeProgram<'b>) -> Result<String, SnapshotError> {
        let origin = (self.identify)(program)
            .filter(|id| !id.is_empty())
            .ok_or(SnapshotError::MissingProgramId)?;
        let identity = program as *const NativeProgram<'_> as usize;
        if self
            .programs
            .insert(origin.clone(), identity)
            .is_some_and(|old| old != identity)
        {
            return Err(SnapshotError::DuplicateProgramId(origin.clone()));
        }
        self.origins.insert(origin.clone(), program.origin.clone());
        Ok(origin.clone())
    }

    pub(crate) fn cursor(
        &mut self,
        program: &NativeProgram<'b>,
        pc: usize,
    ) -> Result<CursorSnapshot, SnapshotError> {
        let origin = self.origin(program)?;
        validate_pc(program, pc)?;
        Ok(CursorSnapshot { origin, pc })
    }

    pub(crate) fn frames(
        &mut self,
        frames: &[(&NativeProgram<'b>, usize)],
    ) -> Result<Vec<CursorSnapshot>, SnapshotError> {
        frames
            .iter()
            .map(|(program, pc)| self.cursor(program, *pc))
            .collect()
    }
}

pub(crate) struct RestoreContext<'p, 'b, R> {
    resolve: R,
    programs: BTreeMap<String, &'p NativeProgram<'b>>,
    origins: BTreeMap<String, Option<String>>,
}

impl<'p, 'b, R: FnMut(&str) -> Option<&'p NativeProgram<'b>>> RestoreContext<'p, 'b, R> {
    pub(crate) fn program(&mut self, origin: &str) -> Result<&'p NativeProgram<'b>, SnapshotError> {
        if let Some(program) = self.programs.get(origin) {
            return Ok(*program);
        }
        let expected = self
            .origins
            .get(origin)
            .ok_or_else(|| SnapshotError::MissingProgram(origin.to_owned()))?;
        let program = (self.resolve)(origin)
            .ok_or_else(|| SnapshotError::MissingProgram(origin.to_owned()))?;
        if &program.origin != expected {
            return Err(SnapshotError::OriginMismatch {
                id: origin.to_owned(),
                expected: expected.clone(),
                actual: program.origin.clone(),
            });
        }
        self.programs.insert(origin.to_owned(), program);
        Ok(program)
    }

    pub(crate) fn cursor(
        &mut self,
        cursor: &CursorSnapshot,
    ) -> Result<(&'p NativeProgram<'b>, usize), SnapshotError> {
        let program = self.program(&cursor.origin)?;
        validate_pc(program, cursor.pc)?;
        Ok((program, cursor.pc))
    }

    pub(crate) fn frames(
        &mut self,
        frames: &[CursorSnapshot],
    ) -> Result<Vec<(&'p NativeProgram<'b>, usize)>, SnapshotError> {
        frames.iter().map(|cursor| self.cursor(cursor)).collect()
    }
}

/// An instruction start or the exact terminal body boundary accepted by the VM.
/// Operand interiors and PCs outside the body are never valid continuations.
pub(crate) fn validate_pc(program: &NativeProgram<'_>, pc: usize) -> Result<(), SnapshotError> {
    program
        .index(pc)
        .map(|_| ())
        .map_err(|_| SnapshotError::InvalidPc {
            origin: program.origin.clone().unwrap_or_default(),
            pc,
        })
}

pub(crate) fn validate_callback_frames(
    depths: &[usize],
    frame_count: usize,
) -> Result<(), SnapshotError> {
    let mut previous = 0;
    for &depth in depths {
        if depth <= previous || depth > frame_count {
            return Err(SnapshotError::InvalidCallbackDepth {
                depth,
                frames: frame_count,
            });
        }
        previous = depth;
    }
    Ok(())
}

/// Complete VM-owned mutable state. Opaque fields prevent partial construction.
#[derive(Clone, Serialize, Deserialize)]
pub struct VmSnapshot {
    version: u32,
    program_origins: BTreeMap<String, Option<String>>,
    pending_text: Option<crate::TextWait>,
    callback_text_waits: std::collections::VecDeque<crate::TextWait>,
    callback_batch: bool,
    callback_frames: Vec<usize>,
    next_text_id: u64,
    next_input_order: u64,
    text_input_order: std::collections::BTreeMap<u64, u64>,
    speaker_name: Vec<u16>,
    face_name: String,
    scene_shake: Option<crate::SceneShake>,
    pna_session: crate::pna_session::PnaSession,
    named_strings: crate::NamedStrings,
    animations: crate::animation_session::AnimationSession,
    timers: crate::timer_session::TimerSession,
    transition: crate::transition_session::TransitionSession,
    control: ControlSnapshot,
    read_choices: std::collections::BTreeMap<String, std::collections::BTreeSet<u16>>,
    frames: Vec<CursorSnapshot>,
    max_depth: usize,
    shortcuts: crate::session::ShortcutState,
    parallel: Option<crate::parallel::ParallelSnapshot>,
    pending_window: Option<crate::message_window::PendingWindow>,
    next_window_id: u64,
    pending_capture: Option<crate::scene_capture::PendingCapture>,
    next_capture_id: u64,
}

#[derive(Clone, Serialize, Deserialize)]
struct ControlSnapshot {
    cursor: CursorSnapshot,
    flags: Vec<bool>,
    numbers: Vec<f32>,
}

impl VmSnapshot {
    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn capture(vm: &NativeScriptVm<'_, '_>) -> Result<Self, SnapshotError> {
        Self::capture_with_program_ids(vm, |program| program.origin.clone())
    }

    /// Supply stable, unique resource/arena IDs without changing program origins.
    /// Origins affect script semantics and are captured separately, including None.
    pub fn capture_with_program_ids<'b>(
        vm: &NativeScriptVm<'_, 'b>,
        mut identify: impl FnMut(&NativeProgram<'b>) -> Option<String>,
    ) -> Result<Self, SnapshotError> {
        let NativeScriptVm {
            pending_text,
            callback_text_waits,
            callback_batch,
            callback_frames,
            next_text_id,
            next_input_order,
            text_input_order,
            speaker_name,
            face_name,
            scene_shake,
            pna_session,
            named_strings,
            animations,
            timers,
            transition,
            control,
            read_choices,
            frames,
            max_depth,
            shortcuts,
            parallel,
            pending_window,
            next_window_id,
            pending_capture,
            next_capture_id,
        } = vm;
        let mut context = CaptureContext {
            identify: &mut identify,
            programs: BTreeMap::new(),
            origins: BTreeMap::new(),
        };
        let mut result = Self {
            version: VM_SNAPSHOT_VERSION,
            program_origins: BTreeMap::new(),
            pending_text: *pending_text,
            callback_text_waits: callback_text_waits.clone(),
            callback_batch: *callback_batch,
            callback_frames: callback_frames.clone(),
            next_text_id: *next_text_id,
            next_input_order: *next_input_order,
            text_input_order: text_input_order.clone(),
            speaker_name: speaker_name.clone(),
            face_name: face_name.clone(),
            scene_shake: scene_shake.clone(),
            pna_session: pna_session.clone(),
            named_strings: named_strings.clone(),
            animations: animations.clone(),
            timers: timers.clone(),
            transition: transition.clone(),
            control: ControlSnapshot {
                cursor: context.cursor(control.program, control.pc)?,
                flags: control.flags.clone(),
                numbers: control.numbers.clone(),
            },
            read_choices: read_choices.clone(),
            frames: context.frames(frames)?,
            max_depth: *max_depth,
            shortcuts: *shortcuts,
            parallel: parallel
                .as_ref()
                .map(|parallel| parallel.capture(&mut context))
                .transpose()?,
            pending_window: *pending_window,
            next_window_id: *next_window_id,
            pending_capture: *pending_capture,
            next_capture_id: *next_capture_id,
        };
        result.program_origins = context.origins;
        result.validate_active_state(control.program)?;
        Ok(result)
    }

    /// Resolve canonical resource/arena IDs from the host-verified resource set.
    pub fn restore<'p, 'b>(
        &self,
        resolve_origin: impl FnMut(&str) -> Option<&'p NativeProgram<'b>>,
    ) -> Result<NativeScriptVm<'p, 'b>, SnapshotError> {
        if self.version != VM_SNAPSHOT_VERSION {
            return Err(SnapshotError::UnsupportedVersion(self.version));
        }
        let mut context = RestoreContext {
            resolve: resolve_origin,
            programs: BTreeMap::new(),
            origins: self.program_origins.clone(),
        };
        let (program, pc) = context.cursor(&self.control.cursor)?;
        self.validate_active_state(program)?;
        Ok(NativeScriptVm {
            pending_text: self.pending_text,
            callback_text_waits: self.callback_text_waits.clone(),
            callback_batch: self.callback_batch,
            callback_frames: self.callback_frames.clone(),
            next_text_id: self.next_text_id,
            next_input_order: self.next_input_order,
            text_input_order: self.text_input_order.clone(),
            speaker_name: self.speaker_name.clone(),
            face_name: self.face_name.clone(),
            scene_shake: self.scene_shake.clone(),
            pna_session: self.pna_session.clone(),
            named_strings: self.named_strings.clone(),
            animations: self.animations.clone(),
            timers: self.timers.clone(),
            transition: self.transition.clone(),
            control: NativeControlVm {
                program,
                pc,
                flags: self.control.flags.clone(),
                numbers: self.control.numbers.clone(),
            },
            read_choices: self.read_choices.clone(),
            frames: context.frames(&self.frames)?,
            max_depth: self.max_depth,
            shortcuts: self.shortcuts,
            parallel: self
                .parallel
                .as_ref()
                .map(|parallel| parallel.restore(&mut context))
                .transpose()?,
            pending_window: self.pending_window,
            next_window_id: self.next_window_id,
            pending_capture: self.pending_capture,
            next_capture_id: self.next_capture_id,
        })
    }

    fn validate_active_state(&self, program: &NativeProgram<'_>) -> Result<(), SnapshotError> {
        validate_callback_frames(&self.callback_frames, self.frames.len())?;
        if let Some(pending) = self.pending_window {
            validate_pc(program, pending.next_pc)?;
        }
        if let Some(pending) = self.pending_capture {
            validate_pc(program, pending.next_pc)?;
        }
        // TextWait PCs are provenance, never execution cursors. A callback can
        // return or replace the page while older input registrations survive;
        // the original program identity is not retained by those registrations.
        // Preserve every value, without inventing a program association.
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(vm: &NativeScriptVm<'_, '_>) -> Vec<u8> {
        bincode::serialize(&VmSnapshot::capture(vm).unwrap()).unwrap()
    }

    #[test]
    fn call_timer_input_and_float_bits_survive_round_trip_and_resume() {
        let root = NativeProgram::decode(b"\x04child\0\x71", 2)
            .unwrap()
            .with_origin("ROOT".into());
        let mut body = b"\x11t\0\0".to_vec();
        body.extend(0.125f32.to_le_bytes());
        body.extend(b"\x12t\0\x01\0\x05");
        let child = NativeProgram::decode(&body, 3)
            .unwrap()
            .with_origin("CHILD".into());
        let numbers = [0x8000_0000, 0x7fc1_2345, 0x7f80_0000, 0xff80_0000]
            .map(f32::from_bits)
            .to_vec();
        let mut vm = NativeScriptVm::new(
            NativeControlVm::with_numbers(&root, vec![true, false], numbers.clone(), 0).unwrap(),
            8,
        );
        vm.step(|_| Some(&child)).unwrap();
        vm.set_timer_input_enabled(true);
        let settings = crate::TimerSettings {
            speed: 0,
            fast: false,
        };
        for _ in 0..2 {
            vm.step_timer(
                |name| Ok::<_, ()>(name.iter().map(|b| *b as u16).collect()),
                settings,
            )
            .unwrap();
        }
        vm.advance_timers(17);
        vm.named_strings
            .assign(vec![64, 65], vec![0xd800, 0, 0xffff])
            .unwrap();
        vm.speaker_name = vec![0xd800, 0xffff];
        vm.face_name = "face".into();
        vm.read_choices.insert("ROOT".into(), [2, 9].into());
        vm.set_data_disabled(true);
        vm.next_text_id = 53;
        vm.next_input_order = 88;
        vm.next_window_id = 12;
        vm.next_capture_id = 43;
        vm.scene_shake = Some(crate::SceneShake::new(1, [3.0, 7.0], 200, 16).unwrap());
        vm.scene_shake.as_mut().unwrap().advance(12);
        let encoded = bytes(&vm);
        let snapshot: VmSnapshot = bincode::deserialize(&encoded).unwrap();
        let mut restored = snapshot
            .restore(|name| match name {
                "ROOT" => Some(&root),
                "CHILD" => Some(&child),
                _ => None,
            })
            .unwrap();
        assert_eq!(bytes(&restored), encoded);
        assert_eq!(
            restored
                .control
                .numbers
                .iter()
                .map(|n| n.to_bits())
                .collect::<Vec<_>>(),
            numbers.iter().map(|n| n.to_bits()).collect::<Vec<_>>()
        );
        assert_eq!(restored.depth(), 1);
        for delta in [2, 27, 80, 30] {
            assert_eq!(vm.advance_timers(delta), restored.advance_timers(delta));
            assert_eq!(vm.consume_timer_events(), restored.consume_timer_events());
            assert_eq!(
                vm.scene_shake.as_mut().unwrap().advance(delta),
                restored.scene_shake.as_mut().unwrap().advance(delta)
            );
            assert_eq!(bytes(&vm), bytes(&restored));
        }
        assert!(!vm.has_pending_timer_wait());
        for state in [&mut vm, &mut restored] {
            state.scene_shake = None;
        }
        assert_eq!(
            format!("{:?}", vm.step(|_| None).unwrap()),
            format!("{:?}", restored.step(|_| None).unwrap())
        );
        assert_eq!(bytes(&vm), bytes(&restored));
        assert!(std::ptr::eq(restored.control.program, &root));
    }

    #[test]
    fn arena_ids_preserve_none_origins_and_reject_aliases() {
        let a = NativeProgram::decode(b"\x71", 1).unwrap();
        let b = NativeProgram::decode(b"\x71", 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&a, vec![], 0).unwrap(), 2);
        vm.frames.push((&b, 1));
        let snapshot = VmSnapshot::capture_with_program_ids(&vm, |program| {
            Some(
                if std::ptr::eq(program, &a) {
                    "call:A"
                } else {
                    "callback:A"
                }
                .into(),
            )
        })
        .unwrap();
        let restored = snapshot
            .restore(|id| match id {
                "call:A" => Some(&a),
                "callback:A" => Some(&b),
                _ => None,
            })
            .unwrap();
        assert!(std::ptr::eq(restored.control.program, &a));
        assert!(std::ptr::eq(restored.frames[0].0, &b));
        assert!(matches!(
            VmSnapshot::capture_with_program_ids(&vm, |_| Some("alias".into())),
            Err(SnapshotError::DuplicateProgramId(_))
        ));
        assert!(matches!(
            VmSnapshot::capture(&vm),
            Err(SnapshotError::MissingProgramId)
        ));
    }

    #[test]
    fn restore_rejects_wrong_resource_version_and_operand_pc() {
        let program = NativeProgram::decode(b"\x0b\0\0\x01\x71", 2)
            .unwrap()
            .with_origin("ROOT".into());
        let wrong = NativeProgram::decode(b"\x71", 1)
            .unwrap()
            .with_origin("OTHER".into());
        let mut vm =
            NativeScriptVm::new(NativeControlVm::new(&program, vec![false], 0).unwrap(), 2);
        vm.frames.push((&program, 4));
        let snapshot = VmSnapshot::capture(&vm).unwrap();
        assert!(matches!(
            snapshot.restore(|_| None),
            Err(SnapshotError::MissingProgram(_))
        ));
        assert!(matches!(
            snapshot.restore(|_| Some(&wrong)),
            Err(SnapshotError::OriginMismatch { .. })
        ));
        let mut bad = snapshot.clone();
        bad.version += 1;
        assert!(matches!(
            bad.restore(|_| Some(&program)),
            Err(SnapshotError::UnsupportedVersion(_))
        ));
        let mut bad = snapshot.clone();
        bad.control.cursor.pc = 2;
        assert!(matches!(
            bad.restore(|_| Some(&program)),
            Err(SnapshotError::InvalidPc { pc: 2, .. })
        ));
        let mut bad = snapshot.clone();
        bad.frames[0].pc = 3;
        assert!(matches!(
            bad.restore(|_| Some(&program)),
            Err(SnapshotError::InvalidPc { pc: 3, .. })
        ));
        let mut bad = snapshot;
        bad.pending_capture = Some(crate::scene_capture::PendingCapture {
            request: crate::SceneCaptureRequest { id: 9 },
            next_pc: 1,
        });
        assert!(matches!(
            bad.restore(|_| Some(&program)),
            Err(SnapshotError::InvalidPc { pc: 1, .. })
        ));
    }

    #[test]
    fn pending_requests_and_callback_registration_provenance_are_not_dropped() {
        let program = NativeProgram::decode(b"\x71", 1)
            .unwrap()
            .with_origin("ROOT".into());
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 3);
        vm.frames.push((&program, 1));
        vm.callback_frames.push(1);
        vm.callback_batch = true;
        vm.pending_text = Some(crate::TextWait {
            id: 20,
            from: 177,
            next_pc: 199,
        });
        vm.callback_text_waits.push_back(crate::TextWait {
            id: 3,
            from: 5000,
            next_pc: 5007,
        });
        vm.text_input_order = [(20, 55), (3, 11)].into();
        vm.begin_message_window(1, 0, 1).unwrap();
        vm.begin_scene_capture(0, 1).unwrap();
        vm.set_pna_input_enabled(true);
        vm.register_pna_wait(vec![1, 2], vec![3, 4], true);
        let encoded = bytes(&vm);
        let snapshot: VmSnapshot = bincode::deserialize(&encoded).unwrap();
        let restored = snapshot.restore(|_| Some(&program)).unwrap();
        assert_eq!(bytes(&restored), encoded);
        assert_eq!(restored.pending_text, vm.pending_text);
        assert_eq!(restored.callback_text_waits, vm.callback_text_waits);
        assert!(restored.has_pending_pna_wait());
    }
}
