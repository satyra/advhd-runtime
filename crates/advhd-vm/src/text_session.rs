use crate::{
    HistoryFinalize, InvalidReadLine, NativeScriptVm, ReadLines, ScriptStepOutcome, SessionError,
    TextHistoryEntry, TextMarkup, UnsupportedTextMarkup, UnvoicedTextHistory,
};
use advhd_script::native_text::TextParameters;
use std::collections::BTreeMap;

/// Verified native event: kind 0, context 0, name %Message%, empty auxiliaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextWait {
    pub from: usize,
    pub next_pc: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextSubmission {
    pub script: Vec<u16>,
    pub line_id: u32,
    pub voice_slot: Vec<u16>,
    pub raw_text: Vec<u16>,
    pub markup: TextMarkup,
    pub was_read: bool,
    /// Native history-presence flag is evaluated before current archival.
    pub had_history: bool,
}

/// Portable text/read/history state; checkpoint representation belongs to the
/// runtime adapter. It may own an in-memory snapshot rather than native bytes.
#[derive(Debug, Clone)]
pub struct TextState<C: Clone> {
    pub read_lines: BTreeMap<Vec<u16>, ReadLines>,
    pub history: UnvoicedTextHistory<C>,
    pub current: Option<TextSubmission>,
}
impl<C: Clone> Default for TextState<C> {
    fn default() -> Self {
        Self {
            read_lines: BTreeMap::new(),
            history: Default::default(),
            current: None,
        }
    }
}
pub struct TextHistoryContext<C> {
    pub mode: u32,
    pub source_checkpoint: C,
    pub metadata_index: u32,
}

pub trait TextHost<'program, 'bytes> {
    type Error;
    type Checkpoint: Clone;
    /// Explicit game encoding; must reject decoding errors, not replace bytes.
    fn decode_text(&self, bytes: &[u8]) -> Result<Vec<u16>, Self::Error>;
    /// Must validate real configuration: audio/config/text component exist;
    /// no translation, skip/auto, voice/BGV association, history override or
    /// alternate dispatch mode; normal text flag 0, checkpoint path E0=0.
    /// Must also ensure the selected script identity matches the active program.
    /// No effects or committed mutations are permitted during preparation.
    fn prepare_unvoiced_text(
        &self,
        submission: &TextSubmission,
    ) -> Result<TextHistoryContext<Self::Checkpoint>, Self::Error>;
    /// SetMessageColor(previous read bit), create the text object and activate
    /// its component, then capture VM + scene + audio + text/read/pending history
    /// at this boundary. `vm` already has next PC and the native input wait.
    /// Capture pending text history, not recursive archived checkpoints.
    /// Returning success requires an actual retained snapshot, not an ID with
    /// no backing state or a default empty byte buffer. No input completion is
    /// supplied here. Failure must leave host state unchanged.
    fn submit_and_capture(
        &mut self,
        vm: &NativeScriptVm<'program, 'bytes>,
        text: &TextState<Self::Checkpoint>,
    ) -> Result<Self::Checkpoint, Self::Error>;
}

#[derive(Debug)]
pub enum TextError<E> {
    Session(SessionError),
    Host(E),
    Markup(UnsupportedTextMarkup),
    ReadLine(InvalidReadLine),
    NotText { pc: usize },
    Unsupported { pc: usize },
    MissingReadTable { pc: usize },
}
impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    pub fn pending_text(&self) -> Option<TextWait> {
        self.pending_text
    }

    /// Untranslated/unvoiced plain text with K and P. Other text modes remain
    /// explicit blockers. Input release/typewriter completion is not implemented.
    pub fn step_text<H: TextHost<'program, 'bytes>>(
        &mut self,
        state: &mut TextState<H::Checkpoint>,
        host: &mut H,
        script: &[u16],
    ) -> Result<ScriptStepOutcome, TextError<H::Error>> {
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition.waiting
            || self.timers.waiting.is_some()
            || self.animations.waiting.is_some()
            || self.pna_session.waiting.is_some()
        {
            return self.step(|_| None).map_err(TextError::Session);
        }
        let pc = self.control.pc;
        if self.location().opcode != Some(0x14) {
            return Err(TextError::NotText { pc });
        }
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|e| TextError::Session(SessionError::Control(e)))?;
        let i = self.control.program.instructions[index];
        let p = TextParameters::parse(i.operands).expect("validated 14 layout");
        if p.flag != 0 || !self.speaker_name.is_empty() {
            return Err(TextError::Unsupported { pc });
        }
        let raw_text = host.decode_text(p.text).map_err(TextError::Host)?;
        let markup = TextMarkup::parse(&raw_text).map_err(TextError::Markup)?;
        if !markup.input_wait || !markup.page_marker || markup.text.iter().all(|&c| c == 10) {
            return Err(TextError::Unsupported { pc });
        }
        let was_read = state
            .read_lines
            .get(script)
            .ok_or(TextError::MissingReadTable { pc })?
            .was_read(p.line_id)
            .map_err(TextError::ReadLine)?;
        let submission = TextSubmission {
            script: script.to_vec(),
            line_id: p.line_id,
            voice_slot: host.decode_text(p.voice_slot).map_err(TextError::Host)?,
            raw_text,
            markup,
            was_read,
            had_history: !state.history.records().is_empty(),
        };
        let context = host
            .prepare_unvoiced_text(&submission)
            .map_err(TextError::Host)?;
        // Stage core side effects so failed preparation/capture cannot advance PC
        // or consume a read flag/history entry. Host has the same atomic contract.
        let mut next = self.clone();
        let mut next_text = state.clone();
        next_text
            .read_lines
            .get_mut(script)
            .unwrap()
            .mark_read(p.line_id)
            .map_err(TextError::ReadLine)?;
        next_text.history.append(TextHistoryEntry {
            script: script.to_vec(),
            line_id: p.line_id,
            raw_text: submission.raw_text.clone(),
        });
        next_text.current = Some(submission);
        next.control.pc = i.next_pc;
        let wait = TextWait {
            from: pc,
            next_pc: i.next_pc,
        };
        next.pending_text = Some(wait);
        let checkpoint = host
            .submit_and_capture(&next, &next_text)
            .map_err(TextError::Host)?;
        next_text.history.finalize(
            HistoryFinalize {
                mode: context.mode,
                source_checkpoint: context.source_checkpoint,
                archive_checkpoint: checkpoint,
                metadata_index: context.metadata_index,
                keep_speaker: true,
                clear_speaker: false,
            },
            &mut next.speaker_name,
        );
        *self = next;
        *state = next_text;
        Ok(ScriptStepOutcome::TextDispatched(wait))
    }
}
