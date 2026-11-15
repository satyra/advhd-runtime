use crate::message_window::{MessageWindowRequest, PendingWindow};
use crate::scene_capture::{PendingCapture, SceneCaptureRequest};
use crate::{NativeControlVm, NativeProgram, StepOutcome, VmError};

#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct ShortcutState {
    gestures_disabled: bool,
    data_disabled: bool,
    disable_data_backup: bool,
}

impl ShortcutState {
    fn apply_disable_sc(&mut self, disabled: bool) {
        self.gestures_disabled = disabled;
        if disabled && !self.data_disabled {
            self.data_disabled = true;
            self.disable_data_backup = true;
        } else if !disabled && self.disable_data_backup {
            // The Lua closure calls SetGameState(10), which toggles the
            // native data flag. Its Lua backup value is retained.
            self.data_disabled = !self.data_disabled;
        }
    }
}

/// Immutable-program call subset. The host owns name resolution and script versions.
/// Clone captures all VM-owned mutable state independently. Programs remain
/// shared immutable references. This is an in-memory VM checkpoint only:
/// the host must capture/restore scene, audio, text, history and external event
/// queues at the same boundary, and retire notifications from the old timeline.
#[derive(Clone)]
pub struct NativeScriptVm<'program, 'bytes> {
    pub(crate) pending_text: Option<crate::TextWait>,
    pub(crate) callback_text_waits: std::collections::VecDeque<crate::TextWait>,
    pub(crate) callback_batch: bool,
    pub(crate) callback_frames: Vec<usize>,
    pub(crate) next_text_id: u64,
    pub(crate) next_input_order: u64,
    pub(crate) text_input_order: std::collections::BTreeMap<u64, u64>,
    pub(crate) speaker_name: Vec<u16>,
    pub(crate) face_name: String,
    pub(crate) scene_shake: Option<crate::SceneShake>,
    pub(crate) pna_session: crate::pna_session::PnaSession,
    pub(crate) named_strings: crate::NamedStrings,
    pub(crate) animations: crate::animation_session::AnimationSession,
    pub(crate) timers: crate::timer_session::TimerSession,
    pub(crate) transition: crate::transition_session::TransitionSession,
    pub(crate) control: NativeControlVm<'program, 'bytes>,
    pub(crate) read_choices: std::collections::BTreeMap<String, std::collections::BTreeSet<u16>>,
    pub(crate) frames: Vec<(&'program NativeProgram<'bytes>, usize)>,
    pub(crate) max_depth: usize,
    pub(crate) shortcuts: ShortcutState,
    pub(crate) parallel: Option<crate::parallel::ParallelExecution<'program, 'bytes>>,
    pub(crate) pending_window: Option<PendingWindow>,
    pub(crate) next_window_id: u64,
    pub(crate) pending_capture: Option<PendingCapture>,
    pub(crate) next_capture_id: u64,
}

impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    pub fn new(control: NativeControlVm<'program, 'bytes>, max_depth: usize) -> Self {
        Self {
            pending_text: None,
            callback_text_waits: Default::default(),
            callback_batch: false,
            callback_frames: Vec::new(),
            next_text_id: 0,
            next_input_order: 0,
            text_input_order: Default::default(),
            speaker_name: Vec::new(),
            face_name: String::new(),
            scene_shake: None,
            pna_session: Default::default(),
            named_strings: Default::default(),
            animations: Default::default(),
            timers: Default::default(),
            transition: Default::default(),
            control,
            read_choices: Default::default(),
            frames: Vec::new(),
            max_depth,
            shortcuts: ShortcutState::default(),
            parallel: None,
            pending_window: None,
            next_window_id: 0,
            pending_capture: None,
            next_capture_id: 0,
        }
    }

    pub fn control(&self) -> &NativeControlVm<'program, 'bytes> {
        &self.control
    }
    /// The active program identity, for a host's resource/source map. This does
    /// not change root-script origin semantics used by control transfers.
    pub fn active_program(&self) -> &'program NativeProgram<'bytes> {
        self.control.program
    }

    /// Gesture and data-action flags updated by the game's DisableSC callback.
    pub fn shortcut_restrictions(&self) -> (bool, bool) {
        (
            self.shortcuts.gestures_disabled,
            self.shortcuts.data_disabled,
        )
    }

    /// Gallery closeGallery(2) enters replay with DISABLEDATA already set.
    /// This is independent of DisableSC's gesture flag and backup toggle.
    pub fn set_data_disabled(&mut self, disabled: bool) {
        self.shortcuts.data_disabled = disabled;
    }

    pub fn depth(&self) -> usize {
        self.frames.len()
    }

    pub fn step(
        &mut self,
        resolve: impl FnMut(&[u8]) -> Option<&'program NativeProgram<'bytes>>,
    ) -> Result<ScriptStepOutcome, SessionError> {
        self.step_with_message_skip(resolve, None)
    }

    pub(crate) fn pending_dispatch_wait(&self) -> Option<ScriptStepOutcome> {
        if let Some(wait) = self.pending_text {
            Some(ScriptStepOutcome::WaitingForText(wait))
        } else if self.pna_wait_blocks_dispatch() {
            Some(ScriptStepOutcome::WaitingForPnaAnimation)
        } else if self.animation_wait_blocks_dispatch() {
            Some(ScriptStepOutcome::WaitingForAnimation)
        } else if self.shake_wait_blocks_dispatch() {
            Some(ScriptStepOutcome::WaitingForSceneShake)
        } else if self.timer_wait_blocks_dispatch() {
            Some(ScriptStepOutcome::WaitingForTimer)
        } else if self.transition_wait_blocks_dispatch() {
            Some(ScriptStepOutcome::WaitingForTransition)
        } else if let Some(pending) = self.pending_window {
            Some(ScriptStepOutcome::WaitingForMessageWindow(pending.request))
        } else {
            self.pending_capture
                .map(|pending| ScriptStepOutcome::WaitingForSceneCapture(pending.request))
        }
    }

    /// Executes the verified GetMsgSkip callback using the host's current
    /// message-skip state and dispatches the verified DisableSC subset.
    pub fn step_with_message_skip(
        &mut self,
        mut resolve: impl FnMut(&[u8]) -> Option<&'program NativeProgram<'bytes>>,
        message_skip: Option<bool>,
    ) -> Result<ScriptStepOutcome, SessionError> {
        if self.pending_text.is_none() {
            self.validate_callback_instruction()?;
        }
        if let Some(wait) = self.pending_dispatch_wait() {
            return Ok(wait);
        }
        let pc = self.control.pc;
        let position = self
            .control
            .program
            .index(pc)
            .map_err(SessionError::Control)?;
        let Some(instruction) = self.control.program.instructions.get(position) else {
            return Ok(ScriptStepOutcome::Control(StepOutcome::AtEndOfBody));
        };
        match instruction.opcode {
            0xfd if matches!(
                self.control.program.origin.as_deref(),
                Some("MAINMENU" | "REPLAY_EXE")
            ) =>
            {
                self.control.pc = instruction.next_pc;
                Ok(ScriptStepOutcome::NativeSnapshotResetRequested)
            }
            0x19 => {
                self.control.pc = instruction.next_pc;
                Ok(ScriptStepOutcome::AutoSaveRequested {
                    from: pc,
                    to: instruction.next_pc,
                    enabled: !self.shortcuts.data_disabled,
                })
            }
            0x00 if self.control.program.origin.as_deref() == Some("TITLE") => {
                self.control.pc = instruction.next_pc;
                Ok(ScriptStepOutcome::TitlePreloadRequested)
            }
            0x1d if self.control.program.origin.as_deref() == Some("TITLE")
                && instruction.operands == [0xff, 0xff] =>
            {
                self.control.pc = instruction.next_pc;
                Ok(ScriptStepOutcome::TitleMessageWindowReset)
            }
            0x1a if self.control.program.origin.as_deref() == Some("MAINMENU")
                && instruction.operands == b"openTitle\0" =>
            {
                self.control.pc = instruction.next_pc;
                Ok(ScriptStepOutcome::TitleMenuRequested)
            }
            0x1c => {
                if let (Some(skip), Some([lo, hi, 1])) = (
                    message_skip,
                    instruction.operands.strip_prefix(b"GetMsgSkip\0\0"),
                ) {
                    let index = self
                        .control
                        .flag_index(&[*lo, *hi])
                        .map_err(SessionError::Control)?;
                    self.control.flags[index] = skip;
                } else if let Some([value @ (0 | 1), 0, 1]) =
                    instruction.operands.strip_prefix(b"DisableSC\0\0")
                {
                    self.shortcuts.apply_disable_sc(*value == 1);
                } else {
                    return Err(SessionError::Control(VmError::UnsupportedOpcode {
                        pc,
                        opcode: 0x1c,
                    }));
                }
                self.control.pc = instruction.next_pc;
                Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
                    from: pc,
                    to: instruction.next_pc,
                    opcode: 0x1c,
                }))
            }
            0x71 => {
                self.named_strings.clear();
                self.control.pc = instruction.next_pc;
                Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
                    from: pc,
                    to: instruction.next_pc,
                    opcode: 0x71,
                }))
            }
            0x64 => self
                .begin_scene_capture(instruction.operands[0], instruction.next_pc)
                .map(ScriptStepOutcome::SceneCaptureRequested),
            0x16 => self
                .begin_message_window(
                    instruction.operands[0],
                    instruction.operands[1],
                    instruction.next_pc,
                )
                .map(ScriptStepOutcome::MessageWindowRequested),
            0x04 => {
                if self.frames.len() == self.max_depth {
                    return Err(SessionError::DepthLimit {
                        pc,
                        limit: self.max_depth,
                    });
                }
                // The profile decoder guarantees exactly one NUL-terminated operand.
                let name = &instruction.operands[..instruction.operands.len() - 1];
                let target = resolve(name).ok_or(SessionError::MissingTarget { pc })?;
                target.index(0).map_err(SessionError::Control)?;
                let return_pc = instruction.next_pc;
                self.frames.push((self.control.program, return_pc));
                self.control.program = target;
                self.control.pc = 0;
                Ok(ScriptStepOutcome::Called {
                    from: pc,
                    return_pc,
                })
            }
            0x07 if self.frames.is_empty() && self.parallel.is_none() => {
                let name = &instruction.operands[..instruction.operands.len() - 1];
                self.transfer_script(name, resolve)
            }
            0x05 => {
                let &(program, return_pc) =
                    self.frames.last().ok_or(SessionError::EmptyStack { pc })?;
                self.control.program = program;
                self.control.pc = return_pc;
                self.frames.pop();
                if self
                    .callback_frames
                    .last()
                    .is_some_and(|depth| *depth == self.frames.len() + 1)
                {
                    self.callback_frames.pop();
                }
                Ok(ScriptStepOutcome::Returned {
                    from: pc,
                    to: return_pc,
                })
            }
            _ => self
                .control
                .step()
                .map(ScriptStepOutcome::Control)
                .map_err(SessionError::Control),
        }
    }

    pub(crate) fn transfer_script(
        &mut self,
        name: &[u8],
        mut resolve: impl FnMut(&[u8]) -> Option<&'program NativeProgram<'bytes>>,
    ) -> Result<ScriptStepOutcome, SessionError> {
        let pc = self.control.pc;
        let target = resolve(name).ok_or(SessionError::MissingTarget { pc })?;
        target.index(0).map_err(SessionError::Control)?;
        self.control.program = target;
        self.control.pc = 0;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: 0,
            opcode: 0x07,
        }))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptStepOutcome {
    /// Original 46BEA0 clears native state17 and its string, then conditionally
    /// clears the scene capture marker. Host must apply this reset explicitly.
    NativeSnapshotResetRequested,
    AutoSaveRequested {
        from: usize,
        to: usize,
        enabled: bool,
    },
    TitlePreloadRequested,
    TitleMessageWindowReset,
    TitleMenuRequested,
    TextDispatched(crate::TextWait),
    TextArchived,
    EmptyTextPageCompleted,
    TextHistoryCleared,
    WaitingForText(crate::TextWait),
    WaitingForAnimation,
    WaitingForSceneShake,
    WaitingForPnaAnimation,
    AnimationDispatched {
        from: usize,
        to: usize,
        batch_end: bool,
    },
    WaitingForTimer,
    WaitingForTransition,
    TransitionDispatched {
        from: usize,
        to: usize,
        started: bool,
        batch_end: bool,
    },
    SceneCaptureRequested(SceneCaptureRequest),
    WaitingForSceneCapture(SceneCaptureRequest),
    MessageWindowRequested(MessageWindowRequest),
    WaitingForMessageWindow(MessageWindowRequest),
    Control(StepOutcome),
    Called {
        from: usize,
        return_pc: usize,
    },
    Returned {
        from: usize,
        to: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionError {
    UnsupportedLayerProperty { pc: usize, property: u16 },
    UnsupportedLayerOrder { pc: usize, layers: usize },
    UnsupportedLayerSelector { pc: usize },
    NoSceneCaptureRequest,
    SceneCaptureTokenMismatch { expected: u64, received: u64 },
    SceneCaptureIdsExhausted,
    UnsupportedSceneCaptureMode { pc: usize, mode: u8 },
    NoMessageWindowRequest,
    MessageWindowTokenMismatch { expected: u64, received: u64 },
    MessageWindowPhaseMismatch,
    MessageWindowIdsExhausted,
    Control(VmError),
    MissingTarget { pc: usize },
    DepthLimit { pc: usize, limit: usize },
    EmptyStack { pc: usize },
    UnsupportedCallbackContext { pc: usize },
    UnsupportedCallbackAutoRemove { pc: usize },
    UnsupportedCallbackInstruction { pc: usize, opcode: u8 },
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedLayerProperty { pc, property } => {
                write!(f, "VM at 0x{pc:X}: unsupported layer property {property}")
            }
            Self::UnsupportedLayerOrder { pc, layers } => write!(
                f,
                "VM at 0x{pc:X}: unverified layer ordering for {layers} layers"
            ),
            Self::UnsupportedLayerSelector { pc } => write!(
                f,
                "VM at 0x{pc:X}: unverified layer selector; only * is supported"
            ),
            Self::NoSceneCaptureRequest => write!(f, "no pending scene capture request"),
            Self::SceneCaptureTokenMismatch { expected, received } => write!(
                f,
                "scene capture request mismatch: expected {expected}, received {received}"
            ),
            Self::SceneCaptureIdsExhausted => write!(f, "scene capture request id space exhausted"),
            Self::UnsupportedSceneCaptureMode { pc, mode } => write!(
                f,
                "VM at 0x{pc:X}: unsupported scene capture mode 0x{mode:02X}"
            ),
            Self::NoMessageWindowRequest => write!(f, "no pending message window request"),
            Self::MessageWindowTokenMismatch { expected, received } => write!(
                f,
                "message window request mismatch: expected {expected}, received {received}"
            ),
            Self::MessageWindowPhaseMismatch => {
                write!(f, "message window event does not match pending phase")
            }
            Self::MessageWindowIdsExhausted => {
                write!(f, "message window request id space exhausted")
            }
            Self::Control(error) => error.fmt(f),
            Self::MissingTarget { pc } => write!(f, "VM at 0x{pc:X}: unresolved call target"),
            Self::DepthLimit { pc, limit } => write!(f, "VM at 0x{pc:X}: call depth limit {limit}"),
            Self::EmptyStack { pc } => write!(f, "VM at 0x{pc:X}: return with empty stack"),
            Self::UnsupportedCallbackAutoRemove { pc } => write!(
                f,
                "VM at 0x{pc:X}: AUTOREMOVE callback requires scene-aware dispatch"
            ),
            Self::UnsupportedCallbackContext { pc } => {
                write!(f, "VM at 0x{pc:X}: unverified callback wait context")
            }
            Self::UnsupportedCallbackInstruction { pc, opcode } => write!(
                f,
                "VM at 0x{pc:X}: unverified callback batch opcode 0x{opcode:02X}"
            ),
        }
    }
}

impl std::error::Error for SessionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Control(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod lua_callback_tests {
    use super::*;

    #[test]
    fn native_snapshot_reset_requires_mainmenu_and_advances_once_per_timeline() {
        let main = NativeProgram::decode(&[0xfd, 0x71], 2)
            .unwrap()
            .with_origin("MAINMENU".into());
        let control = NativeControlVm::with_numbers(&main, vec![true], vec![42.0], 0).unwrap();
        let mut vm = NativeScriptVm::new(control, 2);
        let mut before = vm.clone();
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::NativeSnapshotResetRequested
        );
        assert_eq!(vm.location().pc, 1);
        assert_eq!(before.location().pc, 0);
        assert_eq!(vm.control().flags(), &[true]);
        assert_eq!(vm.control().numbers(), &[42.0]);
        let after = vm.clone();
        assert!(matches!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::Control(StepOutcome::Advanced { opcode: 0x71, .. })
        ));
        assert_eq!(after.location().pc, 1);
        assert_eq!(
            before.step(|_| None).unwrap(),
            ScriptStepOutcome::NativeSnapshotResetRequested
        );
        for origin in [None, Some("TITLE"), Some("ANNA_1_12")] {
            let mut unrelated = NativeProgram::decode(&[0xfd], 1).unwrap();
            if let Some(origin) = origin {
                unrelated = unrelated.with_origin(origin.into());
            }
            let mut vm =
                NativeScriptVm::new(NativeControlVm::new(&unrelated, vec![], 0).unwrap(), 2);
            assert!(matches!(
                vm.step(|_| None),
                Err(SessionError::Control(VmError::UnsupportedOpcode {
                    pc: 0,
                    opcode: 0xfd
                }))
            ));
            assert_eq!(vm.location().pc, 0);
        }
    }

    #[test]
    fn replay_reset_preserves_data_restriction_and_variable_snapshot() {
        let program = NativeProgram::decode(&[0xfd, 0x19], 2)
            .unwrap()
            .with_origin("REPLAY_EXE".into());
        let mut vm = NativeScriptVm::new(
            NativeControlVm::with_numbers(&program, vec![true; 128], vec![18.0; 111], 0).unwrap(),
            2,
        );
        vm.set_data_disabled(true);
        let before = vm.clone();
        assert_eq!(vm.shortcut_restrictions(), (false, true));
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::NativeSnapshotResetRequested
        );
        assert_eq!(vm.control().numbers(), before.control().numbers());
        assert_eq!(vm.control().flags(), before.control().flags());
        assert_eq!(before.location().pc, 0);
        assert!(matches!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::AutoSaveRequested { enabled: false, .. }
        ));
    }

    #[test]
    fn native_snapshot_reset_does_not_cross_pending_waits_or_mutate_their_clone() {
        let main = NativeProgram::decode(&[0xfd, 0x71], 2)
            .unwrap()
            .with_origin("MAINMENU".into());
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&main, vec![], 0).unwrap(), 2);
        let wait = crate::TextWait {
            id: 7,
            from: 0,
            next_pc: 0,
        };
        vm.pending_text = Some(wait);
        let saved = vm.clone();
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::WaitingForText(wait)
        );
        assert_eq!(vm.location().pc, 0);
        vm.pending_text = None;
        vm.transition.waiting = true;
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::WaitingForTransition
        );
        assert_eq!(vm.location().pc, 0);
        vm.transition.waiting = false;
        let capture = vm.begin_scene_capture(0, 0).unwrap();
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::WaitingForSceneCapture(capture)
        );
        assert_eq!(vm.location().pc, 0);
        vm.scene_captured(capture.id).unwrap();
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::NativeSnapshotResetRequested
        );
        assert_eq!(vm.location().pc, 1);
        assert_eq!(saved.pending_text, Some(wait));
        assert_eq!(saved.location().pc, 0);
    }

    #[test]
    fn autosave_marker_advances_without_operands_and_obeys_data_disable() {
        let program = NativeProgram::decode(&[0x19, 0x71], 2).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::AutoSaveRequested {
                from: 0,
                to: 1,
                enabled: true
            }
        );
        assert_eq!(vm.location().pc, 1);
        let saved = vm.clone();
        vm.step(|_| None).unwrap();
        assert_eq!(vm.location().pc, 2);
        assert_eq!(saved.location().pc, 1);
        let mut disabled =
            NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
        disabled.shortcuts.data_disabled = true;
        assert_eq!(
            disabled.step(|_| None).unwrap(),
            ScriptStepOutcome::AutoSaveRequested {
                from: 0,
                to: 1,
                enabled: false
            }
        );
    }

    #[test]
    fn autosave_in_nested_call_retains_the_return_frame() {
        let root = NativeProgram::decode(b"\x04sub\0\x71", 2).unwrap();
        let sub = NativeProgram::decode(&[0x19, 0x05], 2).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![], 0).unwrap(), 2);
        vm.step(|name| (name == b"sub").then_some(&sub)).unwrap();
        assert_eq!(vm.depth(), 1);
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::AutoSaveRequested {
                from: 0,
                to: 1,
                enabled: true
            }
        );
        let saved = vm.clone();
        vm.step(|_| None).unwrap();
        assert_eq!((vm.depth(), vm.location().pc), (0, 5));
        assert_eq!((saved.depth(), saved.location().pc), (1, 1));
    }

    #[test]
    fn title_callbacks_are_limited_to_the_verified_root_and_arguments() {
        let title = NativeProgram::decode(&[0, 0x1d, 0xff, 0xff], 4)
            .unwrap()
            .with_origin("TITLE".into());
        let menu = NativeProgram::decode(b"\x1aopenTitle\0", 4)
            .unwrap()
            .with_origin("MAINMENU".into());
        let unrelated = NativeProgram::decode(b"\x1aopenTitle\0", 4).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&title, vec![], 0).unwrap(), 2);
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::TitlePreloadRequested
        );
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::TitleMessageWindowReset
        );
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&menu, vec![], 0).unwrap(), 2);
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::TitleMenuRequested
        );
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&unrelated, vec![], 0).unwrap(), 2);
        assert!(matches!(
            vm.step(|_| None),
            Err(SessionError::Control(VmError::UnsupportedOpcode {
                opcode: 0x1a,
                ..
            }))
        ));
        assert_eq!(vm.control().pc(), 0);
    }

    #[test]
    fn verified_callback_writes_the_flag_consumed_by_the_following_branch() {
        let bytes = b"\x1cGetMsgSkip\0\0\xe7\x03\x01\x01\x02\xe7\x03\0\0\x80\x3f\x21\0\0\0\x22\0\0\0\xff\xff\xff";
        let program = NativeProgram::decode(bytes, 8).unwrap();
        for skip in [false, true] {
            let mut flags = vec![false; 1000];
            flags[999] = !skip;
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, flags, 0).unwrap(), 1);
            assert!(vm.step(|_| None).is_err());
            assert_eq!(vm.control().pc(), 0);
            vm.step_with_message_skip(|_| None, Some(skip)).unwrap();
            assert_eq!(vm.control().flags()[999], skip);
            vm.step(|_| None).unwrap();
            assert_eq!(vm.control().pc(), if skip { 32 } else { 33 });
        }
    }

    #[test]
    fn disable_sc_preserves_native_gesture_and_data_toggle_state() {
        let bytes =
            b"\x1cDisableSC\0\0\x01\0\x01\x1cDisableSC\0\0\x01\0\x01\x1cDisableSC\0\0\0\0\x01\xff";
        let program = NativeProgram::decode(bytes, 8).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        for (gesture, data) in [(true, true), (true, true), (false, false)] {
            vm.step(|_| None).unwrap();
            assert_eq!(vm.shortcuts.gestures_disabled, gesture);
            assert_eq!(vm.shortcuts.data_disabled, data);
        }
        assert!(vm.shortcuts.disable_data_backup);
    }

    #[test]
    fn clear_named_strings_keeps_number_and_flag_state() {
        let program = NativeProgram::decode(b"\x71\xff", 2).unwrap();
        let control = NativeControlVm::with_numbers(&program, vec![true], vec![42.0], 0).unwrap();
        let mut vm = NativeScriptVm::new(control, 1);
        vm.named_strings.assign(vec![64, 65], vec![66]).unwrap();
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::Control(StepOutcome::Advanced {
                from: 0,
                to: 1,
                opcode: 0x71,
            })
        );
        assert!(vm.named_strings().is_empty());
        assert!(vm.named_strings().dirty());
        assert_eq!(vm.control().flags(), &[true]);
        assert_eq!(vm.control().numbers(), &[42.0]);
    }

    #[test]
    fn root_script_replacement_preserves_state_without_a_return_frame() {
        let source = NativeProgram::decode(b"\x07CO_02\0\xff", 4).unwrap();
        let target = NativeProgram::decode(b"\xff", 4)
            .unwrap()
            .with_origin("CO_02".into());
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&source, vec![true], 0).unwrap(), 1);
        assert!(vm.step(|_| None).is_err());
        assert_eq!(vm.control().pc(), 0);
        vm.step(|name| (name == b"CO_02").then_some(&target))
            .unwrap();
        assert_eq!(vm.location().origin, Some("CO_02"));
        assert_eq!(vm.depth(), 0);
        assert_eq!(vm.control().flags(), &[true]);
    }
}
