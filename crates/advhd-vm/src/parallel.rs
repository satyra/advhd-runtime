//! Pure scheduler for the verified opcode E6 ranges of AdvHD 1.9.9.10.
//! Plans describe requested actions. Only an observed child dispatch updates
//! the cursor/phase; resource loading, event removal, and execution belong to
//! the future VM integration.

use advhd_script::native_parallel::ParallelParameters;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum ParallelContext {
    Root = 0,
    Child = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum ParallelPhase {
    AwaitRootWait = 0,
    RunPrefix = 1,
    AwaitPrefixEvents = 2,
    RunTail = 3,
    AwaitTailEvents = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParallelError {
    UnsupportedRange {
        start_pc: u32,
        split_pc: u32,
        end_pc: u32,
    },
    DifferentChildProgram,
    ChildPcOutsideRange {
        pc: u32,
        start_pc: u32,
        end_pc: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ParallelSchedule {
    start_pc: u32,
    split_pc: u32,
    end_pc: u32,
    child_pc: u32,
    phase: ParallelPhase,
    skip_override: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ParallelTickInput {
    /// Native event query 5204C0(0), after the initial root dispatch if any.
    pub root_wait_pending: bool,
    /// Native event query 5204C0(1), not the presence of any arbitrary event.
    pub child_wait_pending: bool,
    /// Either native skip-mode global 5E47C0 or 5E47C4 is nonzero.
    pub skip_active: bool,
    /// Native scene predicate 4553B0; consulted when cancelling the prefix.
    pub transition_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParallelTick {
    Idle,
    DispatchChild(ParallelDispatch),
    /// Release the child resource/call frames, then dispatch root context 0.
    /// The caller must do both in order; producing the plan does neither.
    ReleaseChildThenDispatchRoot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ParallelDispatch {
    pending: ParallelSchedule,
    /// Request native 521140 before dispatch: remove context 1 events.
    pub cancel_child_events: bool,
    /// Request native 499120 after cancellation and before dispatch.
    pub clear_active_transition: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParallelChildObservation {
    /// The same registered script must be active at this observation boundary.
    /// Synchronous child calls may execute/return within the dispatch.
    pub on_registered_script: bool,
    /// The caller has checked this is a boundary in the registered program.
    pub pc: u32,
    /// Result of the native context 1 wait query after the child dispatch.
    pub child_wait_pending: bool,
}

impl ParallelSchedule {
    /// `start_pc` is the structural next instruction after E6. Resource identity
    /// and all three instruction boundaries must be validated by the caller.
    /// This subset accepts the observed strict ordering and signed PC domain.
    pub fn new(start_pc: u32, params: ParallelParameters) -> Result<Self, ParallelError> {
        let ParallelParameters { split_pc, end_pc } = params;
        if !(start_pc < split_pc && split_pc < end_pc && end_pc <= i32::MAX as u32) {
            return Err(ParallelError::UnsupportedRange {
                start_pc,
                split_pc,
                end_pc,
            });
        }
        Ok(Self {
            start_pc,
            split_pc,
            end_pc,
            child_pc: start_pc,
            phase: ParallelPhase::AwaitRootWait,
            skip_override: false,
        })
    }

    /// Initial parent continuation from native 46BBC3, not its structural next PC.
    pub fn root_entry_pc(self) -> u32 {
        self.end_pc
    }
    pub fn child_pc(self) -> u32 {
        self.child_pc
    }
    pub fn phase(self) -> ParallelPhase {
        self.phase
    }

    /// Native 471F1F..47212A. An E6 created inside the root dispatcher allows
    /// that same root dispatch to run up to its first wait before this plan.
    pub fn plan_tick(mut self, input: ParallelTickInput) -> ParallelTick {
        match self.phase {
            ParallelPhase::AwaitTailEvents if !input.child_wait_pending => {
                return ParallelTick::ReleaseChildThenDispatchRoot;
            }
            ParallelPhase::AwaitRootWait if !input.root_wait_pending => return ParallelTick::Idle,
            _ => {}
        }
        let cancel_child_events = !input.root_wait_pending
            && matches!(
                self.phase,
                ParallelPhase::RunPrefix | ParallelPhase::AwaitPrefixEvents
            );
        if cancel_child_events {
            self.phase = ParallelPhase::RunTail;
            self.child_pc = self.split_pc;
            self.skip_override = true;
        } else if self.phase == ParallelPhase::AwaitRootWait {
            if input.skip_active {
                self.phase = ParallelPhase::RunTail;
                self.child_pc = self.split_pc;
            } else {
                self.phase = ParallelPhase::RunPrefix;
            }
        }
        ParallelTick::DispatchChild(ParallelDispatch {
            pending: self,
            cancel_child_events,
            clear_active_transition: cancel_child_events && input.transition_active,
        })
    }
}

impl ParallelDispatch {
    pub fn context(self) -> ParallelContext {
        ParallelContext::Child
    }
    pub fn pc(self) -> u32 {
        self.pending.child_pc
    }
    pub fn stop_at(self) -> u32 {
        self.pending.end_pc
    }
    /// Native dispatcher arg6: return early without an active child call frame.
    pub fn requires_call_frame(self) -> bool {
        matches!(
            self.pending.phase,
            ParallelPhase::AwaitPrefixEvents | ParallelPhase::AwaitTailEvents
        )
    }
    /// Native dispatcher arg7: temporarily override 5E47C0 with 1 if true.
    pub fn skip_override(self) -> bool {
        self.pending.skip_override
    }

    /// Native 472142..47219B. Only call after requested cleanup and child
    /// dispatch have completed. The returned state does not acknowledge events
    /// or apply effects; it records the caller's actual observation.
    pub fn observe(
        self,
        observation: ParallelChildObservation,
    ) -> Result<ParallelSchedule, ParallelError> {
        if !observation.on_registered_script {
            return Err(ParallelError::DifferentChildProgram);
        }
        let next = self.pending;
        if !(next.start_pc..=next.end_pc).contains(&observation.pc) {
            return Err(ParallelError::ChildPcOutsideRange {
                pc: observation.pc,
                start_pc: next.start_pc,
                end_pc: next.end_pc,
            });
        }
        Ok(self.observe_pc(observation.pc, observation.child_wait_pending))
    }

    /// Native phase checks use the active callback's numeric PC, even when
    /// that callback has yielded in another script body.
    fn observe_callback(
        self,
        pc: u32,
        child_wait_pending: bool,
    ) -> Result<ParallelSchedule, ParallelError> {
        if pc > i32::MAX as u32 {
            return Err(ParallelError::ChildPcOutsideRange {
                pc,
                start_pc: 0,
                end_pc: i32::MAX as u32,
            });
        }
        Ok(self.observe_pc(pc, child_wait_pending))
    }

    fn observe_pc(self, pc: u32, child_wait_pending: bool) -> ParallelSchedule {
        let mut next = self.pending;
        next.child_pc = pc;
        if next.phase == ParallelPhase::RunPrefix && next.child_pc >= next.split_pc {
            next.phase = ParallelPhase::AwaitPrefixEvents;
        }
        if next.phase == ParallelPhase::RunTail && next.child_pc >= next.end_pc {
            next.phase = ParallelPhase::AwaitTailEvents;
        }
        if next.phase == ParallelPhase::AwaitPrefixEvents && !child_wait_pending {
            next.phase = ParallelPhase::RunTail;
        }
        next
    }
}

#[derive(Clone)]
pub(crate) struct ParallelExecution<'p, 'b> {
    program: &'p crate::NativeProgram<'b>,
    // Provenance of schedule.child_pc; callbacks can yield in a different body.
    schedule_program: &'p crate::NativeProgram<'b>,
    schedule: ParallelSchedule,
    dispatch: Option<ParallelDispatch>,
    root: Option<RootCursor<'p, 'b>>,
}

#[derive(Clone)]
struct RootCursor<'p, 'b> {
    pc: usize,
    frames: Vec<(&'p crate::NativeProgram<'b>, usize)>,
    callback_frames: Vec<usize>,
    timer: std::collections::VecDeque<crate::timer_session::TimerWait>,
    text: Option<crate::TextWait>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct ParallelSnapshot {
    origin: String,
    schedule: ParallelSchedule,
    dispatch: Option<ParallelDispatch>,
    schedule_cursor: crate::snapshot::CursorSnapshot,
    dispatch_cursor: Option<crate::snapshot::CursorSnapshot>,
    root: Option<RootSnapshot>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct RootSnapshot {
    pc: usize,
    frames: Vec<crate::snapshot::CursorSnapshot>,
    callback_frames: Vec<usize>,
    timer: std::collections::VecDeque<crate::timer_session::TimerWait>,
    text: Option<crate::TextWait>,
}

impl<'b> ParallelExecution<'_, 'b> {
    pub(crate) fn capture(
        &self,
        context: &mut crate::snapshot::CaptureContext<'_, 'b>,
    ) -> Result<ParallelSnapshot, crate::SnapshotError> {
        let snapshot = ParallelSnapshot {
            origin: context.origin(self.program)?,
            schedule: self.schedule,
            dispatch: self.dispatch,
            schedule_cursor: context
                .cursor(self.schedule_program, self.schedule.child_pc as usize)?,
            dispatch_cursor: self
                .dispatch
                .map(|dispatch| {
                    let program = if dispatch.cancel_child_events
                        || self.schedule.phase == ParallelPhase::AwaitRootWait
                    {
                        self.program
                    } else {
                        self.schedule_program
                    };
                    context.cursor(program, dispatch.pending.child_pc as usize)
                })
                .transpose()?,
            root: self
                .root
                .as_ref()
                .map(|root| {
                    crate::snapshot::validate_pc(self.program, root.pc)?;
                    crate::snapshot::validate_callback_frames(
                        &root.callback_frames,
                        root.frames.len(),
                    )?;
                    Ok(RootSnapshot {
                        pc: root.pc,
                        frames: context.frames(&root.frames)?,
                        callback_frames: root.callback_frames.clone(),
                        timer: root.timer.clone(),
                        text: root.text,
                    })
                })
                .transpose()?,
        };
        snapshot.validate_ranges(self.program)?;
        Ok(snapshot)
    }
}

impl ParallelSnapshot {
    fn validate_ranges(
        &self,
        program: &crate::NativeProgram<'_>,
    ) -> Result<(), crate::SnapshotError> {
        for schedule in
            std::iter::once(self.schedule).chain(self.dispatch.map(|dispatch| dispatch.pending))
        {
            if !(schedule.start_pc < schedule.split_pc
                && schedule.split_pc < schedule.end_pc
                && schedule.end_pc <= i32::MAX as u32)
            {
                return Err(crate::SnapshotError::InvalidParallelRange);
            }
            for pc in [schedule.start_pc, schedule.split_pc, schedule.end_pc] {
                crate::snapshot::validate_pc(program, pc as usize)?;
            }
        }
        if self.schedule_cursor.pc != self.schedule.child_pc as usize {
            return Err(crate::SnapshotError::InvalidParallelRange);
        }
        if self
            .dispatch
            .map(|dispatch| dispatch.pending.child_pc as usize)
            != self.dispatch_cursor.as_ref().map(|cursor| cursor.pc)
        {
            return Err(crate::SnapshotError::InvalidParallelRange);
        }
        Ok(())
    }

    pub(crate) fn restore<'p, 'b, R: FnMut(&str) -> Option<&'p crate::NativeProgram<'b>>>(
        &self,
        context: &mut crate::snapshot::RestoreContext<'p, 'b, R>,
    ) -> Result<ParallelExecution<'p, 'b>, crate::SnapshotError> {
        let program = context.program(&self.origin)?;
        self.validate_ranges(program)?;
        let (schedule_program, _) = context.cursor(&self.schedule_cursor)?;
        if let Some(cursor) = &self.dispatch_cursor {
            context.cursor(cursor)?;
        }
        let root = self
            .root
            .as_ref()
            .map(|root| {
                crate::snapshot::validate_pc(program, root.pc)?;
                crate::snapshot::validate_callback_frames(
                    &root.callback_frames,
                    root.frames.len(),
                )?;
                Ok(RootCursor {
                    pc: root.pc,
                    frames: context.frames(&root.frames)?,
                    callback_frames: root.callback_frames.clone(),
                    timer: root.timer.clone(),
                    text: root.text,
                })
            })
            .transpose()?;
        Ok(ParallelExecution {
            program,
            schedule_program,
            schedule: self.schedule,
            dispatch: self.dispatch,
            root,
        })
    }
}

impl ParallelExecution<'_, '_> {
    pub(crate) fn complete_root_timer(&mut self, name: &[u16]) -> bool {
        if let Some(root) = &mut self.root {
            if let Some(index) = root.timer.iter().position(|wait| wait.name == name) {
                root.timer.remove(index);
                return true;
            }
        }
        false
    }
}

#[derive(Debug)]
pub enum ParallelExecutionError {
    UnsupportedContext { pc: usize },
    InvalidInstruction(crate::VmError),
    Parameters(advhd_script::native_parallel::ParallelParameterError),
    Schedule(ParallelError),
}

impl crate::NativeScriptVm<'_, '_> {
    /// The reloaded child uses the same verified immutable script body.
    /// Both cursors operate on the same control registers and scene.
    pub fn begin_parallel(&mut self) -> Result<(), ParallelExecutionError> {
        let pc = self.control.pc;
        // round110 native lifecycle: an ordinary root callback may create E6
        // while older context0 timers remain registered. Its return frame stays
        // with the root cursor; the freshly loaded child has no call frames.
        let callback_root = self.callback_batch
            && self.frames.len() == 1
            && self.callback_frames == [1]
            && self.callback_text_waits.is_empty();
        if self.parallel.is_some()
            || (!callback_root && (!self.frames.is_empty() || self.callback_active_context()))
            || (callback_root
                && (self.parallel_other_wait()
                    || self.has_pending_shake_wait()
                    || self.timers.waiting.iter().any(|wait| wait.accepts_input)))
            || self.transition.waiting
            || (!callback_root && self.parallel_wait_pending())
        {
            return Err(ParallelExecutionError::UnsupportedContext { pc });
        }
        let program = self.control.program;
        let instruction = program
            .index(pc)
            .ok()
            .and_then(|index| program.instructions.get(index))
            .filter(|instruction| instruction.opcode == 0xe6)
            .ok_or(ParallelExecutionError::UnsupportedContext { pc })?;
        let params = ParallelParameters::parse(instruction.operands)
            .map_err(ParallelExecutionError::Parameters)?;
        let start = u32::try_from(instruction.next_pc)
            .map_err(|_| ParallelExecutionError::UnsupportedContext { pc })?;
        let schedule =
            ParallelSchedule::new(start, params).map_err(ParallelExecutionError::Schedule)?;
        for target in [start, params.split_pc, params.end_pc] {
            let index = program
                .index(target as usize)
                .map_err(ParallelExecutionError::InvalidInstruction)?;
            if index == program.instructions.len() {
                return Err(ParallelExecutionError::UnsupportedContext { pc });
            }
        }
        self.control.pc = schedule.root_entry_pc() as usize;
        self.parallel = Some(ParallelExecution {
            program,
            schedule_program: program,
            schedule,
            dispatch: None,
            root: None,
        });
        Ok(())
    }

    pub fn parallel_active(&self) -> bool {
        self.parallel.is_some()
    }

    /// Context 1 has been selected and its dispatch has not yet been observed.
    pub fn parallel_child_dispatch_active(&self) -> bool {
        self.parallel
            .as_ref()
            .is_some_and(|parallel| parallel.dispatch.is_some())
    }

    /// A root message can complete while a child owns the active cursor.
    pub fn advance_parallel_root_text<H: crate::TextAdvanceHost>(
        &mut self,
        displayed: crate::TextWait,
        host: &mut H,
    ) -> Result<crate::TextAdvance, H::Error> {
        let Some(root) = self
            .parallel
            .as_mut()
            .and_then(|parallel| parallel.root.as_mut())
        else {
            return self.advance_text(displayed, host);
        };
        if root.text != Some(displayed) {
            return Ok(crate::TextAdvance::Ignored);
        }
        host.finish_unvoiced_page()?;
        root.text = None;
        self.text_input_order.remove(&displayed.id);
        Ok(crate::TextAdvance::Resumed { pc: root.pc })
    }

    pub fn parallel_wait_pending(&self) -> bool {
        self.timer_wait_blocks_dispatch()
            || self.shake_wait_blocks_dispatch()
            || self.transition.waiting
            || self.parallel_other_wait()
    }

    fn parallel_other_wait(&self) -> bool {
        self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.animations.waiting.is_some()
            || !self.pna_session.waiting.is_empty()
    }

    pub fn parallel_child_at_bound(&self) -> bool {
        self.parallel
            .as_ref()
            .and_then(|parallel| parallel.dispatch)
            .is_some_and(|dispatch| self.control.pc == dispatch.stop_at() as usize)
    }

    /// End the current dispatch batch before advancing any clocks for the next update.
    pub fn observe_parallel_batch(&mut self) -> Result<(), ParallelExecutionError> {
        let child_wait_pending = self.parallel_wait_pending();
        let callback_active = self.callback_active_context();
        let Some(parallel) = &mut self.parallel else {
            return Ok(());
        };
        if let Some(dispatch) = parallel.dispatch {
            parallel.schedule =
                if callback_active && !std::ptr::eq(self.control.program, parallel.program) {
                    dispatch.observe_callback(self.control.pc as u32, child_wait_pending)
                } else {
                    dispatch.observe(ParallelChildObservation {
                        on_registered_script: std::ptr::eq(self.control.program, parallel.program),
                        pc: self.control.pc as u32,
                        child_wait_pending,
                    })
                }
                .map_err(ParallelExecutionError::Schedule)?;
            parallel.schedule_program = self.control.program;
            parallel.dispatch = None;
        }
        Ok(())
    }

    /// Returns whether the active cursor may dispatch an instruction this update.
    /// The observed root wait is a named timer. Child waits use the existing VM
    /// handlers; cancellation of unsupported wait families is diagnosed.
    pub fn dispatch_parallel_batch(
        &mut self,
        host: &mut impl crate::TransitionHost,
    ) -> Result<bool, ParallelExecutionError> {
        self.dispatch_parallel_batch_with_skip(host, false)
    }

    /// The native scheduler checks skip once, when the root first yields to E6.
    pub fn parallel_needs_skip_decision(&self) -> bool {
        self.parallel.as_ref().is_some_and(|parallel| {
            parallel.schedule.phase() == ParallelPhase::AwaitRootWait
                && (!self.timers.waiting.is_empty() || self.pending_text.is_some())
        })
    }

    pub fn dispatch_parallel_batch_with_skip(
        &mut self,
        host: &mut impl crate::TransitionHost,
        skip_active: bool,
    ) -> Result<bool, ParallelExecutionError> {
        let pc = self.control.pc;
        let child_wait = self.parallel_wait_pending();
        let callback_ready = self.pending_pna_callback().is_some();
        let shake_wait = self.has_pending_shake_wait();
        let unsupported_cancel_wait = self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || !self.pna_session.waiting.is_empty()
            || shake_wait;
        let transition_active = self.transition_active();
        let Some(parallel) = &mut self.parallel else {
            return Ok(true);
        };
        if parallel.dispatch.is_some() {
            return Err(ParallelExecutionError::UnsupportedContext { pc });
        }
        let root_wait_pending = match &parallel.root {
            Some(root) => !root.timer.is_empty() || root.text.is_some(),
            None => !self.timers.waiting.is_empty() || self.pending_text.is_some(),
        };
        let plan = parallel.schedule.plan_tick(ParallelTickInput {
            root_wait_pending,
            child_wait_pending: parallel.root.is_some() && child_wait,
            skip_active,
            transition_active,
        });
        match plan {
            ParallelTick::Idle => {
                if child_wait {
                    return Err(ParallelExecutionError::UnsupportedContext { pc });
                }
                Ok(true)
            }
            ParallelTick::ReleaseChildThenDispatchRoot => {
                let root = parallel
                    .root
                    .take()
                    .expect("scheduled child has root cursor");
                self.control.program = parallel.program;
                self.control.pc = root.pc;
                self.frames = root.frames;
                self.callback_frames = root.callback_frames;
                self.timers.waiting = root.timer;
                self.pending_text = root.text;
                self.parallel = None;
                Ok(!self.parallel_wait_pending())
            }
            ParallelTick::DispatchChild(dispatch) => {
                let first = parallel.root.is_none();
                let unsupported_first_wait = self.pending_window.is_some()
                    || self.pending_capture.is_some()
                    || self.animations.waiting.is_some()
                    || !self.pna_session.waiting.is_empty()
                    || self.transition.waiting
                    || shake_wait;
                if dispatch.cancel_child_events
                    && !std::ptr::eq(self.control.program, parallel.program)
                {
                    // 471FA5 writes split into the current callback body. Do
                    // not silently restore the original E6 body instead.
                    for target in [dispatch.pc(), dispatch.stop_at()] {
                        self.control
                            .program
                            .index(target as usize)
                            .map_err(ParallelExecutionError::InvalidInstruction)?;
                    }
                    return Err(ParallelExecutionError::UnsupportedContext { pc });
                }
                if first && self.callback_batch
                    || first && unsupported_first_wait
                    || dispatch.cancel_child_events && unsupported_cancel_wait
                    || dispatch.cancel_child_events && !self.frames.is_empty()
                {
                    return Err(ParallelExecutionError::UnsupportedContext { pc });
                }
                if first {
                    parallel.root = Some(RootCursor {
                        pc,
                        frames: std::mem::take(&mut self.frames),
                        callback_frames: std::mem::take(&mut self.callback_frames),
                        timer: std::mem::take(&mut self.timers.waiting),
                        text: self.pending_text.take(),
                    });
                }
                if dispatch.cancel_child_events {
                    self.timers.waiting.clear();
                    // Native 521140 removes the child's registration. Layer
                    // tracks still run until the script changes the layer.
                    self.animations.cancel_wait_registrations();
                }
                if first || dispatch.cancel_child_events {
                    self.control.pc = dispatch.pc() as usize;
                }
                parallel.dispatch = Some(dispatch);
                if dispatch.clear_active_transition {
                    self.cancel_parallel_transition(host);
                }
                Ok(callback_ready
                    || (!self.parallel_wait_pending()
                        && !self.parallel_child_at_bound()
                        && (!dispatch.requires_call_frame() || !self.frames.is_empty())))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schedule() -> ParallelSchedule {
        ParallelSchedule::new(
            10879,
            ParallelParameters {
                split_pc: 11190,
                end_pc: 11613,
            },
        )
        .unwrap()
    }
    fn dispatch(schedule: ParallelSchedule, input: ParallelTickInput) -> ParallelDispatch {
        let ParallelTick::DispatchChild(dispatch) = schedule.plan_tick(input) else {
            panic!("expected child dispatch")
        };
        dispatch
    }
    fn observe(dispatch: ParallelDispatch, pc: u32, child_wait_pending: bool) -> ParallelSchedule {
        dispatch
            .observe(ParallelChildObservation {
                on_registered_script: true,
                pc,
                child_wait_pending,
            })
            .unwrap()
    }
    fn root_wait() -> ParallelTickInput {
        ParallelTickInput {
            root_wait_pending: true,
            ..Default::default()
        }
    }

    #[test]
    fn callback_observation_uses_native_numeric_phase_checks_across_bodies() {
        // round109-e6-callback-waits-oracle: callback PC 1 remains in phase1;
        // PC equal to split or end enters phase2 despite the foreign body.
        for (pc, phase) in [
            (1, ParallelPhase::RunPrefix),
            (11190, ParallelPhase::AwaitPrefixEvents),
            (11613, ParallelPhase::AwaitPrefixEvents),
        ] {
            let pending = dispatch(schedule(), root_wait());
            let observed = pending.observe_callback(pc, true).unwrap();
            assert_eq!(observed.child_pc(), pc);
            assert_eq!(observed.phase(), phase);
        }
    }

    #[test]
    fn both_observed_e6_entries_start_root_at_end_and_child_at_structural_next() {
        for (start, split_pc, end_pc) in [(10879, 11190, 11613), (11657, 12132, 12237)] {
            let initial =
                ParallelSchedule::new(start, ParallelParameters { split_pc, end_pc }).unwrap();
            assert_eq!(initial.root_entry_pc(), end_pc);
            assert_eq!(initial.child_pc(), start);
            assert_eq!(
                initial.plan_tick(ParallelTickInput::default()),
                ParallelTick::Idle
            );
            let normal = dispatch(initial, root_wait());
            assert_eq!(normal.context(), ParallelContext::Child);
            assert_eq!((normal.pc(), normal.stop_at()), (start, end_pc));
            assert!(!normal.requires_call_frame() && !normal.skip_override());
            assert_eq!(initial.phase(), ParallelPhase::AwaitRootWait);
            assert_eq!(
                observe(normal, start, false).phase(),
                ParallelPhase::RunPrefix
            );

            let skipped = dispatch(
                initial,
                ParallelTickInput {
                    skip_active: true,
                    ..root_wait()
                },
            );
            assert_eq!(skipped.pc(), split_pc);
            assert!(
                !skipped.cancel_child_events
                    && !skipped.clear_active_transition
                    && !skipped.skip_override()
            );
            assert_eq!(
                observe(skipped, end_pc, false).phase(),
                ParallelPhase::AwaitTailEvents
            );
        }
    }

    #[test]
    fn prefix_and_tail_drain_child_context_without_releasing_root_wait() {
        let initial = schedule();
        assert_eq!(
            observe(dispatch(initial, root_wait()), 11190, false).phase(),
            ParallelPhase::RunTail
        );
        let pending = observe(dispatch(initial, root_wait()), 11190, true);
        assert_eq!(pending.phase(), ParallelPhase::AwaitPrefixEvents);
        let next = dispatch(
            pending,
            ParallelTickInput {
                child_wait_pending: true,
                ..root_wait()
            },
        );
        assert_eq!(next.pc(), 11190);
        assert!(next.requires_call_frame());
        assert_eq!(observe(next, 11190, true), pending);
        let tail = observe(next, 11190, false);
        assert_eq!(tail.phase(), ParallelPhase::RunTail);
        let run_tail = dispatch(tail, root_wait());
        assert!(!run_tail.requires_call_frame());
        let finished = observe(run_tail, 11613, true);
        assert_eq!(finished.phase(), ParallelPhase::AwaitTailEvents);
        let draining = dispatch(
            finished,
            ParallelTickInput {
                child_wait_pending: true,
                ..root_wait()
            },
        );
        assert!(draining.requires_call_frame());
        assert_eq!(observe(draining, 11613, false), finished);
        assert_eq!(
            finished.plan_tick(root_wait()),
            ParallelTick::ReleaseChildThenDispatchRoot
        );
        // Constructing release does not retire the schedule.
        assert_eq!(finished.phase(), ParallelPhase::AwaitTailEvents);
    }

    #[test]
    fn drained_root_wait_cancels_child_events_before_forced_tail() {
        let initial = schedule();
        let prefix = observe(dispatch(initial, root_wait()), 11001, true);
        for transition_active in [false, true] {
            let forced = dispatch(
                prefix,
                ParallelTickInput {
                    child_wait_pending: true,
                    transition_active,
                    ..Default::default()
                },
            );
            assert_eq!((forced.pc(), forced.stop_at()), (11190, 11613));
            assert!(forced.cancel_child_events);
            assert_eq!(forced.clear_active_transition, transition_active);
            assert!(forced.skip_override());
            assert!(!forced.requires_call_frame());
            assert_eq!(prefix.child_pc(), 11001);
            assert_eq!(
                observe(forced, 11613, false).phase(),
                ParallelPhase::AwaitTailEvents
            );
        }
    }

    #[test]
    fn unknown_range_and_cross_program_observations_are_explicit_errors() {
        for (start_pc, split_pc, end_pc) in
            [(10, 10, 20), (10, 20, 20), (20, 10, 30), (1, 2, u32::MAX)]
        {
            assert_eq!(
                ParallelSchedule::new(start_pc, ParallelParameters { split_pc, end_pc }),
                Err(ParallelError::UnsupportedRange {
                    start_pc,
                    split_pc,
                    end_pc
                })
            );
        }
        let plan = dispatch(schedule(), root_wait());
        let obs = ParallelChildObservation {
            on_registered_script: false,
            pc: 10879,
            child_wait_pending: false,
        };
        assert_eq!(plan.observe(obs), Err(ParallelError::DifferentChildProgram));
        assert_eq!(
            plan.observe(ParallelChildObservation {
                on_registered_script: true,
                pc: 11614,
                ..obs
            }),
            Err(ParallelError::ChildPcOutsideRange {
                pc: 11614,
                start_pc: 10879,
                end_pc: 11613
            })
        );
    }

    #[test]
    fn one_timer_completion_cannot_remove_both_root_and_child_registration() {
        let program = crate::NativeProgram::decode(b"\x11t\0\0\0\0\0\0", 2).unwrap();
        let mut vm = crate::NativeScriptVm::new(
            crate::NativeControlVm::new(&program, vec![], 0).unwrap(),
            0,
        );
        vm.step_timer(
            |_| Ok::<_, ()>(vec![116]),
            crate::TimerSettings {
                speed: 0,
                fast: false,
            },
        )
        .unwrap();
        vm.timers
            .waiting
            .push_back(crate::timer_session::TimerWait {
                name: vec![116],
                accepts_input: true,
                input_order: 0,
                input_token: 1u64 << 62,
            });
        vm.parallel = Some(ParallelExecution {
            program: &program,
            schedule_program: &program,
            schedule: schedule(),
            dispatch: None,
            root: Some(RootCursor {
                pc: 0,
                frames: vec![],
                callback_frames: vec![],
                timer: std::collections::VecDeque::from([crate::timer_session::TimerWait {
                    name: vec![116],
                    accepts_input: false,
                    input_order: 0,
                    input_token: 1u64 << 62,
                }]),
                text: None,
            }),
        });
        assert_eq!(vm.advance_timers(0), 1);
        assert_eq!(vm.consume_timer_events(), 1);
        assert!(vm
            .parallel
            .as_ref()
            .unwrap()
            .root
            .as_ref()
            .unwrap()
            .timer
            .is_empty());
        assert!(vm.has_pending_timer_wait());
        assert!(vm.timers.waiting.front().unwrap().accepts_input);
    }

    struct NoTransition;
    impl crate::TransitionCompletionHost for NoTransition {
        fn clear_transition_capture(&mut self) {
            unreachable!()
        }
        fn has_mos(&mut self) -> bool {
            unreachable!()
        }
        fn notify_mos(&mut self, _: bool) {
            unreachable!()
        }
        fn reset_special_layers(&mut self) {
            unreachable!()
        }
    }
    impl crate::TransitionHost for NoTransition {
        type Error = ();
        fn prepare_transition_resources(&mut self) -> Result<(), ()> {
            unreachable!()
        }
        fn capture_present(&self) -> bool {
            unreachable!()
        }
        fn effect_available(&self, _: u16) -> bool {
            unreachable!()
        }
        fn select_transition(&mut self, _: u16, _: u8) -> Result<(), ()> {
            unreachable!()
        }
        fn clear_captured_layer(&mut self) {
            unreachable!()
        }
    }

    #[test]
    fn durable_parallel_cursor_keeps_program_provenance_across_callback_observation() {
        let program =
            crate::NativeProgram::decode(&[0xe6, 10, 0, 0, 0, 11, 0, 0, 0, 0x71, 0x71, 0x71], 4)
                .unwrap()
                .with_origin("PARENT".into());
        let callback = crate::NativeProgram::decode(b"\x0b\0\0\x01\x71", 2)
            .unwrap()
            .with_origin("CALLBACK".into());
        let mut vm = crate::NativeScriptVm::new(
            crate::NativeControlVm::new(&program, vec![false], 0).unwrap(),
            2,
        );
        vm.begin_parallel().unwrap();
        vm.pending_text = Some(crate::TextWait {
            id: 1,
            from: 0,
            next_pc: 11,
        });
        vm.dispatch_parallel_batch(&mut NoTransition).unwrap();
        vm.frames.push((&program, 9));
        vm.callback_frames.push(1);
        vm.control.program = &callback;
        // 4 is a callback instruction start, but inside the parent's E6 operands.
        vm.control.pc = 4;
        let resolve = |id: &str| match id {
            "PARENT" => Some(&program),
            "CALLBACK" => Some(&callback),
            _ => None,
        };
        let snapshot = crate::VmSnapshot::capture(&vm).unwrap();
        let mut restored = snapshot.restore(resolve).unwrap();
        // Before observation, schedule.child_pc still belongs to PARENT at 9.
        assert!(std::ptr::eq(
            restored.parallel.as_ref().unwrap().schedule_program,
            &program
        ));
        vm.observe_parallel_batch().unwrap();
        restored.observe_parallel_batch().unwrap();
        let encoded = bincode::serialize(&crate::VmSnapshot::capture(&restored).unwrap()).unwrap();
        assert_eq!(
            encoded,
            bincode::serialize(&crate::VmSnapshot::capture(&vm).unwrap()).unwrap()
        );
        let snapshot: crate::VmSnapshot = bincode::deserialize(&encoded).unwrap();
        let restored = snapshot.restore(resolve).unwrap();
        // After observation, the same scheduler field belongs to CALLBACK at 4.
        assert!(std::ptr::eq(
            restored.parallel.as_ref().unwrap().schedule_program,
            &callback
        ));
        assert_eq!(restored.parallel.as_ref().unwrap().schedule.child_pc, 4);
    }

    #[test]
    fn durable_snapshot_preserves_root_and_inflight_child_dispatch() {
        let program =
            crate::NativeProgram::decode(&[0xe6, 10, 0, 0, 0, 11, 0, 0, 0, 0x71, 0x71, 0x71], 4)
                .unwrap()
                .with_origin("PARALLEL".into());
        let mut vm = crate::NativeScriptVm::new(
            crate::NativeControlVm::new(&program, vec![], 0).unwrap(),
            2,
        );
        vm.begin_parallel().unwrap();
        vm.pending_text = Some(crate::TextWait {
            id: 17,
            from: 0,
            next_pc: 11,
        });
        vm.text_input_order.insert(17, 29);
        assert!(vm.dispatch_parallel_batch(&mut NoTransition).unwrap());
        let encode = |vm: &crate::NativeScriptVm<'_, '_>| {
            bincode::serialize(&crate::VmSnapshot::capture(vm).unwrap()).unwrap()
        };
        let encoded = encode(&vm);
        let snapshot: crate::VmSnapshot = bincode::deserialize(&encoded).unwrap();
        let mut restored = snapshot.restore(|_| Some(&program)).unwrap();
        assert_eq!(encode(&restored), encoded);
        assert!(restored.parallel_child_dispatch_active());
        assert_eq!(
            restored
                .parallel
                .as_ref()
                .unwrap()
                .root
                .as_ref()
                .unwrap()
                .text,
            vm.parallel.as_ref().unwrap().root.as_ref().unwrap().text
        );
        vm.observe_parallel_batch().unwrap();
        restored.observe_parallel_batch().unwrap();
        assert_eq!(encode(&vm), encode(&restored));
        assert_eq!(
            vm.dispatch_parallel_batch(&mut NoTransition).unwrap(),
            restored.dispatch_parallel_batch(&mut NoTransition).unwrap()
        );
        assert_eq!(encode(&vm), encode(&restored));
    }

    #[test]
    fn skip_dispatches_tail_instead_of_prefix_at_first_root_wait() {
        let program =
            crate::NativeProgram::decode(&[0xe6, 10, 0, 0, 0, 11, 0, 0, 0, 0x71, 0x71, 0x71], 4)
                .unwrap();
        let mut root = crate::NativeScriptVm::new(
            crate::NativeControlVm::new(&program, vec![], 0).unwrap(),
            0,
        );
        assert!(!root.parallel_needs_skip_decision());
        root.begin_parallel().unwrap();
        assert_eq!(root.location().pc, 11);
        assert!(!root.parallel_needs_skip_decision());
        root.pending_text = Some(crate::TextWait {
            id: 0,
            from: 0,
            next_pc: 11,
        });
        assert!(root.parallel_needs_skip_decision());
        let mut manual = root.clone();
        assert!(manual.dispatch_parallel_batch(&mut NoTransition).unwrap());
        assert_eq!(manual.location().pc, 9);
        assert!(root
            .dispatch_parallel_batch_with_skip(&mut NoTransition, true)
            .unwrap());
        assert_eq!(root.location().pc, 10);
        assert!(!root.parallel_needs_skip_decision());
    }

    #[test]
    fn parallel_root_timer_metadata_survives_clone_and_cursor_restore() {
        let program = crate::NativeProgram::decode(&[], 1).unwrap();
        let mut vm = crate::NativeScriptVm::new(
            crate::NativeControlVm::new(&program, vec![], 0).unwrap(),
            0,
        );
        let waits = std::collections::VecDeque::from([
            crate::timer_session::TimerWait {
                name: vec![116],
                accepts_input: false,
                input_order: 0,
                input_token: 1u64 << 62,
            },
            crate::timer_session::TimerWait {
                name: vec![116],
                accepts_input: true,
                input_order: 0,
                input_token: 1u64 << 62,
            },
        ]);
        let mut finished = schedule();
        finished.phase = ParallelPhase::AwaitTailEvents;
        vm.parallel = Some(ParallelExecution {
            program: &program,
            schedule_program: &program,
            schedule: finished,
            dispatch: None,
            root: Some(RootCursor {
                pc: 0,
                frames: vec![],
                callback_frames: vec![],
                timer: waits.clone(),
                text: None,
            }),
        });
        let mut saved = vm.clone();
        for timeline in [&mut vm, &mut saved] {
            assert!(!timeline.dispatch_parallel_batch(&mut NoTransition).unwrap());
            assert!(!timeline.parallel_active());
            assert_eq!(timeline.timers.waiting, waits);
            assert!(timeline.timers.has_input_wait());
        }
    }

    #[test]
    fn root_text_click_resumes_root_without_advancing_child_pc() {
        struct Advance(usize);
        impl crate::TextAdvanceHost for Advance {
            type Error = ();
            fn finish_unvoiced_page(&mut self) -> Result<(), Self::Error> {
                self.0 += 1;
                Ok(())
            }
        }

        let program = crate::NativeProgram::decode(b"\xff", 1).unwrap();
        let mut vm = crate::NativeScriptVm::new(
            crate::NativeControlVm::new(&program, vec![], 0).unwrap(),
            0,
        );
        let wait = crate::TextWait {
            id: 1,
            from: 13350,
            next_pc: 13351,
        };
        vm.parallel = Some(ParallelExecution {
            program: &program,
            schedule_program: &program,
            schedule: schedule(),
            dispatch: None,
            root: Some(RootCursor {
                pc: wait.next_pc,
                frames: Vec::new(),
                callback_frames: Vec::new(),
                timer: Default::default(),
                text: Some(wait),
            }),
        });
        let mut host = Advance(0);
        let stale = crate::TextWait { id: 0, ..wait };
        assert_eq!(
            vm.advance_parallel_root_text(stale, &mut host).unwrap(),
            crate::TextAdvance::Ignored
        );
        assert_eq!(
            vm.advance_parallel_root_text(wait, &mut host).unwrap(),
            crate::TextAdvance::Resumed { pc: wait.next_pc }
        );
        assert_eq!(
            vm.advance_parallel_root_text(wait, &mut host).unwrap(),
            crate::TextAdvance::Ignored
        );
        assert_eq!(host.0, 1);
        assert_eq!(vm.control().pc(), 0);
    }
}
