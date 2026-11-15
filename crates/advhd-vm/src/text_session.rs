use crate::{
    HistoryFinalize, InvalidReadLine, NativeScriptVm, ReadLines, ScriptStepOutcome, SessionError,
    TextHistoryEntry, TextMarkup, UnsupportedTextMarkup, UnvoicedTextHistory,
};
use advhd_script::native_text::TextParameters;
use std::collections::BTreeMap;

/// Verified native event: kind 0, context 0, name %Message%, empty auxiliaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TextWait {
    /// Host input must target the displayed request, not a later page.
    pub id: u64,
    pub from: usize,
    pub next_pc: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TextState<C: Clone> {
    pub read_lines: BTreeMap<Vec<u16>, ReadLines>,
    pub history: UnvoicedTextHistory<C>,
    pub current: Option<TextSubmission>,
}
impl<C: Clone> TextState<C> {
    /// Map the opaque host checkpoint without changing read or history state.
    pub fn map_checkpoints<D: Clone>(&self, map: impl FnMut(&C) -> D) -> TextState<D> {
        TextState {
            read_lines: self.read_lines.clone(),
            history: self.history.map_checkpoints(map),
            current: self.current.clone(),
        }
    }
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
    /// Current game/Lua isUseNameWindow result. Nonempty cached names require
    /// true in this subset; false has a distinct native inline-name submission
    /// before the body (457951..457AAB) and is not implemented here.
    fn use_name_window(&self) -> bool;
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

    /// Present a page marker with no glyphs and complete the component's
    /// reveal wait. This does not consume a user input request.
    fn complete_empty_page(&mut self, was_read: bool) -> Result<(), Self::Error>;

    /// FF archives the line without submitting or activating a text object.
    fn archive_and_capture(
        &mut self,
        _vm: &NativeScriptVm<'program, 'bytes>,
        _text: &TextState<Self::Checkpoint>,
        _submission: &TextSubmission,
    ) -> Result<Option<Self::Checkpoint>, Self::Error> {
        Ok(None)
    }
}

/// Normal, already fully displayed unvoiced K/P page only. Typing/reveal input
/// and skip/auto are separate, currently unsupported paths.
pub trait TextAdvanceHost {
    type Error;
    /// Honor getClickVoice (stop matching voice slots when enabled), and clear
    /// any associated voices. Clear the message
    /// page (native 4B1760/4E7C80), clear click-wait state and invoke
    /// stopClickWaitAnimation. Failure must leave host state unchanged.
    fn finish_unvoiced_page(&mut self) -> Result<(), Self::Error>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAdvance {
    /// No matching displayed request: duplicate or stale input does nothing.
    Ignored,
    /// One earlier %Message% registration was consumed. The current page is
    /// cleared and the host must arm this fresh input token, even for an empty page.
    StillWaiting {
        wait: TextWait,
    },
    /// A preceding input timer consumed this gesture. Keep the displayed page
    /// and voice, and arm this fresh token without clearing its text.
    Retained {
        wait: TextWait,
    },
    Resumed {
        pc: usize,
    },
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

    /// Consume an already matched text event after full text presentation.
    /// Hosts with scene animations route gestures through `advance_text_with_animations`.
    /// Text-reveal completion (native event 9) must not call this method.
    /// Restored timelines must retire old UI/input events, as for other waits.
    pub fn advance_text<H: TextAdvanceHost>(
        &mut self,
        displayed: TextWait,
        host: &mut H,
    ) -> Result<TextAdvance, H::Error> {
        if self.pending_text != Some(displayed) {
            return Ok(TextAdvance::Ignored);
        }
        host.finish_unvoiced_page()?;
        if let Some(consumed) = self.callback_text_waits.pop_front() {
            self.text_input_order.remove(&consumed.id);
            let wait = TextWait {
                id: self.next_text_id,
                ..displayed
            };
            self.next_text_id += 1;
            let order = self
                .text_input_order
                .remove(&displayed.id)
                .expect("displayed text has a native input registration order");
            self.text_input_order.insert(wait.id, order);
            self.pending_text = Some(wait);
            return Ok(TextAdvance::StillWaiting { wait });
        }
        self.text_input_order.remove(&displayed.id);
        self.pending_text = None;
        Ok(TextAdvance::Resumed {
            pc: self.control.pc,
        })
    }

    pub(crate) fn retain_text_after_nontext_input(&mut self, displayed: TextWait) -> TextAdvance {
        let wait = TextWait {
            id: self.next_text_id,
            ..displayed
        };
        self.next_text_id += 1;
        let order = self
            .text_input_order
            .remove(&displayed.id)
            .expect("displayed text has a native input registration order");
        self.text_input_order.insert(wait.id, order);
        self.pending_text = Some(wait);
        TextAdvance::Retained { wait }
    }

    /// Untranslated/unvoiced plain text with K and P. Other text modes remain
    /// explicit blockers. Input release/typewriter completion is not implemented.
    pub fn step_text<H: TextHost<'program, 'bytes>>(
        &mut self,
        state: &mut TextState<H::Checkpoint>,
        host: &mut H,
        script: &[u16],
    ) -> Result<ScriptStepOutcome, TextError<H::Error>> {
        if let Some(wait) = self.pending_dispatch_wait() {
            return Ok(wait);
        }
        self.validate_callback_instruction()
            .map_err(TextError::Session)?;
        let pc = self.control.pc;
        if !matches!(self.location().opcode, Some(0x14 | 0x17)) {
            return Err(TextError::NotText { pc });
        }
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|e| TextError::Session(SessionError::Control(e)))?;
        let i = self.control.program.instructions[index];
        if i.opcode == 0x17 {
            state.history = UnvoicedTextHistory::default();
            state.current = None;
            self.speaker_name.clear();
            self.control.pc = i.next_pc;
            return Ok(ScriptStepOutcome::TextHistoryCleared);
        }
        let p = TextParameters::parse(i.operands).expect("validated 14 layout");
        let archive_only = p.flag == 0xff;
        if (p.flag != 0 && !archive_only)
            || (!self.speaker_name.is_empty() && (archive_only || !host.use_name_window()))
        {
            return Err(TextError::Unsupported { pc });
        }
        let raw_text = host.decode_text(p.text).map_err(TextError::Host)?;
        let markup = TextMarkup::parse(&raw_text).map_err(TextError::Markup)?;
        let empty_page = p.flag == 0
            && p.voice_slot.is_empty()
            && p.text == b"%P"
            && self.speaker_name.is_empty();
        if !empty_page
            && (markup.input_wait == archive_only
                || (!markup.page_marker && !self.speaker_name.is_empty())
                || markup.text.iter().all(|&c| c == 10))
        {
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
        next.control.pc = i.next_pc;
        if empty_page {
            host.complete_empty_page(was_read)
                .map_err(TextError::Host)?;
            next_text.current = None;
            *self = next;
            *state = next_text;
            return Ok(ScriptStepOutcome::EmptyTextPageCompleted);
        }
        next_text.history.append(TextHistoryEntry {
            script: script.to_vec(),
            line_id: p.line_id,
            raw_text: submission.raw_text.clone(),
        });
        let (outcome, checkpoint) = if archive_only {
            let checkpoint = host
                .archive_and_capture(&next, &next_text, &submission)
                .map_err(TextError::Host)?
                .ok_or(TextError::Unsupported { pc })?;
            (ScriptStepOutcome::TextArchived, checkpoint)
        } else {
            next_text.current = Some(submission);
            let wait = TextWait {
                id: self.next_text_id,
                from: pc,
                next_pc: i.next_pc,
            };
            next.pending_text = Some(wait);
            next.text_input_order.insert(wait.id, next.next_input_order);
            next.next_input_order += 1;
            next.next_text_id += 1;
            next.finish_callback_batch();
            let checkpoint = host
                .submit_and_capture(&next, &next_text)
                .map_err(TextError::Host)?;
            (ScriptStepOutcome::TextDispatched(wait), checkpoint)
        };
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
        Ok(outcome)
    }
}
