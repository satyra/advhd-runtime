use std::{cell::Cell, sync::mpsc};

pub(crate) struct QuietEvents {
    pub(crate) inner: mpsc::SyncSender<(String, Option<advhd_probe::Frame>)>,
    pub(crate) quiet: Cell<bool>,
}
impl QuietEvents {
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
