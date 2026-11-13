use std::{cell::Cell, time::Duration};

/// Wall time already spent producing/submitting frames pays subsequent VM
/// ticks. Only optional intermediate frames are skipped while catching up.
#[derive(Default)]
pub(crate) struct FramePacing {
    credit: Cell<Duration>,
}

impl FramePacing {
    pub fn account_work(&self, elapsed: Duration) {
        self.credit.set(self.credit.get() + elapsed);
    }

    pub fn tick_delay(&self, interval: Duration) -> Duration {
        let credit = self.credit.get();
        self.credit.set(credit.saturating_sub(interval));
        interval.saturating_sub(credit)
    }

    pub fn present_idle(&self, final_frame: bool) -> bool {
        final_frame || self.credit.get().is_zero()
    }

    /// An accepted input changes the animation phase. Work from the interrupted
    /// phase must not pay the wall time of a subsequent natural replay.
    pub fn reset_for_input(&self) -> Duration {
        self.credit.replace(Duration::ZERO)
    }

    pub fn reset(&self) {
        self.credit.set(Duration::ZERO);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_render_and_queue_submission_do_not_slow_the_vm_clock() {
        let pacing = FramePacing::default();
        let tick = Duration::from_millis(16);
        let mut wall = Duration::ZERO;
        let mut presented = 0;
        for step in 1..=600 {
            wall += pacing.tick_delay(tick);
            if pacing.present_idle(false) {
                // 34ms rendering plus 7ms blocked by the bounded UI queue.
                let work = Duration::from_millis(41);
                wall += work;
                pacing.account_work(work);
                presented += 1;
            }
            let simulated = tick * step;
            assert!(wall >= simulated);
            assert!(wall - simulated <= Duration::from_millis(41));
        }
        assert!(presented < 600 && presented > 150);
    }

    #[test]
    fn animation_input_discards_backlog_before_a_full_natural_replay() {
        let pacing = FramePacing::default();
        let tick = Duration::from_millis(16);
        // Cold UI initialization/audio restoration can leave work credit from
        // the interrupted round while its first frames wait in the host queue.
        pacing.account_work(Duration::from_millis(1400));
        assert_eq!(pacing.reset_for_input(), Duration::from_millis(1400));
        let mut replay_wall = Duration::ZERO;
        for frame in 0..375 {
            replay_wall += pacing.tick_delay(tick);
            if frame % 4 == 3 {
                let render = Duration::from_millis(4);
                replay_wall += render;
                pacing.account_work(render);
            }
        }
        assert!(replay_wall >= Duration::from_secs(6));
        assert!(replay_wall <= Duration::from_millis(6004));
        assert_eq!(pacing.reset_for_input(), Duration::ZERO);
    }

    #[test]
    fn completion_is_never_dropped_and_keeps_existing_clock_debt() {
        let pacing = FramePacing::default();
        pacing.account_work(Duration::from_millis(40));
        assert_eq!(pacing.tick_delay(Duration::from_millis(16)), Duration::ZERO);
        assert!(!pacing.present_idle(false));
        assert!(pacing.present_idle(true));
        pacing.account_work(Duration::from_millis(30));
        assert_eq!(
            pacing.tick_delay(Duration::from_millis(60)),
            Duration::from_millis(6)
        );
        pacing.account_work(Duration::from_secs(1));
        pacing.reset();
        assert_eq!(
            pacing.tick_delay(Duration::from_millis(16)),
            Duration::from_millis(16)
        );
    }
}
