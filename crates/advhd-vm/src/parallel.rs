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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
        let mut next = self.pending;
        if !(next.start_pc..=next.end_pc).contains(&observation.pc) {
            return Err(ParallelError::ChildPcOutsideRange {
                pc: observation.pc,
                start_pc: next.start_pc,
                end_pc: next.end_pc,
            });
        }
        next.child_pc = observation.pc;
        if next.phase == ParallelPhase::RunPrefix && next.child_pc >= next.split_pc {
            next.phase = ParallelPhase::AwaitPrefixEvents;
        }
        if next.phase == ParallelPhase::RunTail && next.child_pc >= next.end_pc {
            next.phase = ParallelPhase::AwaitTailEvents;
        }
        if next.phase == ParallelPhase::AwaitPrefixEvents && !observation.child_wait_pending {
            next.phase = ParallelPhase::RunTail;
        }
        Ok(next)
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
}
