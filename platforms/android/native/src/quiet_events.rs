use std::{
    cell::{Cell, RefCell},
    sync::mpsc,
};

pub(crate) struct QuietEvents {
    pub(crate) inner: mpsc::SyncSender<(String, Option<advhd_probe::Frame>)>,
    pub(crate) quiet: Cell<bool>,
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
    pub(crate) fn state_prefix(&self, cursor: usize) -> Vec<String> {
        self.state_events.borrow()[..cursor].to_vec()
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
        let kind = event.0.split('\t').next().unwrap();
        match kind {
            "N" => {
                *self.history_speaker.borrow_mut() = event
                    .0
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
            self.state_events.borrow_mut().push(event.0.clone());
        }
        if self.quiet.get()
            && matches!(
                event.0.split('\t').next().unwrap(),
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
            return Ok(());
        }
        // Android appends every delivered T to dialogueHistory. Retain its
        // exact H projection for future anchors without sending a second H now.
        // Quiet T was returned above; its history is supplied by journal H.
        if kind == "T" {
            let body = event
                .0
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
        #[cfg(target_os = "android")]
        let kind = kind.to_owned();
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
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_text_history_replays_as_h_then_next_text_once_without_exposing_prior_t() {
        let (tx, rx) = mpsc::sync_channel(8);
        let source = QuietEvents {
            inner: tx,
            quiet: Cell::new(false),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        let first = "T\t0\t7\ttrue\tS\tfalse\t\tfirst\tpart\nline";
        let next = "T\t1\t9\ttrue\tS\tfalse\t\tsecond";
        source.send(("N\tname".into(), None)).unwrap();
        source.send((first.into(), None)).unwrap();
        let cursor = source.state_cursor();
        // The next pretext anchor excludes next T; encode freezes this cursor.
        let prefix = source.state_prefix(cursor);
        assert_eq!(prefix, ["N\tname", "H\tname\nfirst\tpart\nline"]);
        assert_eq!(
            rx.try_iter().map(|event| event.0).collect::<Vec<_>>(),
            ["N\tname", first]
        );
        let (tx, rx) = mpsc::sync_channel(8);
        let restored = QuietEvents {
            inner: tx,
            quiet: Cell::new(false),
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        for event in prefix {
            restored.send((event, None)).unwrap();
        }
        restored.send((next.into(), None)).unwrap();
        assert_eq!(
            rx.try_iter().map(|event| event.0).collect::<Vec<_>>(),
            ["N\tname", "H\tname\nfirst\tpart\nline", next]
        );
        assert_eq!(
            restored.state_prefix(restored.state_cursor()),
            ["N\tname", "H\tname\nfirst\tpart\nline", "H\tname\nsecond"]
        );
    }
    #[test]
    fn quiet_text_does_not_duplicate_journal_h_and_history_clear_resets_name() {
        let (tx, rx) = mpsc::sync_channel(12);
        let events = QuietEvents {
            inner: tx,
            quiet: Cell::new(true),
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
            events.state_prefix(events.state_cursor()),
            ["N\told", "H\told\nquiet", "I", "H\tvisible"]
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
            state_events: RefCell::new(Vec::new()),
            history_speaker: RefCell::new(String::new()),
        };
        for event in [
            "H\tprevious",
            "A\tslot\tarchive\ttrack",
            "AV\tslot\t700\t30",
            "I",
        ] {
            events.send((event.into(), None)).unwrap();
        }
        let cursor = events.state_cursor();
        events.send(("F\tslot\t20".into(), None)).unwrap();
        events.send(("H\tlater".into(), None)).unwrap();
        assert_eq!(
            events.state_prefix(cursor),
            [
                "H\tprevious",
                "A\tslot\tarchive\ttrack",
                "AV\tslot\t700\t30",
                "I"
            ]
        );
        assert_eq!(events.state_cursor(), 6);
    }
    #[test]
    fn quiet_presentation_prepares_but_only_live_boundary_returns_pixels() {
        let (tx, _) = mpsc::sync_channel(1);
        let events = QuietEvents {
            inner: tx,
            quiet: Cell::new(true),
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
