use crate::{BgmHost, NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome};
use advhd_script::native_audio::SoundParameters;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundStart {
    pub configuration_volume: i32,
    pub level: i16,
    pub repeats: i16,
    pub first_nonzero: bool,
    pub first_ticks: i32,
    pub second_ticks: i32,
    pub control_a: i16,
    pub associated_pan: bool,
    pub control_b: i16,
    pub control_u8: u8,
    pub control_u32: u32,
}

/// Nonwaiting, normal-speed 28 subset. The existing BgmHost name
/// and archive functions are the shared native sound configuration boundaries.
pub trait SoundHost: BgmHost {
    /// Must verify that skip/mute are off, unsupported attachment/postprocessing
    /// contexts are absent and getUseBGMCut is 100. A voice-key match
    /// additionally requires the verified empty voice postprocessing list.
    /// BGV handling needs separate evidence. Other environments return an error. This is
    /// not a default no-op: production adapters must inspect their actual state.
    fn prepare_sound(&mut self, slot: &[u16], resource: &[u16]) -> Result<(), Self::Error>;
    /// Commit the voice and resolve the native PAN2 scene binding when requested.
    /// A non-associated start clears the former binding (native 4ECD20).
    /// Must reject unsupported device controls and be atomic on error.
    /// Success is acceptance, never a completion notification.
    fn start_sound(
        &mut self,
        slot: &[u16],
        archive: &[u16],
        resource: &[u16],
        parameters: SoundStart,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug)]
pub enum SoundError<E> {
    Session(SessionError),
    Host(E),
    NotSound { pc: usize },
    UnsupportedWait { pc: usize },
    InvalidLevel { pc: usize, value: i16 },
    UnsupportedVolume { pc: usize, value: i32 },
    UnsupportedTime { pc: usize, bits: u32 },
}

impl NativeScriptVm<'_, '_> {
    pub fn step_sound<H: SoundHost>(
        &mut self,
        host: &mut H,
    ) -> Result<ScriptStepOutcome, SoundError<H::Error>> {
        self.validate_callback_instruction()
            .map_err(SoundError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
        {
            return self.step(|_| None).map_err(SoundError::Session);
        }
        let from = self.control.pc;
        if self.location().opcode != Some(0x28) {
            return Err(SoundError::NotSound { pc: from });
        }
        let instruction = self.control.program.instructions[self
            .control
            .program
            .index(from)
            .map_err(|e| SoundError::Session(SessionError::Control(e)))?];
        let p = SoundParameters::parse(instruction.operands).expect("validated 28 layout");
        if p.boolean_byte != 0 {
            return Err(SoundError::UnsupportedWait { pc: from });
        }
        if !(0..=10).contains(&p.level) {
            return Err(SoundError::InvalidLevel {
                pc: from,
                value: p.level,
            });
        }
        let slot = host.decode_slot(p.slot).map_err(SoundError::Host)?;
        let resource = host
            .resolve_resource_name(p.resource)
            .map_err(SoundError::Host)?;
        let volume = host.configuration_volume(&slot).map_err(SoundError::Host)?;
        // Native zero-volume mode has separate voice-key suppression behavior.
        if volume <= 0 {
            return Err(SoundError::UnsupportedVolume {
                pc: from,
                value: volume,
            });
        }
        let archive = host
            .resolve_archive(&slot, &resource)
            .map_err(SoundError::Host)?;
        host.prepare_sound(&slot, &resource)
            .map_err(SoundError::Host)?;
        let ticks = |value: f32| {
            let value = value * 1000.0;
            if !(-2147483648.0..2147483648.0).contains(&value) {
                Err(SoundError::UnsupportedTime {
                    pc: from,
                    bits: value.to_bits(),
                })
            } else {
                Ok(value as i32)
            }
        };
        host.start_sound(
            &slot,
            &archive,
            &resource,
            SoundStart {
                configuration_volume: volume,
                level: p.level,
                repeats: p.control_i16,
                first_nonzero: p.first_seconds != 0.0,
                first_ticks: ticks(p.first_seconds)?,
                second_ticks: ticks(p.second_seconds)?,
                control_a: if p.control_a > 100 {
                    0
                } else {
                    p.control_a.wrapping_mul(10)
                },
                associated_pan: p.control_a > 100,
                control_b: p.control_b,
                control_u8: p.control_u8,
                control_u32: p.control_u32,
            },
        )
        .map_err(SoundError::Host)?;
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: instruction.next_pc,
            opcode: 0x28,
        }))
    }
}
