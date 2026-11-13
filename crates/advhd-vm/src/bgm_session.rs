use crate::{NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome};
use advhd_script::native_audio::BgmParameters;

/// Numeric arguments observed at native 4EB460. Unknown controls retain names
/// by wire type; a backend must reject combinations it cannot implement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BgmStart {
    pub configuration_volume: i32,
    pub level: i16,
    pub first_positive: bool,
    pub first_ticks: i32,
    pub control_i16: i16,
    pub second_ticks: i32,
    pub control_u8: u8,
    pub control_u32: u32,
}

pub trait BgmHost {
    type Error;
    fn decode_slot(&mut self, bytes: &[u8]) -> Result<Vec<u16>, Self::Error>;
    /// Includes string expansion, encoding and the engine resource path rule.
    fn resolve_resource_name(&mut self, bytes: &[u8]) -> Result<Vec<u16>, Self::Error>;
    fn configuration_volume(&mut self, slot: &[u16]) -> Result<i32, Self::Error>;
    fn same_resource(&mut self, slot: &[u16], resource: &[u16]) -> Result<bool, Self::Error>;
    fn resolve_archive(&mut self, slot: &[u16], resource: &[u16]) -> Result<Vec<u16>, Self::Error>;
    /// Preserve current playback and update volume immediately, native 4EB5B0.
    fn update_volume(
        &mut self,
        slot: &[u16],
        configuration_volume: i32,
        level: i16,
    ) -> Result<(), Self::Error>;
    /// Success means accepted by the backend, never an audio-completion event.
    fn start(
        &mut self,
        slot: &[u16],
        archive: &[u16],
        resource: &[u16],
        parameters: BgmStart,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug)]
pub enum BgmError<E> {
    Session(SessionError),
    Host(E),
    NotBgm { pc: usize },
    InvalidLevel { pc: usize, value: i16 },
    UnsupportedTime { pc: usize, bits: u32 },
}

impl NativeScriptVm<'_, '_> {
    pub fn step_bgm<H: BgmHost>(
        &mut self,
        host: &mut H,
    ) -> Result<ScriptStepOutcome, BgmError<H::Error>> {
        self.validate_callback_instruction()
            .map_err(BgmError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
        {
            return self.step(|_| None).map_err(BgmError::Session);
        }
        let from = self.control.pc;
        if self.location().opcode != Some(0x1e) {
            return Err(BgmError::NotBgm { pc: from });
        }
        let instruction = self.control.program.instructions[self
            .control
            .program
            .index(from)
            .map_err(|e| BgmError::Session(SessionError::Control(e)))?];
        let p = BgmParameters::parse(instruction.operands).expect("validated 1E layout");
        if !(0..=10).contains(&p.level) {
            return Err(BgmError::InvalidLevel {
                pc: from,
                value: p.level,
            });
        }
        let slot = host.decode_slot(p.slot).map_err(BgmError::Host)?;
        let resource = host
            .resolve_resource_name(p.resource)
            .map_err(BgmError::Host)?;
        let configuration_volume = host.configuration_volume(&slot).map_err(BgmError::Host)?;
        if host
            .same_resource(&slot, &resource)
            .map_err(BgmError::Host)?
        {
            host.update_volume(&slot, configuration_volume, p.level)
                .map_err(BgmError::Host)?;
        } else {
            let archive = host
                .resolve_archive(&slot, &resource)
                .map_err(BgmError::Host)?;
            let ticks = |value: f32| {
                let value = value * 1000.0;
                if !(-2147483648.0..2147483648.0).contains(&value) {
                    Err(BgmError::UnsupportedTime {
                        pc: from,
                        bits: value.to_bits(),
                    })
                } else {
                    Ok(value as i32)
                }
            };
            host.start(
                &slot,
                &archive,
                &resource,
                BgmStart {
                    configuration_volume,
                    level: p.level,
                    first_positive: p.first_seconds > 0.0,
                    first_ticks: ticks(p.first_seconds)?,
                    second_ticks: ticks(p.second_seconds)?,
                    control_i16: p.control_i16,
                    control_u8: p.control_u8,
                    control_u32: p.control_u32,
                },
            )
            .map_err(BgmError::Host)?;
        }
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: instruction.next_pc,
            opcode: 0x1e,
        }))
    }
}
