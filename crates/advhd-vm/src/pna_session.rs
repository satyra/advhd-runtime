use crate::{
    GraphicKind, GraphicsHost, NamedStringError, NativeScriptVm, PnaPlayError, SceneState,
    ScriptStepOutcome, SessionError, StandardGraphic, StepOutcome, StringLimits, StringMode,
};
use advhd_script::native_pna::PnaPlayParameters;
use std::collections::VecDeque;

/// Validates referenced child records and initializes them up front for eager
/// playback. Deferred playback initializes selected children during presentation.
/// Return measured preparation ticks, which the native startup adds to its delay.
pub trait PnaAnimationHost: GraphicsHost {
    fn prepare_pna_frames(
        &mut self,
        payload: &mut Self::Payload,
        frames: &[i16],
        deferred: bool,
    ) -> Result<u32, Self::Error>;
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct PnaEvent {
    layer: Vec<u16>,
    animation: Vec<u16>,
}
#[derive(Clone)]
pub(crate) struct PnaWait {
    registration: u64,
    event: PnaEvent,
    accepts_input: bool,
    input_order: u64,
    input_token: u64,
}
/// A nonempty 52 callback is a fixed native kind-2 registration, independent
/// of the playback mode. Its target is already decoded in resource-string mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PnaCallback {
    registration: u64,
    event: PnaEvent,
    pub(crate) target: Vec<u16>,
    ready: bool,
}
#[derive(Default, Clone)]
pub(crate) struct PnaSession {
    pub(crate) waiting: VecDeque<PnaWait>,
    events: VecDeque<PnaEvent>,
    callbacks: Vec<PnaCallback>,
    next_registration: u64,
    pub(crate) input_enabled: bool,
}
impl PnaSession {
    pub(crate) fn has_input_wait(&self) -> bool {
        self.waiting.iter().any(|wait| wait.accepts_input)
    }

    pub(crate) fn has_callbacks(&self) -> bool {
        !self.callbacks.is_empty()
    }

    pub(crate) fn cancel_layer_registrations(&mut self, selector: &[u16]) {
        self.waiting.retain(|wait| wait.event.layer != selector);
        self.callbacks
            .retain(|callback| callback.event.layer != selector);
    }

    pub(crate) fn ready_callback(&self) -> Option<&PnaCallback> {
        self.callbacks.iter().find(|callback| callback.ready)
    }

    /// Call only after successful dispatch. Reading a ready registration does
    /// not consume it, including when the host cannot resolve its script.
    pub(crate) fn remove_ready_callback(&mut self) -> Option<PnaCallback> {
        let index = self.callbacks.iter().position(|callback| callback.ready)?;
        Some(self.callbacks.remove(index))
    }
}
#[derive(Debug)]
pub enum PnaPlaybackError<E> {
    Session(SessionError),
    Host(E),
    Name(NamedStringError),
    Play(PnaPlayError),
    NotPlayback { pc: usize },
}
impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    /// Opt new journals into native type-10 input selection and ordering.
    pub fn set_pna_input_enabled(&mut self, enabled: bool) {
        self.pna_session.input_enabled = enabled;
    }

    pub(crate) fn register_pna_wait(
        &mut self,
        layer: Vec<u16>,
        animation: Vec<u16>,
        accepts_input: bool,
    ) {
        self.pna_session.waiting.push_back(PnaWait {
            registration: self.pna_session.next_registration,
            event: PnaEvent { layer, animation },
            accepts_input,
            input_order: self.next_input_order,
            input_token: (1u64 << 61) | self.pna_session.next_registration,
        });
        self.pna_session.next_registration += 1;
        // Legacy journals retain their original animation and text identities.
        if self.pna_session.input_enabled && accepts_input {
            self.next_input_order += 1;
        }
    }

    pub(crate) fn first_input_pna(&self) -> Option<(usize, u64, u64)> {
        if !self.pna_session.input_enabled {
            return None;
        }
        self.pna_session
            .waiting
            .iter()
            .enumerate()
            .find(|(_, wait)| wait.accepts_input)
            .map(|(index, wait)| (index, wait.input_order, wait.input_token))
    }

    pub(crate) fn consume_input_pna(&mut self, index: usize) {
        // The native selected caller has no type-10 playback cleanup.
        self.pna_session.waiting.remove(index).unwrap();
    }

    /// Nonnegative duration, non-repeating playback, modes 0 through 2 for
    /// empty callbacks or 0 through 3 for nonempty callbacks, and keys without
    /// per-key transitions. Other branches remain explicit errors. The renderer
    /// reads the track's current_frame state; callback execution is separate.
    pub fn step_pna_playback<H: PnaAnimationHost, S>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<H::Payload>, S>,
        host: &mut H,
        limits: StringLimits,
        first_tick_cap: u32,
    ) -> Result<ScriptStepOutcome, PnaPlaybackError<H::Error>> {
        self.validate_callback_instruction()
            .map_err(PnaPlaybackError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
        {
            return self.step(|_| None).map_err(PnaPlaybackError::Session);
        }
        let from = self.control.pc;
        if self.location().opcode != Some(0x52) {
            return Err(PnaPlaybackError::NotPlayback { pc: from });
        }
        let index = self
            .control
            .program
            .index(from)
            .map_err(|e| PnaPlaybackError::Session(SessionError::Control(e)))?;
        let i = self.control.program.instructions[index];
        let p = PnaPlayParameters::parse(i.operands).expect("validated 52 layout");
        if p.repeats != 0 || p.mode > 3 {
            return Err(PnaPlaybackError::Play(PnaPlayError::UnsupportedParameters));
        }
        let ticks = |value: f32| {
            let scaled = value * 1000.0;
            if value.is_finite() && value >= 0.0 && scaled < 2147483648.0 {
                Ok(scaled.trunc() as u32)
            } else {
                Err(PnaPlaybackError::Play(PnaPlayError::UnsupportedParameters))
            }
        };
        let duration = ticks(p.duration)?;
        let delay = ticks(p.delay)?;
        let layer = host
            .decode_layer_name(p.layer)
            .map_err(PnaPlaybackError::Host)?;
        let animation = host
            .decode_layer_name(p.animation)
            .map_err(PnaPlaybackError::Host)?;
        let layer = self
            .named_strings
            .resolve(&layer, StringMode::Expanded, limits)
            .map_err(PnaPlaybackError::Name)?;
        let animation = self
            .named_strings
            .resolve(&animation, StringMode::Expanded, limits)
            .map_err(PnaPlaybackError::Name)?;
        let callback = if p.callback.is_empty() {
            None
        } else {
            let target = host
                .decode_layer_name(p.callback)
                .map_err(PnaPlaybackError::Host)?;
            let target = self
                .named_strings
                .resolve(&target, StringMode::Resource, limits)
                .map_err(PnaPlaybackError::Name)?;
            (!target.is_empty()).then_some(target)
        };
        // Original scheduler permits a new input-accepting type10 wait in a
        // callback batch. Legacy replay profiles have no type0 input contract.
        let callback_wait_mode = p.mode == 1 || (p.mode == 2 && self.pna_session.input_enabled);
        if self.callback_active_context() && (callback.is_some() || !callback_wait_mode) {
            return Err(PnaPlaybackError::Play(PnaPlayError::UnsupportedParameters));
        }
        if callback.is_none() && p.mode == 3 {
            return Err(PnaPlaybackError::Play(PnaPlayError::UnsupportedParameters));
        }
        if let Some(object) = scene
            .layers
            .get_mut(&layer)
            .filter(|o| o.payload.kind == GraphicKind::Pna)
        {
            let graphic = &mut object.payload;
            let bank = graphic.pna.as_mut().expect("type 2 owns animation bank");
            let frames = bank
                .check_play(&animation)
                .map_err(PnaPlaybackError::Play)?;
            let elapsed = host
                .prepare_pna_frames(&mut graphic.payload, frames, frames.len() >= 15)
                .map_err(PnaPlaybackError::Host)?;
            bank.play_once(
                &animation,
                duration,
                delay.wrapping_add(elapsed),
                first_tick_cap,
            )
            .map_err(PnaPlaybackError::Play)?;
            if let Some(target) = callback {
                self.pna_session.callbacks.push(PnaCallback {
                    registration: self.pna_session.next_registration,
                    event: PnaEvent { layer, animation },
                    target,
                    ready: false,
                });
                self.pna_session.next_registration += 1;
            } else if p.mode != 0 {
                self.register_pna_wait(layer, animation, p.mode == 2);
                self.finish_callback_batch();
                self.control.pc = i.next_pc;
                return Ok(ScriptStepOutcome::AnimationDispatched {
                    from,
                    to: i.next_pc,
                    batch_end: true,
                });
            }
        }
        self.control.pc = i.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: i.next_pc,
            opcode: 0x52,
        }))
    }
    /// Normal layer update: disabled layers do not advance their PNA manager.
    /// Events come from the clock transition, never from a host acknowledgement.
    pub fn advance_pna_animations<P, S>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<P>, S>,
        delta: u32,
    ) -> usize {
        let mut count = 0;
        for name in &scene.order {
            let graphic = &mut scene.layers.get_mut(name).unwrap().payload;
            if !graphic.enabled {
                continue;
            }
            if let Some(bank) = &mut graphic.pna {
                for animation in bank.advance(delta) {
                    self.pna_session.events.push_back(PnaEvent {
                        layer: name.clone(),
                        animation,
                    });
                    count += 1;
                }
            }
        }
        count
    }
    /// Original type 10 matches both names, ignoring event context. Its normal
    /// dispatcher has no type-specific cleanup. As in the native dispatcher,
    /// drain completion events before starting the next batch of script steps.
    pub fn consume_pna_events(&mut self) -> usize {
        let mut count = 0;
        while let Some(event) = self.pna_session.events.pop_front() {
            let callback = self
                .pna_session
                .callbacks
                .iter_mut()
                .find(|callback| callback.event == event);
            let wait = self
                .pna_session
                .waiting
                .iter()
                .position(|wait| wait.event == event);
            if wait.is_some_and(|index| {
                let wait = &self.pna_session.waiting[index];
                callback
                    .as_ref()
                    .is_none_or(|callback| wait.registration < callback.registration)
            }) {
                self.pna_session.waiting.remove(wait.unwrap());
            } else if let Some(callback) = callback {
                callback.ready = true;
            }
            count += 1;
        }
        count
    }

    /// Includes registrations whose completion event has not arrived yet.
    pub fn has_pna_callbacks(&self) -> bool {
        self.pna_session.has_callbacks()
    }

    /// Observe the first ready callback in registration order without consuming
    /// it. The tuple is (resource-mode target, layer, animation). AUTOREMOVE
    /// remains a distinct target; this accessor does not execute any callback.
    pub fn pending_pna_callback(&self) -> Option<(&[u16], &[u16], &[u16])> {
        self.pna_session.ready_callback().map(|callback| {
            (
                callback.target.as_slice(),
                callback.event.layer.as_slice(),
                callback.event.animation.as_slice(),
            )
        })
    }

    /// Reports live PNA registrations, including those bypassed by a callback batch.
    pub fn has_pending_pna_wait(&self) -> bool {
        !self.pna_session.waiting.is_empty()
    }

    /// Ready callbacks bypass old registrations until the next script yield.
    pub fn pna_wait_blocks_dispatch(&self) -> bool {
        !self.callback_batch && self.has_pending_pna_wait()
    }

    /// Type 0 releases the first input-accepting PNA registration. Playback continues.
    pub fn dispatch_pna_input_event(&mut self, kind: u32) -> bool {
        if kind == 0 {
            if let Some(index) = self
                .pna_session
                .waiting
                .iter()
                .position(|wait| wait.accepts_input)
            {
                self.pna_session.waiting.remove(index);
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NativeControlVm, NativeProgram};
    #[test]
    fn native_type10_matches_names_and_ignores_context() {
        let p = NativeProgram::decode(&[], 1).unwrap();
        for line in include_str!("../../../tests/compatibility/ws2-pna-match-evidence.txt").lines()
        {
            let v: Vec<u32> = line
                .split_whitespace()
                .map(|s| s.parse().unwrap())
                .collect();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 1);
            vm.pna_session.waiting.push_back(PnaWait {
                registration: 0,
                event: PnaEvent {
                    layer: vec![1],
                    animation: vec![2],
                },
                accepts_input: true,
                input_order: 0,
                input_token: 1u64 << 61,
            });
            vm.pna_session.events.push_back(PnaEvent {
                layer: vec![if v[0] == 1 { 1 } else { 3 }],
                animation: vec![if v[1] == 1 { 2 } else { 3 }],
            });
            assert_eq!(vm.consume_pna_events(), 1);
            assert_eq!(u32::from(!vm.pna_session.waiting.is_empty()), v[3]);
            assert_eq!(vm.consume_pna_events(), 0);
        }
    }
    #[test]
    fn ready_callbacks_keep_registration_order_and_consume_only_on_success() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        for (layer, animation, target) in [(1, 2, 10), (3, 4, 20)] {
            vm.pna_session.callbacks.push(PnaCallback {
                registration: target,
                event: PnaEvent {
                    layer: vec![layer],
                    animation: vec![animation],
                },
                target: vec![target as u16],
                ready: false,
            });
        }
        // The second registration completes first; then the first becomes ready.
        for (layer, animation) in [(3, 4), (1, 99), (99, 2), (1, 2), (1, 2)] {
            vm.pna_session.events.push_back(PnaEvent {
                layer: vec![layer],
                animation: vec![animation],
            });
        }
        assert_eq!(vm.consume_pna_events(), 5);
        assert_eq!(vm.pending_pna_callback().unwrap().0, [10]);
        // A failed resolver only observes the registration and cannot consume it.
        let mut saved = vm.clone();
        assert_eq!(vm.pending_pna_callback(), saved.pending_pna_callback());
        assert_eq!(vm.pna_session.remove_ready_callback().unwrap().target, [10]);
        assert_eq!(vm.pna_session.remove_ready_callback().unwrap().target, [20]);
        assert!(vm.pending_pna_callback().is_none());
        assert_eq!(
            saved.pna_session.remove_ready_callback().unwrap().target,
            [10]
        );
        assert_eq!(saved.pending_pna_callback().unwrap().0, [20]);
    }
    #[test]
    fn ready_callback_rejects_input_timer_without_consuming_and_enters_after_completion() {
        for (mode, enabled) in [(0, false), (1, false), (1, true)] {
            let mut bytes = b"\x11t\0\0\0\0\0\0\x12t\0".to_vec();
            bytes.extend([mode, 0, 5]);
            let program = NativeProgram::decode(&bytes, 3).unwrap();
            let target = NativeProgram::decode(&[5], 2).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            vm.set_timer_input_enabled(enabled);
            let settings = crate::TimerSettings {
                speed: 0,
                fast: false,
            };
            vm.step_timer(|_| Ok::<_, ()>(vec![116]), settings).unwrap();
            vm.step_timer(|_| Ok::<_, ()>(vec![116]), settings).unwrap();
            assert_eq!(vm.timers.waiting.front().unwrap().accepts_input, mode != 0);
            vm.pna_session.callbacks.push(PnaCallback {
                registration: 0,
                event: PnaEvent {
                    layer: vec![1],
                    animation: vec![2],
                },
                target: vec![10],
                ready: true,
            });
            let pc = vm.location().pc;
            let saved = vm.clone();
            if mode == 1 && !enabled {
                assert_eq!(
                    vm.dispatch_ready_pna_callback(|_| panic!("rejected before resolver")),
                    Err(SessionError::UnsupportedCallbackContext { pc })
                );
                assert_eq!(vm.location().pc, pc);
                assert_eq!(vm.depth(), 0);
                assert_eq!(vm.timers.waiting, saved.timers.waiting);
                assert_eq!(vm.pending_pna_callback(), saved.pending_pna_callback());
                assert_eq!(vm.advance_timers(0), 1);
                assert_eq!(vm.consume_timer_events(), 1);
                assert!(!vm.timers.has_input_wait());
            }
            assert!(matches!(
                vm.dispatch_ready_pna_callback(|_| Some(&target)).unwrap(),
                crate::PnaCallbackDispatch::Called { .. }
            ));
            assert!(vm.pending_pna_callback().is_none());
            assert_eq!(vm.has_pending_timer_wait(), mode == 0 || enabled);
        }
    }

    #[test]
    fn one_completion_marks_only_first_matching_registration() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let event = PnaEvent {
            layer: vec![1],
            animation: vec![2],
        };
        for registration in 0..2 {
            vm.pna_session.callbacks.push(PnaCallback {
                registration,
                event: event.clone(),
                target: vec![registration as u16],
                ready: false,
            });
        }
        for _ in 0..2 {
            vm.pna_session.events.push_back(event.clone());
            vm.consume_pna_events();
            assert_eq!(
                vm.pna_session
                    .callbacks
                    .iter()
                    .map(|c| c.ready)
                    .collect::<Vec<_>>(),
                [true, false]
            );
        }
        vm.pna_session.remove_ready_callback();
        assert!(vm.pending_pna_callback().is_none());
        vm.pna_session.events.push_back(event);
        vm.consume_pna_events();
        assert_eq!(vm.pending_pna_callback().unwrap().0, [1]);
    }

    #[test]
    fn blocking_and_callback_registrations_share_matching_order() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let event = PnaEvent {
            layer: vec![1],
            animation: vec![2],
        };
        for wait_first in [false, true] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            vm.pna_session.waiting.push_back(PnaWait {
                registration: u64::from(!wait_first),
                event: event.clone(),
                accepts_input: false,
                input_order: 0,
                input_token: 1u64 << 61,
            });
            vm.pna_session.callbacks.push(PnaCallback {
                registration: u64::from(wait_first),
                event: event.clone(),
                target: vec![10],
                ready: false,
            });
            vm.pna_session.events.push_back(event.clone());
            vm.consume_pna_events();
            assert_eq!(vm.pna_session.waiting.is_empty(), wait_first);
            assert_eq!(vm.pending_pna_callback().is_none(), wait_first);
        }
    }
    #[test]
    fn autoremove_clears_same_layer_registrations_then_rescans_first_ready() {
        use std::{cell::RefCell, rc::Rc};
        struct Resource(u16, Rc<RefCell<Vec<u16>>>);
        impl Drop for Resource {
            fn drop(&mut self) {
                self.1.borrow_mut().push(self.0);
            }
        }
        let program = NativeProgram::decode(&[], 1).unwrap();
        for same_layer in [false, true] {
            for second_ready in [false, true] {
                let mut vm =
                    NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
                for (registration, layer, target, ready) in [
                    (0, b'a', "AUTOREMOVE", true),
                    (
                        1,
                        if same_layer { b'a' } else { b'c' },
                        "NEXT",
                        second_ready,
                    ),
                ] {
                    vm.pna_session.callbacks.push(PnaCallback {
                        registration,
                        event: PnaEvent {
                            layer: vec![u16::from(layer)],
                            animation: vec![2],
                        },
                        target: target.encode_utf16().collect(),
                        ready,
                    });
                }
                vm.pna_session.waiting.push_back(PnaWait {
                    registration: 2,
                    event: PnaEvent {
                        layer: vec![97],
                        animation: vec![99],
                    },
                    accepts_input: false,
                    input_order: 0,
                    input_token: 1u64 << 61,
                });
                vm.timers
                    .waiting
                    .push_back(crate::timer_session::TimerWait {
                        name: vec![97],
                        accepts_input: false,
                        input_order: 0,
                        input_token: 1u64 << 62,
                    });
                let drops = Rc::new(RefCell::new(Vec::new()));
                let mut scene: SceneState<Resource, ()> = SceneState::default();
                for name in [97, 99] {
                    assert!(scene
                        .insert_layer(
                            vec![name],
                            crate::SceneLayer {
                                associated_name: vec![],
                                payload: Resource(name, drops.clone()),
                            }
                        )
                        .is_ok());
                }
                for kind in [2, 5, 7, 10, 11] {
                    scene.push_event(crate::NamedSceneEvent {
                        kind,
                        name: vec![97],
                        payload: (),
                    });
                }
                scene.take_dirty();
                assert!(vm.dispatch_ready_pna_autoremove(&mut scene).unwrap());
                assert_eq!(*drops.borrow(), [97]);
                assert!(scene.layer(&[97]).is_none());
                assert!(scene.layer(&[99]).is_some());
                assert!(scene.take_dirty());
                assert!(!scene.take_dirty());
                assert_eq!(
                    scene
                        .events()
                        .iter()
                        .map(|event| event.kind)
                        .collect::<Vec<_>>(),
                    [2]
                );
                assert!(vm.pna_session.waiting.is_empty());
                assert!(vm.has_pending_timer_wait());
                // Native 520F50 deletes all same-primary records. Its following
                // 5205A0 also deletes the other layer if that record was ready.
                assert_eq!(vm.has_pna_callbacks(), !same_layer && !second_ready);
                assert!(!vm.dispatch_ready_pna_autoremove(&mut scene).unwrap());
                vm.pna_session.events.push_back(PnaEvent {
                    layer: vec![97],
                    animation: vec![2],
                });
                vm.consume_pna_events();
                assert!(vm.pending_pna_callback().is_none());
                assert_eq!(*drops.borrow(), [97]);
            }
        }
    }

    #[test]
    fn autoremove_missing_layer_and_unsupported_selector_keep_native_event_rules() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        for (selector, unsupported) in [(vec![97], false), (vec![97, 46], true)] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            vm.pna_session.callbacks.push(PnaCallback {
                registration: 0,
                event: PnaEvent {
                    layer: selector,
                    animation: vec![2],
                },
                target: "AUTOREMOVE".encode_utf16().collect(),
                ready: true,
            });
            let mut scene: SceneState<(), ()> = SceneState::default();
            let result = vm.dispatch_ready_pna_autoremove(&mut scene);
            if unsupported {
                assert_eq!(
                    result,
                    Err(SessionError::UnsupportedLayerSelector { pc: 0 })
                );
                assert!(vm.pending_pna_callback().is_some());
            } else {
                assert_eq!(result, Ok(true));
                assert!(!vm.has_pna_callbacks());
            }
            assert!(!scene.take_dirty());
        }
    }

    #[test]
    fn same_name_waits_and_callbacks_keep_one_global_registration_order() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let event = PnaEvent {
            layer: vec![1],
            animation: vec![2],
        };
        for registration in [0, 2] {
            vm.pna_session.waiting.push_back(PnaWait {
                registration,
                event: event.clone(),
                accepts_input: false,
                input_order: 0,
                input_token: 1u64 << 61,
            });
        }
        vm.pna_session.callbacks.push(PnaCallback {
            registration: 1,
            event: event.clone(),
            target: vec![10],
            ready: false,
        });
        vm.pna_session.events.push_back(event.clone());
        vm.consume_pna_events();
        assert_eq!(vm.pna_session.waiting.len(), 1);
        assert_eq!(vm.pna_session.waiting[0].registration, 2);
        assert!(vm.pending_pna_callback().is_none());
        // A ready callback still owns the first matching registration until dispatch.
        for _ in 0..2 {
            vm.pna_session.events.push_back(event.clone());
            vm.consume_pna_events();
            assert_eq!(vm.pending_pna_callback().unwrap().0, [10]);
            assert_eq!(vm.pna_session.waiting.len(), 1);
        }
        let mut saved = vm.clone();
        vm.pna_session.remove_ready_callback();
        vm.pna_session.events.push_back(event.clone());
        vm.consume_pna_events();
        assert!(!vm.has_pending_pna_wait());
        // Checkpoints preserve the unconsumed earlier callback, independently.
        saved.pna_session.events.push_back(event);
        saved.consume_pna_events();
        assert!(saved.has_pending_pna_wait());
        assert!(saved.pending_pna_callback().is_some());
    }

    #[test]
    fn two_same_name_blocking_completions_remove_one_wait_at_a_time() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let event = PnaEvent {
            layer: vec![1],
            animation: vec![2],
        };
        for registration in 0..2 {
            vm.pna_session.waiting.push_back(PnaWait {
                registration,
                event: event.clone(),
                accepts_input: false,
                input_order: 0,
                input_token: 1u64 << 61,
            });
        }
        vm.pna_session.events.push_back(event.clone());
        vm.consume_pna_events();
        assert!(vm.pna_wait_blocks_dispatch());
        assert_eq!(vm.pna_session.waiting[0].registration, 1);
        vm.pna_session.events.push_back(event);
        vm.consume_pna_events();
        assert!(!vm.has_pending_pna_wait());
    }
    #[test]
    fn enabled_pna_input_keeps_later_callback_for_natural_completion() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
        vm.set_pna_input_enabled(true);
        vm.register_pna_wait(vec![1], vec![2], true);
        vm.pna_session.callbacks.push(PnaCallback {
            registration: 1,
            event: PnaEvent {
                layer: vec![1],
                animation: vec![2],
            },
            target: vec![10],
            ready: false,
        });
        let mut scene: SceneState<StandardGraphic<()>, ()> = SceneState::default();
        let token = vm.pending_animation_input().unwrap();
        assert!(vm.interrupt_animation_waits(&mut scene, token).unwrap());
        assert!(!vm.has_pending_pna_wait());
        assert!(vm.pending_pna_callback().is_none());
        vm.pna_session.events.push_back(PnaEvent {
            layer: vec![1],
            animation: vec![2],
        });
        assert_eq!(vm.consume_pna_events(), 1);
        assert_eq!(vm.pending_pna_callback().unwrap().0, [10]);
        assert!(!vm.interrupt_animation_waits(&mut scene, token).unwrap());
    }

    #[test]
    fn ready_callback_pna_input_requires_explicit_capability() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        for enabled in [false, true] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
            vm.set_pna_input_enabled(enabled);
            vm.register_pna_wait(vec![1], vec![2], true);
            vm.pna_session.callbacks.push(PnaCallback {
                registration: 1,
                event: PnaEvent {
                    layer: vec![3],
                    animation: vec![4],
                },
                target: vec![10],
                ready: true,
            });
            if !enabled {
                assert_eq!(
                    vm.dispatch_ready_pna_callback(|_| panic!("capability guard before resolver")),
                    Err(SessionError::UnsupportedCallbackContext { pc: 0 })
                );
                assert!(vm.pending_pna_callback().is_some());
            } else {
                assert!(matches!(
                    vm.dispatch_ready_pna_callback(|_| Some(&program)).unwrap(),
                    crate::PnaCallbackDispatch::Called { .. }
                ));
                assert!(vm.has_pending_pna_wait());
                assert!(vm.pending_pna_callback().is_none());
            }
        }
    }
}
