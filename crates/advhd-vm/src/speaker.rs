use crate::{NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome};
use advhd_script::native_text::SpeakerParameters;

/// Game configuration / text-component adapter, not a platform API.
pub trait SpeakerHost {
    type Error;
    fn translation_enabled(&self) -> bool;
    /// Decode the selected game's name encoding strictly; no replacement characters.
    /// This preparation must have no side effects.
    fn decode_name(&self, bytes: &[u8]) -> Result<Vec<u16>, Self::Error>;
    /// Native 47AD10 resolves the name component with display_name.len();
    /// 453850 then looks it up. Return false for a missing component, without
    /// changing name state. For an existing component, submit native 4B08B0
    /// kind=1/flag=0 with its configured coordinates, zero auxiliaries, and
    /// selector=-1; honor its rejection output. Invoke nameWindowVisible(true)
    /// only when native 47D7C0 / Lua isUseNameWindow requests it.
    /// Return true only after all required work succeeds. Failure must not commit
    /// host changes; the VM likewise preserves its PC and cached name.
    /// `raw_name` retains the original controls for native cache/history. Render
    /// `display_name` with native text-object +60 alignment: 0=default, 1=center.
    /// Center uses component left + floor(available width / 2) minus
    /// trunc(measured text width / 2), native 43A44D, retaining configured font
    /// metrics and coordinates.
    fn show_name_component(
        &mut self,
        raw_name: &[u16],
        display_name: &[u16],
        alignment: u16,
    ) -> Result<bool, Self::Error>;
    /// Resolve the configured name component, clear its text objects, and invoke
    /// nameWindowVisible(false), in that order. Failure must not commit changes.
    /// A missing component follows the native no-op lookup, but must still invoke
    /// the visibility callback. There is deliberately no default implementation.
    fn clear_name_component_and_hide(&mut self) -> Result<(), Self::Error>;
}

#[derive(Debug)]
pub enum SpeakerError<E> {
    Session(SessionError),
    NotSpeaker { pc: usize },
    Unsupported { pc: usize },
    Host(E),
}
impl NativeScriptVm<'_, '_> {
    pub fn speaker_name(&self) -> &[u16] {
        &self.speaker_name
    }

    /// Untranslated plain / leading %LC nonempty names with flag 0, plus the empty-name
    /// branch with native 455EC0 linear lookahead.
    /// Keep the component visible when a future nonempty name precedes text.
    /// Scanning never runs effects, follows calls, or advances the live PC.
    pub fn step_speaker<H: SpeakerHost>(
        &mut self,
        host: &mut H,
    ) -> Result<ScriptStepOutcome, SpeakerError<H::Error>> {
        self.validate_callback_instruction()
            .map_err(SpeakerError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
        {
            return self.step(|_| None).map_err(SpeakerError::Session);
        }
        let pc = self.control.pc;
        if self.location().opcode != Some(0x15) {
            return Err(SpeakerError::NotSpeaker { pc });
        }
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|e| SpeakerError::Session(SessionError::Control(e)))?;
        let i = self.control.program.instructions[index];
        let p = SpeakerParameters::parse(i.operands).expect("validated 15 layout");
        if host.translation_enabled() {
            return Err(SpeakerError::Unsupported { pc });
        }
        if !p.name.is_empty() {
            // Native 4588EB bypasses object submission for FF. Other flags enter
            // text formatting; only the observed normal flag 0 is supported.
            if p.flag != 0 {
                return Err(SpeakerError::Unsupported { pc });
            }
            let name = host.decode_name(p.name).map_err(SpeakerError::Host)?;
            // Native 4096F0 removes %LC from display text and sets text-object
            // +60 to 1. 458620 still caches/submits the raw name; 47AD10 uses
            // parsed length. Only the observed leading %LC combination is
            // supported; all other controls remain explicit unsupported cases.
            let (display_name, alignment) = if name.starts_with(&[37, 76, 67]) {
                (&name[3..], 1)
            } else {
                (name.as_slice(), 0)
            };
            if display_name.iter().any(|&unit| matches!(unit, 0 | 37 | 92)) {
                return Err(SpeakerError::Unsupported { pc });
            }
            if host
                .show_name_component(&name, display_name, alignment)
                .map_err(SpeakerError::Host)?
            {
                // Native 4588DF skips the cached-name assignment on missing
                // components; 458AD0/458AF6 commit only after successful submit.
                self.speaker_name = name;
            }
            self.control.pc = i.next_pc;
            return Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
                from: pc,
                to: i.next_pc,
                opcode: 0x15,
            }));
        }
        // Native 455EC0 scans parameters, without executing intervening
        // instructions. Branch/return/window opcodes end the scan with false.
        let mut name_is_empty = true;
        let mut result = None;
        for next in &self.control.program.instructions[index + 1..] {
            match next.opcode {
                0xff | 0xf8 | 0x1a | 0x1b | 0x1c | 0x16 | 0x17 | 0x08 | 0x07 | 0x06 | 0x05
                | 0x02 | 0x01 => {
                    result = Some(false);
                    break;
                }
                0x14 => {
                    result = Some(!name_is_empty);
                    break;
                }
                0x15 => {
                    name_is_empty = SpeakerParameters::parse(next.operands)
                        .expect("validated 15 layout")
                        .name
                        .is_empty();
                }
                _ => {}
            }
        }
        match result {
            Some(false) => host
                .clear_name_component_and_hide()
                .map_err(SpeakerError::Host)?,
            Some(true) => {}
            None => return Err(SpeakerError::Unsupported { pc }),
        }
        self.speaker_name.clear();
        self.control.pc = i.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: i.next_pc,
            opcode: 0x15,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NativeControlVm, NativeProgram};
    struct Host {
        fail: bool,
        translated: bool,
        calls: usize,
    }
    impl SpeakerHost for Host {
        type Error = ();
        fn translation_enabled(&self) -> bool {
            self.translated
        }
        fn decode_name(&self, bytes: &[u8]) -> Result<Vec<u16>, ()> {
            Ok(bytes.iter().map(|&b| u16::from(b)).collect())
        }
        fn show_name_component(
            &mut self,
            _name: &[u16],
            _display: &[u16],
            _alignment: u16,
        ) -> Result<bool, ()> {
            if self.fail {
                return Err(());
            }
            self.calls += 1;
            Ok(true)
        }
        fn clear_name_component_and_hide(&mut self) -> Result<(), ()> {
            if self.fail {
                return Err(());
            }
            self.calls += 1;
            Ok(())
        }
    }
    struct NamedHost {
        decode_fails: bool,
        submit_fails: bool,
        missing: bool,
        submitted: Vec<Vec<u16>>,
    }
    impl SpeakerHost for NamedHost {
        type Error = &'static str;
        fn translation_enabled(&self) -> bool {
            false
        }
        fn decode_name(&self, bytes: &[u8]) -> Result<Vec<u16>, Self::Error> {
            if self.decode_fails {
                return Err("decode");
            }
            Ok(bytes.iter().map(|&byte| u16::from(byte)).collect())
        }
        fn show_name_component(
            &mut self,
            name: &[u16],
            display: &[u16],
            alignment: u16,
        ) -> Result<bool, Self::Error> {
            assert_eq!(display, name);
            assert_eq!(alignment, 0);
            if self.submit_fails {
                return Err("submit");
            }
            if self.missing {
                return Ok(false);
            }
            self.submitted.push(name.to_vec());
            Ok(true)
        }
        fn clear_name_component_and_hide(&mut self) -> Result<(), Self::Error> {
            panic!("nonempty name must not take empty-name path")
        }
    }
    #[test]
    fn named_speaker_commits_only_after_successful_component_submission() {
        let bytes = b"\x15Alice\0\0";
        let p = NativeProgram::decode(bytes, 10).unwrap();
        for (decode_fails, submit_fails, missing) in [
            (true, false, false),
            (false, true, false),
            (false, false, true),
            (false, false, false),
        ] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
            vm.speaker_name = vec![90];
            let mut host = NamedHost {
                decode_fails,
                submit_fails,
                missing,
                submitted: vec![],
            };
            let result = vm.step_speaker(&mut host);
            if decode_fails || submit_fails {
                assert!(matches!(result, Err(SpeakerError::Host(_))));
                assert_eq!(vm.control().pc(), 0);
                assert_eq!(vm.speaker_name(), &[90]);
                assert!(host.submitted.is_empty());
            } else {
                assert!(matches!(
                    result,
                    Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
                        from: 0,
                        to: 8,
                        opcode: 0x15
                    }))
                ));
                assert_eq!(vm.control().pc(), 8);
                if missing {
                    assert_eq!(vm.speaker_name(), &[90]);
                    assert!(host.submitted.is_empty());
                } else {
                    assert_eq!(vm.speaker_name(), &[65, 108, 105, 99, 101]);
                    assert_eq!(host.submitted, [vm.speaker_name()]);
                }
            }
        }
    }
    #[test]
    fn real_co_01_name_lc_uses_parsed_length_and_center_but_caches_raw_controls() {
        struct CjkHost;
        impl SpeakerHost for CjkHost {
            type Error = ();
            fn translation_enabled(&self) -> bool {
                false
            }
            fn decode_name(&self, bytes: &[u8]) -> Result<Vec<u16>, ()> {
                // CO_01 PC9399 original GBK operand, decoded by game adapter.
                assert_eq!(bytes, &[0x25, 0x4c, 0x43, 0xc8, 0xd5, 0xcf, 0xf2]);
                Ok(vec![37, 76, 67, 0x65e5, 0x5411])
            }
            fn show_name_component(
                &mut self,
                raw: &[u16],
                display: &[u16],
                alignment: u16,
            ) -> Result<bool, ()> {
                assert_eq!(raw, &[37, 76, 67, 0x65e5, 0x5411]);
                assert_eq!(display, &[0x65e5, 0x5411]);
                assert_eq!(display.len(), 2); // native 47AD10 argument
                assert_eq!(alignment, 1); // native 409896 text-object +60
                Ok(true)
            }
            fn clear_name_component_and_hide(&mut self) -> Result<(), ()> {
                panic!("unexpected clear")
            }
        }
        let bytes = [0x15, 0x25, 0x4c, 0x43, 0xc8, 0xd5, 0xcf, 0xf2, 0, 0];
        let p = NativeProgram::decode(&bytes, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
        vm.step_speaker(&mut CjkHost).unwrap();
        assert_eq!(vm.control().pc(), 10);
        assert_eq!(vm.speaker_name(), &[37, 76, 67, 0x65e5, 0x5411]);
    }
    #[test]
    fn named_speaker_rejects_unverified_flags_and_formatting_before_submission() {
        for bytes in [
            b"\x15Alice\0\xff".as_slice(),
            b"\x15Alice\0\x01",
            b"\x15A%KB\0\0",
            b"\x15%LCA%KB\0\0",
            b"\x15%LCA%LCB\0\0",
            b"\x15A\\nB\0\0",
        ] {
            let p = NativeProgram::decode(bytes, 10).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
            vm.speaker_name = vec![90];
            let mut host = NamedHost {
                decode_fails: false,
                submit_fails: false,
                missing: false,
                submitted: vec![],
            };
            assert!(matches!(
                vm.step_speaker(&mut host),
                Err(SpeakerError::Unsupported { pc: 0 })
            ));
            assert_eq!(vm.control().pc(), 0);
            assert_eq!(vm.speaker_name(), &[90]);
            assert!(host.submitted.is_empty());
        }
    }
    #[test]
    fn empty_name_commits_only_after_required_host_work() {
        let b = [0x15, 0, 255, 0x14, 0, 0, 0, 0, 0, 0, 0];
        let program = NativeProgram::decode(&b, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
        vm.speaker_name = vec![65];
        let mut h = Host {
            fail: true,
            translated: false,
            calls: 0,
        };
        assert!(matches!(
            vm.step_speaker(&mut h),
            Err(SpeakerError::Host(()))
        ));
        assert_eq!(vm.control().pc(), 0);
        assert_eq!(vm.speaker_name(), &[65]);
        h.fail = false;
        vm.step_speaker(&mut h).unwrap();
        assert_eq!(vm.control().pc(), 3);
        assert!(vm.speaker_name().is_empty());
        assert_eq!(h.calls, 1);
    }
    #[test]
    fn unsupported_name_lookahead_and_translation_do_not_call_host() {
        for (b, translated) in [
            (vec![0x15, b'A', 0, 255, 0x14, 0, 0, 0, 0, 0, 0, 0], false),
            (vec![0x15, 0, 0, 0x15, 0, 0], false),
            (vec![0x15, 0, 0, 0x14, 0, 0, 0, 0, 0, 0, 0], true),
        ] {
            let p = NativeProgram::decode(&b, 10).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
            let mut h = Host {
                fail: false,
                translated,
                calls: 0,
            };
            assert!(matches!(
                vm.step_speaker(&mut h),
                Err(SpeakerError::Unsupported { pc: 0 })
            ));
            assert_eq!(vm.control().pc(), 0);
            assert_eq!(h.calls, 0);
        }
    }
    #[test]
    fn empty_name_before_window_close_clears_and_preserves_window_instruction() {
        let p = NativeProgram::decode(&[0x15, 0, 0, 0x16, 0, 0], 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
        vm.speaker_name = vec![65];
        let mut h = Host {
            fail: false,
            translated: false,
            calls: 0,
        };
        vm.step_speaker(&mut h).unwrap();
        assert_eq!(vm.control().pc(), 3);
        assert_eq!(vm.location().opcode, Some(0x16));
        assert!(vm.speaker_name().is_empty());
        assert_eq!(h.calls, 1);
    }
    #[test]
    fn lookahead_does_not_execute_flags_or_follow_calls() {
        let bytes = b"\x15\0\0\x0b\0\0\x01\x04not_loaded\0\x16\0\0";
        let p = NativeProgram::decode(bytes, 20).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![false], 0).unwrap(), 8);
        let mut host = Host {
            fail: false,
            translated: false,
            calls: 0,
        };
        vm.step_speaker(&mut host).unwrap();
        assert_eq!(vm.control().pc(), 3);
        assert_eq!(vm.control().flags(), [false]);
        assert_eq!(vm.depth(), 0);
        assert_eq!(host.calls, 1);
        vm.step(|_| None).unwrap();
        assert_eq!(vm.control().flags(), [true]);
    }
    #[test]
    fn lookahead_tracks_future_names_and_stops_at_window_or_return() {
        for (tail, supported, calls) in [
            (b"\x15Alice\0\0\x14\0\0\0\0\0\0\0".as_slice(), true, 0),
            (
                b"\x15Alice\0\0\x15\0\0\x14\0\0\0\0\0\0\0".as_slice(),
                true,
                1,
            ),
            (
                b"\x15Alice\0\0\x16\0\0\x14\0\0\0\0\0\0\0".as_slice(),
                true,
                1,
            ),
            (b"\x05".as_slice(), true, 1),
            (b"\x0b\0\0\x01".as_slice(), false, 0),
        ] {
            let mut bytes = b"\x15\0\0".to_vec();
            bytes.extend(tail);
            let p = NativeProgram::decode(&bytes, 20).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![false], 0).unwrap(), 8);
            let mut host = Host {
                fail: false,
                translated: false,
                calls: 0,
            };
            let result = vm.step_speaker(&mut host);
            assert_eq!(result.is_ok(), supported);
            assert_eq!(host.calls, calls);
            assert_eq!(vm.control().pc(), if supported { 3 } else { 0 });
            assert_eq!(vm.control().flags(), [false]);
        }
    }
    #[test]
    fn pending_window_prevents_speaker_side_effects() {
        let b = [0x16, 0, 0, 0x15, 0, 0, 0x14, 0, 0, 0, 0, 0, 0, 0];
        let p = NativeProgram::decode(&b, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
        vm.step(|_| None).unwrap();
        let mut h = Host {
            fail: false,
            translated: false,
            calls: 0,
        };
        assert!(matches!(
            vm.step_speaker(&mut h).unwrap(),
            ScriptStepOutcome::WaitingForMessageWindow(_)
        ));
        assert_eq!(h.calls, 0);
        assert_eq!(vm.control().pc(), 0);
    }
}
