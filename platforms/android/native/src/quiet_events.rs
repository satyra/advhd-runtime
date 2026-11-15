use std::{cell::Cell, sync::mpsc};

pub(crate) struct QuietEvents {
    pub(crate) inner: mpsc::SyncSender<(String, Option<advhd_probe::Frame>)>,
    pub(crate) quiet: Cell<bool>,
}
impl QuietEvents {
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
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_presentation_prepares_but_only_live_boundary_returns_pixels() {
        let (tx, _) = mpsc::sync_channel(1);
        let events = QuietEvents {
            inner: tx,
            quiet: Cell::new(true),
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
