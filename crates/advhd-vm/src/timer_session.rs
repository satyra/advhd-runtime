use std::collections::VecDeque;

use crate::{NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome, TimerBank, TimerScale};
use advhd_script::native_timers::{TimerCreateParameters, TimerWaitParameters};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TimerWait {
    pub(crate) name: Vec<u16>,
    pub(crate) accepts_input: bool,
    pub(crate) input_order: u64,
    pub(crate) input_token: u64,
}

#[derive(Default, Clone)]
pub(crate) struct TimerSession {
    bank: TimerBank,
    pub(crate) waiting: VecDeque<TimerWait>,
    events: VecDeque<Vec<u16>>,
    pub(crate) input_enabled: bool,
    next_input_token: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct TimerSettings {
    pub speed: i32,
    pub fast: bool,
}

#[derive(Debug)]
pub enum TimerError<E> {
    Session(SessionError),
    Name(E),
    NotTimer { pc: usize },
    CallbackUnsupported { pc: usize },
    MissingTimer { pc: usize, name: Vec<u16> },
    UnsupportedDuration { pc: usize, bits: u32 },
}

impl TimerSession {
    pub(crate) fn has_input_wait(&self) -> bool {
        self.waiting.iter().any(|wait| wait.accepts_input)
    }
}

impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    /// The host opts new journals into native type-2 input selection. Legacy
    /// journals keep their original animation boundaries and callback guards.
    pub fn set_timer_input_enabled(&mut self, enabled: bool) {
        self.timers.input_enabled = enabled;
    }

    pub(crate) fn first_input_timer(&self) -> Option<(usize, u64, u64)> {
        if !self.timers.input_enabled {
            return None;
        }
        self.timers
            .waiting
            .iter()
            .enumerate()
            .find(|(_, wait)| wait.accepts_input)
            .map(|(index, wait)| (index, wait.input_order, wait.input_token))
    }

    pub(crate) fn consume_input_timer(&mut self, index: usize) {
        let wait = self.timers.waiting.remove(index).unwrap();
        self.timers.bank.remove(&wait.name);
    }

    /// Single-context empty-callback subset. Name conversion and substitution
    /// are explicit host work, not an assumed UTF-8 interpretation of WS2.
    pub fn step_timer<E>(
        &mut self,
        mut resolve_name: impl FnMut(&[u8]) -> Result<Vec<u16>, E>,
        settings: TimerSettings,
    ) -> Result<ScriptStepOutcome, TimerError<E>> {
        self.validate_callback_instruction()
            .map_err(TimerError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
        {
            return self.step(|_| None).map_err(TimerError::Session);
        }
        let from = self.control.pc;
        let opcode = self.location().opcode;
        if !matches!(opcode, Some(0x11 | 0x12)) {
            return Err(TimerError::NotTimer { pc: from });
        }
        let instruction = self.control.program.instructions[self
            .control
            .program
            .index(from)
            .map_err(|e| TimerError::Session(SessionError::Control(e)))?];
        if opcode == Some(0x11) {
            let parameters = TimerCreateParameters::parse(instruction.operands)
                .expect("profile decoder validated 11 operands");
            let mut duration = parameters.duration;
            if parameters.duration_is_indirect() {
                duration = self
                    .control
                    .indirect_number(duration)
                    .map_err(|e| TimerError::Session(SessionError::Control(e)))?;
            }
            let ticks = duration * 1000.0;
            if !(0.0..2147483648.0).contains(&ticks) {
                return Err(TimerError::UnsupportedDuration {
                    pc: from,
                    bits: ticks.to_bits(),
                });
            }
            let name = resolve_name(parameters.name).map_err(TimerError::Name)?;
            self.timers.bank.create(name, ticks as u32);
        } else {
            let parameters = TimerWaitParameters::parse(instruction.operands)
                .expect("profile decoder validated 12 operands");
            if !parameters.callback.is_empty() && parameters.mode != 0xff {
                return Err(TimerError::CallbackUnsupported { pc: from });
            }
            let name = resolve_name(parameters.name).map_err(TimerError::Name)?;
            if self.timers.bank.get(&name).is_none() {
                // Native FF silently returns; other modes log a diagnostic.
                // Keep non-FF missing targets explicit at the host boundary.
                if parameters.mode != 0xff {
                    return Err(TimerError::MissingTimer { pc: from, name });
                }
            } else {
                let scale = if parameters.mode == 0xff || settings.fast {
                    Some(TimerScale::Fastest)
                } else if parameters.mode == 0 {
                    None
                } else {
                    Some(match settings.speed {
                        1 => TimerScale::Fast,
                        2 => TimerScale::Fastest,
                        _ => TimerScale::Normal,
                    })
                };
                if let Some(scale) = scale {
                    self.timers.bank.scale(&name, scale);
                }
                if parameters.mode != 0xff {
                    let accepts_input = parameters.mode != 0;
                    let input_token = if accepts_input {
                        let token = (1u64 << 62) | self.timers.next_input_token;
                        self.timers.next_input_token += 1;
                        token
                    } else {
                        0
                    };
                    self.timers.waiting.push_back(TimerWait {
                        name,
                        accepts_input,
                        // Timers occupy the gap before the next animation/text
                        // registration, without shifting legacy B/AP identities.
                        input_order: self.next_input_order,
                        input_token,
                    });
                    // Native 457380 returns a yield for a new registration.
                    // The next scheduler entry sees both old and new waits.
                    self.finish_callback_batch();
                }
            }
        }
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: instruction.next_pc,
            opcode: instruction.opcode,
        }))
    }

    pub fn timers(&self) -> &TimerBank {
        &self.timers.bank
    }

    pub fn has_pending_timer_wait(&self) -> bool {
        !self.timers.waiting.is_empty()
    }

    /// Ready callbacks bypass existing registrations for their first dispatch
    /// batch. Timers and their completion events continue running normally.
    pub fn timer_wait_blocks_dispatch(&self) -> bool {
        !self.callback_batch && self.has_pending_timer_wait()
    }

    /// Advance all timers in native pool order and enqueue their type-2 events.
    /// This does not acknowledge waits. The delta comes from the host frame loop.
    pub fn advance_timers(&mut self, delta: u32) -> usize {
        let completed = self.timers.bank.advance(delta);
        let count = completed.len();
        self.timers.events.extend(completed);
        count
    }

    /// Empty-callback event-2 matching has the same removal/return -1 path as
    /// event 6. No selected-event cleanup is performed on normal completion.
    pub fn consume_timer_events(&mut self) -> usize {
        let count = self.timers.events.len();
        for name in self.timers.events.drain(..) {
            if self
                .parallel
                .as_mut()
                .is_some_and(|parallel| parallel.complete_root_timer(&name))
            {
                continue;
            }
            if let Some(index) = self
                .timers
                .waiting
                .iter()
                .position(|wait| wait.name == name)
            {
                self.timers.waiting.remove(index);
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_name_completion_keeps_input_flag_of_next_registration_in_cloned_timelines() {
        let program = crate::NativeProgram::decode(&[], 1).unwrap();
        let mut vm =
            NativeScriptVm::new(crate::NativeControlVm::new(&program, vec![], 0).unwrap(), 0);
        vm.timers.waiting.extend([
            TimerWait {
                name: vec![116],
                accepts_input: false,
                input_order: 0,
                input_token: 1u64 << 62,
            },
            TimerWait {
                name: vec![116],
                accepts_input: true,
                input_order: 0,
                input_token: 1u64 << 62,
            },
        ]);
        vm.timers.events.push_back(vec![116]);
        let mut saved = vm.clone();
        for timeline in [&mut vm, &mut saved] {
            assert_eq!(timeline.consume_timer_events(), 1);
            assert_eq!(
                timeline.timers.waiting,
                VecDeque::from([TimerWait {
                    name: vec![116],
                    accepts_input: true,
                    input_order: 0,
                    input_token: 1u64 << 62,
                }])
            );
            assert!(timeline.timers.has_input_wait());
            timeline.timers.events.push_back(vec![116]);
            assert_eq!(timeline.consume_timer_events(), 1);
            assert!(!timeline.has_pending_timer_wait());
            assert!(!timeline.timers.has_input_wait());
        }
    }
}
