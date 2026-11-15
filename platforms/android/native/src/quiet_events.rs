use crate::host_state::HostState;
use std::{
    cell::{Cell, RefCell},
    sync::mpsc,
};

#[cfg(test)]
const PREFIX_MAX_EVENTS: usize = 1024;

pub(crate) struct QuietEvents {
    pub(crate) inner: mpsc::SyncSender<(String, Option<advhd_probe::Frame>)>,
    pub(crate) quiet: Cell<bool>,
    pub(crate) base_host_state: RefCell<HostState>,
    pub(crate) state_events: RefCell<Vec<String>>,
    pub(crate) history_speaker: RefCell<String>,
}
impl QuietEvents {
    /// A resumed core may already have an open, inactive window and therefore
    /// emit no new WindowOpacity event. Restore the simultaneous host command;
    /// journal replay keeps WF quiet until its established target publication.
    pub(crate) fn restore_window(
        &self,
        command: Option<&str>,
    ) -> Result<(), mpsc::SendError<(String, Option<advhd_probe::Frame>)>> {
        match command {
            Some(command) => self.send((command.to_owned(), None)),
            None => Ok(()),
        }
    }
    pub(crate) fn publish_restore_boundary(
        &self,
        command: Option<&str>,
    ) -> Result<(), mpsc::SendError<(String, Option<advhd_probe::Frame>)>> {
        self.quiet.set(false);
        self.restore_window(command)
    }
    pub(crate) fn state_cursor(&self) -> usize {
        self.state_events.borrow().len()
    }
    pub(crate) fn state_prefix(&self, cursor: usize) -> Result<HostState, String> {
        let mut state = self.base_host_state.borrow().clone();
        for event in &self.state_events.borrow()[..cursor] {
            state.apply(event)?;
        }
        Ok(state)
    }
    /// Install both the host projection and the baseline for later snapshots.
    /// This transport has no frame and leaves the normal restore target pending.
    pub(crate) fn restore_host_state(
        &self,
        state: HostState,
    ) -> Result<(), mpsc::SendError<(String, Option<advhd_probe::Frame>)>> {
        let wire = state.encode_wire();
        *self.history_speaker.borrow_mut() = state.speaker.clone();
        *self.base_host_state.borrow_mut() = state;
        self.state_events.borrow_mut().clear();
        self.inner.send((wire, None))
    }
    /// Only for optional presentation frames; capture and transition state must
    /// always call the full renderer. The preparation result never enters a queue.
    pub(crate) fn presentation_frame(
        &self,
        render: &dyn Fn() -> advhd_probe::Frame,
    ) -> Option<advhd_probe::Frame> {
        if self.quiet.get() {
            advhd_probe::prepare_discarded_frame(render);
            None
        } else {
            Some(render())
        }
    }

    pub(crate) fn send(
        &self,
        event: (String, Option<advhd_probe::Frame>),
    ) -> Result<(), mpsc::SendError<(String, Option<advhd_probe::Frame>)>> {
        if !self.prepare(&event.0) {
            return Ok(());
        }
        #[cfg(target_os = "android")]
        let kind = event.0.split('\t').next().unwrap().to_owned();
        let result = self.inner.send(event);
        #[cfg(target_os = "android")]
        if result.is_err() {
            crate::bridge::native_progress(&format!(
                "event send failed kind={kind} quiet={} thread={:?}",
                self.quiet.get(),
                std::thread::current().id()
            ));
        }
        result
    }

    /// Restore transport only: preserve each event and its order, bounding both
    /// the queue memory and the amount of work exposed to one Android poll.
    #[cfg(test)]
    pub(crate) fn send_prefix(
        &self,
        prefix: &[String],
    ) -> Result<(), mpsc::SendError<(String, Option<advhd_probe::Frame>)>> {
        let mut batch = String::from("EVENT_BATCH\t");
        let mut count = 0;
        let mut units = 0;
        for event in prefix {
            if !self.prepare(event) {
                continue;
            }
            let length = event.encode_utf16().count();
            if count > 0 && (count == PREFIX_MAX_EVENTS || units + length > 65536) {
                self.inner.send((batch, None))?;
                batch = String::from("EVENT_BATCH\t");
                count = 0;
                units = 0;
            }
            use std::fmt::Write;
            write!(batch, "{length}:").unwrap();
            batch.push_str(event);
            count += 1;
            units += length;
        }
        if count > 0 {
            self.inner.send((batch, None))?;
        }
        Ok(())
    }

    /// Identical bookkeeping and quiet filtering for single and batched events.
    fn prepare(&self, event: &str) -> bool {
        let kind = event.split('\t').next().unwrap();

        match kind {
            "N" => {
                *self.history_speaker.borrow_mut() = event
                    .strip_prefix("N\t")
                    .expect("speaker event has a payload")
                    .to_owned()
            }
            "I" => self.history_speaker.borrow_mut().clear(),
            _ => {}
        }
        if matches!(
            kind,
            "A" | "AV" | "P" | "F" | "H" | "N" | "I" | "G" | "L" | "GAL" | "RESOURCE"
        ) {
            self.state_events.borrow_mut().push(event.to_owned());
        }
        if self.quiet.get()
            && matches!(
                event.split('\t').next().unwrap(),
                "PS" | "PF"
                    | "PE"
                    | "WF"
                    | "T"
                    | "W"
                    | "C"
                    | "M"
                    | "V"
                    | "J"
                    | "B"
                    | "K"
                    | "R"
                    | "S"
                    | "O"
                    | "Z"
                    | "Z-"
                    | "VC"
            )
        {
            return false;
        }
        // Android appends every delivered T to dialogueHistory. Retain its
        // exact H projection for future anchors without sending a second H now.
        // Quiet T was returned above; its history is supplied by journal H.
        if kind == "T" {
            let body = event
                .splitn(8, '\t')
                .nth(7)
                .expect("text event has eight fields");
            let speaker = self.history_speaker.borrow();
            let history = if speaker.is_empty() {
                body.to_owned()
            } else {
                format!("{speaker}\n{body}")
            };
            self.state_events.borrow_mut().push(format!("H\t{history}"));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_batch(batch: &str) -> Vec<String> {
        let encoded: Vec<u16> = batch
            .strip_prefix("EVENT_BATCH\t")
            .unwrap()
            .encode_utf16()
            .collect();
        let mut cursor = 0;
        let mut events = Vec::new();
        while cursor < encoded.len() {
            let separator = cursor
                + encoded[cursor..]
                    .iter()
                    .position(|unit| *unit == b':' as u16)
                    .unwrap();
            let length: usize = String::from_utf16(&encoded[cursor..separator])
                .unwrap()
                .parse()
                .unwrap();
            cursor = separator + 1;
            events.push(String::from_utf16(&encoded[cursor..cursor + length]).unwrap());
            cursor += length;
        }
        events
    }

    fn make_events(
        capacity: usize,
        quiet: bool,
    ) -> (
        QuietEvents,
        mpsc::Receiver<(String, Option<advhd_probe::Frame>)>,
    ) {
        let (inner, receiver) = mpsc::sync_channel(capacity);
        (
            QuietEvents {
                inner,
                quiet: Cell::new(quiet),
                base_host_state: RefCell::new(HostState::default()),
                state_events: RefCell::new(Vec::new()),
                history_speaker: RefCell::new(String::new()),
            },
            receiver,
        )
    }

    #[test]
    fn batched_prefix_preserves_all_event_payloads_order_state_and_quiet_rules() {
        let prefix: Vec<String> = [
            "N\t名前😀",
            "H\tline:42\tpart\nline\0tail",
            "A\tbgm\ttrack",
            "AV\tbgm\t0.5",
            "P\tvoice\t-1",
            "F\tvoice\t0",
            "G\tflag",
            "GAL\tone,two",
            "L\tseen",
            "RESOURCE\tfingerprint",
            "WF\twindow",
            "T\t1\t2\ttrue\tS\tfalse\t\ttext😀",
            "I",
            "N\tafter clear",
            "H\tlast",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        for quiet in [false, true] {
            let (single, single_rx) = make_events(32, quiet);
            let (batched, batch_rx) = make_events(32, quiet);
            for event in &prefix {
                single.send((event.clone(), None)).unwrap();
            }
            batched.send_prefix(&prefix).unwrap();
            let expected = single_rx
                .try_iter()
                .map(|event| event.0)
                .collect::<Vec<_>>();
            let actual = batch_rx
                .try_iter()
                .flat_map(|event| decode_batch(&event.0))
                .collect::<Vec<_>>();
            assert_eq!(actual, expected);
            assert_eq!(
                *batched.state_events.borrow(),
                *single.state_events.borrow()
            );
            assert_eq!(
                *batched.history_speaker.borrow(),
                *single.history_speaker.borrow()
            );
            assert_eq!(batched.history_speaker.borrow().as_str(), "after clear");
        }
    }

    #[test]
    fn deep_prefix_is_bounded_and_precedes_the_next_frame() {
        let prefix: Vec<String> = (0..51425)
            .map(|index| format!("H\t{index}:😀\ntext"))
            .collect();
        let (events, receiver) = make_events(256, true);
        events.send_prefix(&prefix).unwrap();
        events.quiet.set(false);
        events
            .send((
                "T\t1\t2\ttrue\tS\tfalse\t\ttarget".into(),
                Some(advhd_probe::Frame {
                    width: 1,
                    height: 1,
                    argb: vec![42],
                }),
            ))
            .unwrap();
        let mut restored = Vec::new();
        let mut batches = 0;
        loop {
            let (event, frame) = receiver.try_recv().unwrap();
            if event.starts_with("T\t") {
                assert_eq!(frame.unwrap().argb, [42]);
                break;
            }
            assert!(frame.is_none());
            let chunk = decode_batch(&event);
            assert!(chunk.len() <= 1024);
            assert!(
                chunk
                    .iter()
                    .map(|event| event.encode_utf16().count())
                    .sum::<usize>()
                    <= 65536
            );
            restored.extend(chunk);
            batches += 1;
        }
        assert_eq!(restored, prefix);
        assert_eq!(batches, 51);
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn prefix_byte_limit_handles_long_unicode_events_without_splitting_them() {
        let prefix = vec![
            format!("H\t{}", "😀".repeat(20000)),
            format!("N\t{}", "名".repeat(70000)),
            "I".into(),
            "H\tfinal".into(),
        ];
        let (events, receiver) = make_events(8, true);
        events.send_prefix(&prefix).unwrap();
        let chunks = receiver
            .try_iter()
            .map(|event| decode_batch(&event.0))
            .collect::<Vec<_>>();
        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks.into_iter().flatten().collect::<Vec<_>>(), prefix);
    }

    #[test]
    fn disconnected_prefix_send_returns_error_instead_of_skipping_events() {
        let (events, receiver) = make_events(1, true);
        drop(receiver);
        assert!(events.send_prefix(&["H\tpage".into()]).is_err());
        assert!(events.send_prefix(&[]).is_ok());
    }

    #[test]
    fn restored_base_retains_history_speaker_and_followup_snapshot_once() {
        let (source, rx) = make_events(8, false);
        source.send(("N\tname".into(), None)).unwrap();
        source
            .send(("T\t0\t7\ttrue\tS\tfalse\t\tfirst\tpart\nline".into(), None))
            .unwrap();
        let cursor = source.state_cursor();
        let base = source.state_prefix(cursor).unwrap();
        assert_eq!(base.history, ["name\nfirst\tpart\nline"]);
        assert_eq!(rx.try_iter().count(), 2);
        let (restored, rx) = make_events(8, true);
        restored.restore_host_state(base.clone()).unwrap();
        let (wire, frame) = rx.try_recv().unwrap();
        assert_eq!(wire, base.encode_wire());
        assert!(frame.is_none());
        assert_eq!(restored.state_cursor(), 0);
        assert_eq!(restored.state_prefix(0).unwrap(), base);
        restored.quiet.set(false);
        let next = "T\t1\t9\ttrue\tS\tfalse\t\tsecond";
        restored.send((next.into(), None)).unwrap();
        assert_eq!(rx.try_recv().unwrap().0, next);
        let frozen = restored.state_cursor();
        restored.send(("I".into(), None)).unwrap();
        let next_state = restored.state_prefix(frozen).unwrap();
        assert_eq!(
            next_state.history,
            ["name\nfirst\tpart\nline", "name\nsecond"]
        );
        assert!(restored
            .state_prefix(restored.state_cursor())
            .unwrap()
            .history
            .is_empty());
        let (again, _again_rx) = make_events(1, false);
        again.restore_host_state(next_state.clone()).unwrap();
        assert_eq!(again.state_prefix(0).unwrap(), next_state);
    }
    #[test]
    fn quiet_text_does_not_duplicate_journal_h_and_history_clear_resets_name() {
        let (tx, rx) = mpsc::sync_channel(12);
        let events = QuietEvents {
            inner: tx,
            quiet: Cell::new(true),
            base_host_state: RefCell::new(HostState::default()),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        events.send(("N\told".into(), None)).unwrap();
        events
            .send(("T\t0\t7\ttrue\tS\tfalse\t\tquiet".into(), None))
            .unwrap();
        events.send(("H\told\nquiet".into(), None)).unwrap();
        events.send(("I".into(), None)).unwrap();
        events.quiet.set(false);
        let visible = "T\t1\t9\ttrue\tS\tfalse\t\tvisible";
        events.send((visible.into(), None)).unwrap();
        assert_eq!(
            events.state_prefix(events.state_cursor()).unwrap(),
            HostState::from_events(&[
                "N\told".into(),
                "H\told\nquiet".into(),
                "I".into(),
                "H\tvisible".into()
            ])
            .unwrap()
        );
        assert_eq!(
            rx.try_iter().map(|event| event.0).collect::<Vec<_>>(),
            ["N\told", "H\told\nquiet", "I", visible]
        );
    }
    #[test]
    fn seek_miss_and_cache_hit_publish_identical_window_at_target_boundary() {
        let command = "WF\ttrue\tfalse\tfalse\t1\t1\t1\t1\t1";
        for initially_quiet in [false, true] {
            let (tx, rx) = mpsc::sync_channel(2);
            let events = QuietEvents {
                inner: tx,
                quiet: Cell::new(initially_quiet),
                base_host_state: RefCell::new(HostState::default()),
                state_events: RefCell::new(Vec::new()),
                history_speaker: RefCell::new(String::new()),
            };
            events.publish_restore_boundary(Some(command)).unwrap();
            assert!(!events.quiet.get());
            assert_eq!(rx.try_recv().unwrap().0, command);
            assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        }
    }
    #[test]
    fn cached_window_is_republished_for_pc_restore_and_remains_quiet_for_journal_restore() {
        let (tx, rx) = mpsc::sync_channel(2);
        let events = QuietEvents {
            inner: tx,
            quiet: Cell::new(false),
            base_host_state: RefCell::new(HostState::default()),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        let command = "WF\ttrue\tfalse\tfalse\t1\t0.75\t0.5\t1\t1";
        events.restore_window(Some(command)).unwrap();
        assert_eq!(rx.try_recv().unwrap().0, command);
        events.quiet.set(true);
        events.restore_window(Some(command)).unwrap();
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        events.quiet.set(false);
        events.restore_window(Some(command)).unwrap();
        assert_eq!(rx.try_recv().unwrap().0, command);
        events.restore_window(None).unwrap();
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
    }
    #[test]
    fn state_cursor_keeps_exact_history_and_audio_prefix_after_live_appends() {
        let (tx, _rx) = mpsc::sync_channel(16);
        let events = QuietEvents {
            inner: tx,
            quiet: Cell::new(true),
            base_host_state: RefCell::new(HostState::default()),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        for event in [
            "H\tprevious",
            "A\tslot\tBgm.arc\t0\t10\t-1\t1000\t0\t0\t0\t2\t0",
            "AV\tslot\t700\t30",
            "I",
        ] {
            events.send((event.into(), None)).unwrap();
        }
        let cursor = events.state_cursor();
        events.send(("F\tslot\t20".into(), None)).unwrap();
        events.send(("H\tlater".into(), None)).unwrap();
        assert_eq!(
            events.state_prefix(cursor).unwrap(),
            HostState::from_events(&[
                "H\tprevious".into(),
                "A\tslot\tBgm.arc\t0\t10\t-1\t1000\t0\t0\t0\t2\t0".into(),
                "AV\tslot\t700\t30".into(),
                "I".into()
            ])
            .unwrap()
        );
        assert_eq!(events.state_cursor(), 6);
    }
    #[test]
    fn quiet_presentation_prepares_but_only_live_boundary_returns_pixels() {
        let (tx, _) = mpsc::sync_channel(1);
        let events = QuietEvents {
            inner: tx,
            quiet: Cell::new(true),
            base_host_state: RefCell::new(HostState::default()),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        let calls = Cell::new(0);
        let render = || {
            calls.set(calls.get() + 1);
            advhd_probe::Frame::black(2, 1)
        };
        assert!(events.presentation_frame(&render).is_none());
        assert_eq!(calls.get(), 1);
        events.quiet.set(false);
        let frame = events.presentation_frame(&render).unwrap();
        assert_eq!((frame.width, frame.height, frame.argb.len()), (2, 1, 2));
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn phase_checkpoint_end_is_only_presented_after_replay() {
        let (tx, rx) = mpsc::sync_channel(2);
        let events = QuietEvents {
            inner: tx,
            quiet: Cell::new(true),
            base_host_state: RefCell::new(HostState::default()),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        events.send(("PE\t7".into(), None)).unwrap();
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        events.quiet.set(false);
        events.send(("PE\t7".into(), None)).unwrap();
        assert_eq!(rx.try_recv().unwrap().0, "PE\t7");
    }

    #[test]
    fn voice_reference_clear_waits_until_live_presentation() {
        let (tx, rx) = mpsc::sync_channel(4);
        let events = QuietEvents {
            inner: tx,
            quiet: Cell::new(true),
            base_host_state: RefCell::new(HostState::default()),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        events
            .send(("PF\t1\t-1\t8\tJ7;1,P:x:2:1:3=".into(), None))
            .unwrap();
        events.send(("VC".into(), None)).unwrap();
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        // Archived dialogue remains visible during replay, independently of VC.
        events.send(("H\tprevious page".into(), None)).unwrap();
        assert_eq!(rx.try_recv().unwrap().0, "H\tprevious page");
        events.quiet.set(false);
        events.send(("VC".into(), None)).unwrap();
        assert_eq!(rx.try_recv().unwrap().0, "VC");
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
    }
}
