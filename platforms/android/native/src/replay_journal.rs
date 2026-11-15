use std::collections::VecDeque;

const MAX_EVENTS: usize = 2_000_000;
const MAX_DECODED_BYTES: usize = 64 * 1024 * 1024;

/// Versioned host decisions, cut only at a published text/wait/animation/marker boundary.
/// Runs compress idle false polls without changing their ordering.
pub(crate) struct Journal {
    version: u8,
    requires_replay: bool,
    runs: Vec<(usize, String)>,
    replay: VecDeque<(usize, String)>,
    restoring: bool,
    available: bool,
    recorded_events: usize,
    recorded_bytes: usize,
}
impl Journal {
    pub fn new(encoded: &str) -> Result<Self, String> {
        let mut replay = VecDeque::new();
        let mut version = 11;
        let mut decoded_events = 0usize;
        let mut decoded_bytes = 0usize;
        if !encoded.is_empty() {
            let mut parts = encoded.split(';');
            version = match parts.next() {
                Some("J1") => 1,
                Some("J2") => 2,
                Some("J3") => 3,
                Some("J4") => 4,
                Some("J5") => 5,
                Some("J6") => 6,
                Some("J7") => 7,
                Some("J8") => 8,
                Some("J9") => 9,
                Some("J10") => 10,
                Some("J11") => 11,
                _ => return Err("Unsupported checkpoint journal version".into()),
            };
            for part in parts {
                let (count, token) = part.split_once(',').ok_or("Invalid journal run")?;
                let count = count
                    .parse::<usize>()
                    .map_err(|_| "Invalid journal count")?;
                if count == 0
                    || token.is_empty()
                    || !token.is_ascii()
                    || token.contains(['\t', '\n', '\r'])
                {
                    return Err("Invalid journal token".into());
                }
                if token.split('|').any(|item| {
                    item.split_once('=')
                        .is_none_or(|(identity, _)| identity.is_empty())
                }) {
                    return Err("Invalid journal decision".into());
                }
                decoded_events = count
                    .checked_mul(token.split('|').count())
                    .and_then(|size| decoded_events.checked_add(size))
                    .ok_or("Journal event count overflow")?;
                decoded_bytes = count
                    .checked_mul(token.len() - token.bytes().filter(|byte| *byte == b'|').count())
                    .and_then(|size| decoded_bytes.checked_add(size))
                    .ok_or("Journal byte count overflow")?;
                if decoded_events > MAX_EVENTS || decoded_bytes > MAX_DECODED_BYTES {
                    return Err("Journal exceeds supported replay limit".into());
                }
                if token.contains('|') {
                    for _ in 0..count {
                        for item in token.split('|') {
                            replay.push_back((1, item.to_owned()));
                        }
                    }
                } else {
                    replay.push_back((count, token.to_owned()));
                }
            }
            let end = replay.back().ok_or("Empty checkpoint journal")?;
            if end.0 != 1
                || !(end.1.starts_with("T:")
                    || end.1.starts_with("W:")
                    || (version != 1 && end.1.starts_with("B:"))
                    || (version >= 5 && end.1.starts_with("A:"))
                    || (version >= 7 && end.1.starts_with("P:"))
                    || (version >= 8 && end.1.starts_with("Q:")))
            {
                return Err("Journal must end at a text/wait/animation/marker boundary".into());
            }
        }
        Ok(Self {
            version,
            requires_replay: false,
            runs: Vec::new(),
            restoring: !encoded.is_empty(),
            replay,
            available: true,
            recorded_events: 0,
            recorded_bytes: 0,
        })
    }
    /// Old saves with only a PC use the J7 seek contract for their whole session.
    /// Their skipped historical presentation cannot reconstruct J8 phase visuals.
    pub fn new_session(encoded: &str, pc_only_seek: bool) -> Result<Self, String> {
        let mut journal = Self::new(encoded)?;
        if encoded.is_empty() && pc_only_seek {
            journal.version = 7;
        }
        Ok(journal)
    }
    pub fn validate_restore_target(
        &self,
        script: &str,
        pc: usize,
        marker: u32,
    ) -> Result<(), String> {
        let Some((_, token)) = self.replay.back() else {
            return Ok(());
        };
        let (identity, _) = token.split_once('=').unwrap();
        let (kind, endpoint) = identity.split_once(':').unwrap();
        let (location, journal_marker) = match kind {
            "T" | "B" => (endpoint.rsplit_once(':').map(|(site, _)| site), 0),
            "P" | "Q" => (endpoint.rsplitn(3, ':').nth(2), 0),
            "A" => {
                let mut fields = endpoint.rsplitn(3, ':');
                fields.next();
                let ordinal = fields
                    .next()
                    .and_then(|ordinal| ordinal.parse().ok())
                    .ok_or_else(|| format!("Invalid checkpoint marker: {identity}"))?;
                (fields.next(), ordinal)
            }
            // W reuses the last displayed T and may carry a re-armed wait ID.
            "W" => {
                let text_location = self
                    .replay
                    .iter()
                    .rev()
                    .find_map(|(_, token)| token.strip_prefix("T:"))
                    .and_then(|text| text.split_once('='))
                    .and_then(|(text, _)| text.rsplit_once(':'))
                    .map(|(site, _)| site);
                (text_location, 0)
            }
            _ => unreachable!("decoder only accepts supported boundary kinds"),
        };
        let location =
            location.ok_or_else(|| format!("Checkpoint boundary has no script/PC: {identity}"))?;
        let expected = format!("{script}:{pc}");
        if location != expected || journal_marker != marker {
            return Err(format!(
                "Checkpoint journal boundary {kind} at {location} marker={journal_marker} differs from slot {expected} marker={marker}"
            ));
        }
        Ok(())
    }
    pub fn available(&self) -> bool {
        self.available
    }
    pub fn legacy(&self) -> bool {
        self.version == 1
    }
    pub fn timer_input_enabled(&self) -> bool {
        self.version >= 3
    }
    pub fn pna_input_enabled(&self) -> bool {
        self.version >= 4
    }
    pub fn phase_checkpoint_enabled(&self) -> bool {
        self.version >= 7
    }
    pub fn scene_phase_checkpoint_enabled(&self) -> bool {
        self.version >= 8
    }
    /// Only J9 may change the mixed shake/transition scheduling and visuals.
    pub fn mixed_scene_phase_checkpoint_enabled(&self) -> bool {
        self.version >= 9
    }
    pub fn staged_scene_capture_enabled(&self) -> bool {
        self.version >= 10
    }
    pub fn parallel_skip_enabled(&self) -> bool {
        self.version >= 11
    }
    pub fn window_effects_enabled(&self) -> bool {
        self.version >= 6
    }
    pub fn marker_boundary_enabled(&self) -> bool {
        self.version >= 5
    }
    /// A is appended after the existing auto/skip decisions; older journals keep
    /// their complete event identities and cannot acquire this new endpoint.
    pub fn observe_marker_boundary(
        &mut self,
        script: &str,
        pc: usize,
        ordinal: u32,
        enabled: bool,
    ) {
        if self.marker_boundary_enabled() {
            self.observe(&format!("A:{script}:{pc}:{ordinal}:{enabled}"));
        }
    }
    pub fn restoring(&self) -> bool {
        self.restoring
    }
    pub fn at_target(&self) -> bool {
        self.restoring && self.replay.is_empty()
    }
    pub fn finish_restore(&mut self) {
        assert!(self.at_target());
        self.restoring = false;
    }
    pub fn disable(&mut self) {
        self.available = false;
        self.runs = Vec::new();
    }
    pub fn exchange(&mut self, identity: &str, live: &str) -> String {
        let value = if self.restoring {
            let (count, token) = self
                .replay
                .front_mut()
                .expect("journal exhausted before restore boundary");
            let (expected, value) = token
                .split_once('=')
                .expect("journal decision has no value");
            assert_eq!(expected, identity, "checkpoint journal divergence");
            let value = value.to_owned();
            *count -= 1;
            if *count == 0 {
                self.replay.pop_front();
            }
            value
        } else {
            live.to_owned()
        };
        if !self.available {
            return value;
        }
        let token = format!("{identity}={value}");
        self.recorded_events += 1;
        self.recorded_bytes += token.len();
        if self.recorded_events > MAX_EVENTS || self.recorded_bytes > MAX_DECODED_BYTES {
            self.disable();
            self.runs.clear();
            return value;
        }
        if let Some((count, _)) = self
            .runs
            .last_mut()
            .filter(|(_, previous)| previous == &token)
        {
            *count += 1;
        } else {
            self.runs.push((1, token));
        }
        value
    }
    pub fn observe(&mut self, identity: &str) {
        assert_eq!(self.exchange(identity, ""), "");
    }
    /// Old hosts recorded a presentation start even when a zero-duration 65
    /// only cleared the capture marker. Consume that proven historical pair
    /// only if it is next; do not create it for live or newly recorded traces.
    pub fn replay_unstarted_capture(&mut self, pc: usize) -> Option<bool> {
        let identity = format!("transition-start:{pc}");
        if self.version > 10
            || !self.restoring
            || !self
                .replay
                .front()
                .is_some_and(|(_, token)| token == &format!("{identity}="))
        {
            return None;
        }
        self.observe(&identity);
        Some(
            self.exchange("skip", "")
                .parse()
                .expect("invalid legacy transition skip decision"),
        )
    }
    pub fn observe_animation_boundary(&mut self, script: &str, pc: usize, id: u64) {
        assert!(
            !self.legacy(),
            "J1 cannot record animation input boundaries"
        );
        self.observe(&format!("B:{script}:{pc}:{id}"));
    }
    pub fn mark_animation_input_accepted(&mut self) {
        self.requires_replay = true;
    }
    /// Time spent on earlier animated pages affects later published T/W state,
    /// even if no gesture interrupted an animation. Preserve those recorded ticks.
    pub fn mark_timed_text(&mut self) {
        self.requires_replay = true;
    }
    /// J9 mixed B execution changes shared clocks and draw history even without
    /// a gesture. Later text saves must replay that history rather than PC-seek.
    pub fn mark_mixed_animation(&mut self, scene_effect_history: bool) {
        if scene_effect_history && self.mixed_scene_phase_checkpoint_enabled() {
            self.requires_replay = true;
        }
    }
    pub fn requires_input_replay(&self) -> bool {
        self.requires_replay
    }
    pub fn exchange_animation_input(&mut self, id: u64, live: bool) -> bool {
        assert!(!self.legacy(), "J1 cannot record animation input decisions");
        let advance: bool = self
            .exchange(&format!("ap:{id}"), &live.to_string())
            .parse()
            .expect("invalid journal animation poll decision");
        if advance {
            self.mark_animation_input_accepted();
        }
        advance
    }
    pub fn exchange_parallel_skip(&mut self, live: bool) -> bool {
        assert!(self.parallel_skip_enabled());
        let skip: bool = self
            .exchange("e6-skip", if live { "true" } else { "false" })
            .parse()
            .expect("invalid journal E6 skip decision");
        if skip {
            self.requires_replay = true;
        }
        skip
    }
    pub fn observe_transition_canceled(&mut self, pc: usize) {
        if self.version >= 11 {
            self.observe(&format!("transition-cancel:{pc}"));
        }
    }
    /// A phase request records no host slot: the endpoint identifies shared VM state.
    pub fn exchange_phase_save(
        &mut self,
        script: &str,
        pc: usize,
        id: u64,
        ordinal: u64,
        live: bool,
    ) -> bool {
        let save: bool = self
            .exchange(&format!("phase-save:{id}:{ordinal}"), &live.to_string())
            .parse()
            .expect("invalid phase-save decision");
        if save && self.available {
            self.observe(&format!("P:{script}:{pc}:{id}:{ordinal}"));
        }
        save
    }
    pub fn exchange_animation_phase_save(
        &mut self,
        script: &str,
        pc: usize,
        id: u64,
        ordinal: u64,
        live: bool,
    ) -> bool {
        assert!(self.scene_phase_checkpoint_enabled());
        let save: bool = self
            .exchange(
                &format!("animation-phase-save:{id}:{ordinal}"),
                &live.to_string(),
            )
            .parse()
            .expect("invalid animation-phase-save decision");
        if save && self.available {
            self.observe(&format!("Q:{script}:{pc}:{id}:{ordinal}"));
        }
        save
    }
    pub fn unavailable_snapshot_event(&self) -> String {
        format!("S\t-\t{}\t", self.requires_input_replay())
    }
    pub fn snapshot_event(&self, kind: &str) -> String {
        match self.snapshot() {
            Some(value) => format!(
                "S\t{kind}\t{}\t{value}",
                kind == "B" || self.requires_input_replay()
            ),
            None => format!("S\t-\t{}\t", kind == "B" || self.requires_input_replay()),
        }
    }
    pub fn snapshot(&self) -> Option<String> {
        if !self.available {
            return None;
        }
        let mut encoded = vec![format!("J{}", self.version)];
        let mut index = 0;
        while index < self.runs.len() {
            let mut repeated = None;
            for width in 1..=64.min((self.runs.len() - index) / 2) {
                let block = &self.runs[index..index + width];
                if block.iter().any(|(count, _)| *count != 1) {
                    continue;
                }
                let mut count = 1;
                while index + (count + 1) * width <= self.runs.len()
                    && self.runs[index + count * width..index + (count + 1) * width] == *block
                {
                    count += 1;
                }
                if count > 1 {
                    repeated = Some((width, count));
                    break;
                }
            }
            if let Some((width, count)) = repeated {
                encoded.push(format!(
                    "{count},{}",
                    self.runs[index..index + width]
                        .iter()
                        .map(|(_, token)| token.as_str())
                        .collect::<Vec<_>>()
                        .join("|")
                ));
                index += width * count;
            } else {
                let (count, token) = &self.runs[index];
                encoded.push(format!("{count},{token}"));
                index += 1;
            }
        }
        Some(encoded.join(";"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_must_match_every_journal_boundary() {
        let mut live = Journal::new("").unwrap();
        live.observe("resources:abc");
        live.observe("T:OTHER:90:2");
        live.exchange("a:2", "true");
        live.observe("T:ROOT:42:3");
        let text = live.snapshot().unwrap();
        live.exchange_phase_save("ROOT", 42, 3, 1, true);
        let text_phase = live.snapshot().unwrap();
        live.exchange("p:3", "true");
        // A callback re-armed the same text page with a different wait ID.
        live.observe("W:4:true");
        let text_wait = live.snapshot().unwrap();
        live.exchange("p:4", "true");
        live.observe_animation_boundary("ROOT", 43, 1);
        let animation = live.snapshot().unwrap();
        live.exchange_animation_phase_save("ROOT", 43, 1, 1, true);
        let animation_phase = live.snapshot().unwrap();
        live.exchange_animation_input(1, false);
        live.observe("animation-end:1");
        live.observe_marker_boundary("ROOT", 44, 7, true);
        let marker = live.snapshot().unwrap();

        for (encoded, pc, ordinal) in [
            (text, 42, 0),
            (text_phase, 42, 0),
            (text_wait, 42, 0),
            (animation, 43, 0),
            (animation_phase, 43, 0),
            (marker, 44, 7),
        ] {
            let restored = Journal::new_session(&encoded, true).unwrap();
            assert!(restored
                .validate_restore_target("ROOT", pc, ordinal)
                .is_ok());
            for (script, pc, ordinal) in [
                ("OTHER", pc, ordinal),
                ("ROOT", pc + 1, ordinal),
                ("ROOT", pc, ordinal + 1),
            ] {
                assert!(
                    restored.validate_restore_target(script, pc, ordinal).is_err(),
                    "accepted a journal from a different slot at {script}:{pc} marker={ordinal}: {encoded}"
                );
            }
        }
    }

    #[test]
    fn old_slot_boundaries_keep_their_original_identity() {
        for (encoded, pc, ordinal) in [
            ("J1;1,T:ROOT:42:3=", 42, 0),
            ("J2;1,B:ROOT:43:1=", 43, 0),
            ("J4;1,T:ROOT:42:3=;1,p:3=true;1,W:4:false=", 42, 0),
            ("J5;1,A:ROOT:44:7:true=", 44, 7),
            (
                "J7;1,T:ROOT:42:3=;1,phase-save:3:1=true;1,P:ROOT:42:3:1=",
                42,
                0,
            ),
            (
                "J8;1,B:ROOT:43:1=;1,animation-phase-save:1:1=true;1,Q:ROOT:43:1:1=",
                43,
                0,
            ),
            ("", 42, 0),
        ] {
            let restored = Journal::new_session(encoded, true).unwrap();
            assert!(restored
                .validate_restore_target("ROOT", pc, ordinal)
                .is_ok());
        }
    }

    #[test]
    fn pc_only_seek_keeps_j7_and_its_new_snapshot_can_replay() {
        let mut seek = Journal::new_session("", true).unwrap();
        assert!(seek.phase_checkpoint_enabled());
        assert!(!seek.scene_phase_checkpoint_enabled());
        assert!(!seek.mixed_scene_phase_checkpoint_enabled());
        assert!(!seek.staged_scene_capture_enabled());
        // PC-only seeks skip historical B presentation. They must not acquire
        // J8 animation-phase polls or require skipped transition captures.
        seek.observe("animation-wait:CO_01:396:0");
        assert_eq!(seek.exchange("skip", "true"), "true");
        seek.observe("animation-poll:0");
        seek.exchange("skip", "true");
        seek.observe("visible:0:false");
        seek.exchange("skip", "false");
        seek.mark_timed_text();
        seek.observe("T:CO_01:2278:0");
        let saved = seek.snapshot().unwrap();
        assert!(saved.starts_with("J7;"));
        assert!(!saved.contains("animation-phase-save:"));
        let mut replay = Journal::new_session(&saved, true).unwrap();
        assert!(!replay.scene_phase_checkpoint_enabled());
        replay.observe("animation-wait:CO_01:396:0");
        assert_eq!(replay.exchange("skip", "false"), "true");
        replay.observe("animation-poll:0");
        replay.exchange("skip", "false");
        replay.observe("visible:0:false");
        replay.exchange("skip", "true");
        replay.mark_timed_text();
        replay.observe("T:CO_01:2278:0");
        assert!(replay.at_target());
        assert_eq!(replay.snapshot().unwrap(), saved);
        replay.finish_restore();
        replay.observe("T:CO_01:2323:1");
        assert!(replay.snapshot().unwrap().starts_with("J7;"));
    }

    #[test]
    fn session_version_selection_only_changes_empty_pc_only_seeks() {
        let mut new_game = Journal::new_session("", false).unwrap();
        assert!(new_game.scene_phase_checkpoint_enabled());
        assert!(new_game.mixed_scene_phase_checkpoint_enabled());
        assert!(new_game.staged_scene_capture_enabled());
        new_game.observe("T:CO_01:2278:0");
        assert!(new_game.snapshot().unwrap().starts_with("J11;"));
        for version in 1..=11 {
            let encoded = format!("J{version};1,T:CO_01:2278:0=");
            for seeking in [false, true] {
                let mut restored = Journal::new_session(&encoded, seeking).unwrap();
                assert_eq!(restored.scene_phase_checkpoint_enabled(), version >= 8);
                assert_eq!(
                    restored.mixed_scene_phase_checkpoint_enabled(),
                    version >= 9
                );
                assert_eq!(restored.staged_scene_capture_enabled(), version >= 10);
                assert_eq!(restored.parallel_skip_enabled(), version >= 11);
                restored.observe("T:CO_01:2278:0");
                assert_eq!(restored.snapshot().unwrap(), encoded);
            }
        }
    }

    #[test]
    fn parallel_skip_replays_both_decisions_and_preserves_skipped_history() {
        let mut live = Journal::new_session("", false).unwrap();
        assert!(live.parallel_skip_enabled());
        assert!(!Journal::new_session("", true)
            .unwrap()
            .parallel_skip_enabled());
        assert!(!live.exchange_parallel_skip(false));
        assert!(!live.requires_input_replay());
        assert!(live.exchange_parallel_skip(true));
        assert!(live.requires_input_replay());
        live.observe("T:CO_01:13351:24");
        let saved = live.snapshot().unwrap();
        let mut cold = Journal::new(&saved).unwrap();
        assert!(!cold.exchange_parallel_skip(true));
        assert!(cold.exchange_parallel_skip(false));
        assert!(cold.requires_input_replay());
        cold.observe("T:CO_01:13351:24");
        assert!(cold.at_target());
        assert_eq!(cold.snapshot().unwrap(), saved);
    }

    #[test]
    fn unstarted_capture_consumes_only_the_matching_old_observation() {
        for skip in [false, true] {
            let encoded = format!("J10;1,transition-start:2=;1,skip={skip};1,T:AUDIT_ROOT:67:1=");
            let mut replay = Journal::new(&encoded).unwrap();
            assert_eq!(replay.replay_unstarted_capture(3), None);
            assert_eq!(replay.replay_unstarted_capture(2), Some(skip));
            replay.observe("T:AUDIT_ROOT:67:1");
            assert!(replay.at_target());
            assert_eq!(replay.snapshot().unwrap(), encoded);
            replay.finish_restore();
            assert_eq!(replay.replay_unstarted_capture(2), None);
            assert_eq!(replay.snapshot().unwrap(), encoded);
        }
        for version in [10, 11] {
            let encoded = format!("J{version};1,T:AUDIT_ROOT:67:1=");
            let mut replay = Journal::new(&encoded).unwrap();
            assert_eq!(replay.replay_unstarted_capture(2), None);
            replay.observe("T:AUDIT_ROOT:67:1");
            assert_eq!(replay.snapshot().unwrap(), encoded);
        }
        let mut live = Journal::new("").unwrap();
        assert_eq!(live.replay_unstarted_capture(2), None);
        live.observe("T:AUDIT_ROOT:67:1");
        assert_eq!(live.snapshot().unwrap(), "J11;1,T:AUDIT_ROOT:67:1=");
    }

    #[test]
    fn transition_cancel_records_only_in_j11() {
        let old = "J10;1,T:CO_01:2278:0=";
        let mut old_replay = Journal::new(old).unwrap();
        old_replay.observe_transition_canceled(42);
        old_replay.observe("T:CO_01:2278:0");
        assert!(old_replay.at_target());
        assert_eq!(old_replay.snapshot().unwrap(), old);

        let mut live = Journal::new("").unwrap();
        live.observe_transition_canceled(42);
        live.observe("T:CO_01:2278:0");
        let saved = "J11;1,transition-cancel:42=;1,T:CO_01:2278:0=";
        assert_eq!(live.snapshot().unwrap(), saved);
        let mut replay = Journal::new(saved).unwrap();
        replay.observe_transition_canceled(42);
        replay.observe("T:CO_01:2278:0");
        assert!(replay.at_target());
        assert_eq!(replay.snapshot().unwrap(), saved);
    }

    #[test]
    fn mixed_animation_natural_completion_preserves_replay_for_later_text() {
        for version in [8, 9, 10] {
            let start = format!("J{version};1,B:ROOT:42:1=");
            let mut live = Journal::new(&start).unwrap();
            live.observe_animation_boundary("ROOT", 42, 1);
            live.finish_restore();
            live.mark_mixed_animation(true);
            live.observe("animation-end:1");
            live.observe("T:ROOT:43:0");
            let saved = live.snapshot().unwrap();
            assert_eq!(live.requires_input_replay(), version >= 9);
            assert!(live
                .snapshot_event("T")
                .starts_with(&format!("S\tT\t{}\tJ{version};", version >= 9)));
            let mut cold = Journal::new(&saved).unwrap();
            cold.observe_animation_boundary("ROOT", 42, 1);
            cold.mark_mixed_animation(true);
            cold.observe("animation-end:1");
            cold.observe("T:ROOT:43:0");
            assert!(cold.at_target());
            assert_eq!(cold.snapshot().unwrap(), saved);
            assert_eq!(cold.requires_input_replay(), version >= 9);
            cold.finish_restore();
            cold.observe("T:ROOT:44:2");
            assert!(cold
                .snapshot_event("T")
                .starts_with(&format!("S\tT\t{}\tJ{version};", version >= 9)));
        }
    }

    #[test]
    fn plain_animation_history_flag_preserves_natural_b_contract() {
        for version in [8, 9, 10] {
            let start = format!("J{version};1,B:ROOT:42:1=");
            let mut journal = Journal::new(&start).unwrap();
            journal.observe_animation_boundary("ROOT", 42, 1);
            journal.finish_restore();
            // J10 pre-composed quake has no transition/finalizer metadata. The
            // semantic history bit is explicit; plain B sends false instead.
            journal.mark_mixed_animation(false);
            journal.observe("animation-end:1");
            journal.observe("T:ROOT:43:0");
            assert!(!journal.requires_input_replay());
            assert!(journal
                .snapshot_event("T")
                .starts_with(&format!("S\tT\tfalse\tJ{version};")));
        }
    }

    #[test]
    fn explicit_j8_phase_history_replays_without_enabling_mixed_effects() {
        let saved = "J8;1,T:ROOT:42:0=;1,phase-save:0:1=true;1,P:ROOT:42:0:1=;1,animation-wait:ROOT:43:0=;1,B:ROOT:43:0=;1,animation-phase-save:0:1=true;1,Q:ROOT:43:0:1=";
        let mut replay = Journal::new_session(saved, true).unwrap();
        assert!(replay.scene_phase_checkpoint_enabled());
        assert!(!replay.mixed_scene_phase_checkpoint_enabled());
        replay.observe("T:ROOT:42:0");
        assert!(replay.exchange_phase_save("ROOT", 42, 0, 1, false));
        assert!(!replay.at_target());
        replay.observe("animation-wait:ROOT:43:0");
        replay.observe_animation_boundary("ROOT", 43, 0);
        assert!(replay.exchange_animation_phase_save("ROOT", 43, 0, 1, false));
        assert!(replay.at_target());
        assert_eq!(replay.snapshot().unwrap(), saved);
        replay.finish_restore();
        replay.observe("T:ROOT:44:1");
        assert!(replay.snapshot().unwrap().starts_with("J8;"));
        assert!(!replay.mixed_scene_phase_checkpoint_enabled());
    }

    #[test]
    fn explicit_j9_capture_and_phase_history_keeps_its_original_version() {
        let saved =
            "J9;1,capture=;1,skip=false;1,T:ROOT:42:0=;1,phase-save:0:1=true;1,P:ROOT:42:0:1=";
        let mut replay = Journal::new_session(saved, true).unwrap();
        assert!(replay.mixed_scene_phase_checkpoint_enabled());
        assert!(!replay.staged_scene_capture_enabled());
        replay.observe("capture");
        replay.exchange("skip", "true");
        replay.observe("T:ROOT:42:0");
        assert!(replay.exchange_phase_save("ROOT", 42, 0, 1, false));
        assert!(replay.at_target());
        assert_eq!(replay.snapshot().unwrap(), saved);
        replay.finish_restore();
        replay.observe("T:ROOT:43:1");
        assert!(replay.snapshot().unwrap().starts_with("J9;"));
        assert!(!replay.staged_scene_capture_enabled());
    }

    #[test]
    fn accepted_phase_save_can_exhaust_limits_at_poll_or_endpoint() {
        let poll_bytes = "phase-save:1:1=true".len();
        let endpoint_bytes = "P:ROOT:42:1:1=".len();
        for (events, bytes) in [
            (MAX_EVENTS, 0),
            (MAX_EVENTS - 1, 0),
            (0, MAX_DECODED_BYTES - poll_bytes + 1),
            (0, MAX_DECODED_BYTES - poll_bytes - endpoint_bytes + 1),
        ] {
            let mut journal = Journal::new("").unwrap();
            journal.mark_timed_text();
            journal.recorded_events = events;
            journal.recorded_bytes = bytes;
            assert!(journal.exchange_phase_save("ROOT", 42, 1, 1, true));
            // Acceptance cannot guarantee a snapshot: either recording operation
            // may cross a limit. The bridge rejects the slots before rendering.
            assert!(journal.snapshot().is_none());
            assert_eq!(journal.unavailable_snapshot_event(), "S\t-\ttrue\t");
            assert!(journal.runs.is_empty());
        }
    }

    #[test]
    fn animation_phase_endpoint_replays_history_without_republishing_text() {
        let mut live = Journal::new("").unwrap();
        assert!(live.scene_phase_checkpoint_enabled());
        live.observe("animation-wait:ROOT:42:1");
        live.observe_animation_boundary("ROOT", 42, 1);
        for ordinal in 1..=3 {
            assert_eq!(
                live.exchange_animation_phase_save("ROOT", 42, 1, ordinal, ordinal != 2),
                ordinal != 2
            );
            if ordinal != 3 {
                live.observe("tick:16");
            }
        }
        let saved = live.snapshot().unwrap();
        assert!(saved.ends_with("Q:ROOT:42:1:3="));
        assert!(!saved.contains(",T:") && !saved.contains("|T:"));
        let mut replay = Journal::new(&saved).unwrap();
        replay.observe("animation-wait:ROOT:42:1");
        replay.observe_animation_boundary("ROOT", 42, 1);
        for ordinal in 1..=3 {
            assert_eq!(
                replay.exchange_animation_phase_save("ROOT", 42, 1, ordinal, false),
                ordinal != 2
            );
            assert_eq!(replay.at_target(), ordinal == 3);
            if ordinal != 3 {
                replay.observe("tick:16");
            }
        }
        assert_eq!(replay.snapshot().unwrap(), saved);
        replay.finish_restore();
        assert!(!replay.exchange_animation_input(1, false));
        for version in 1..=7 {
            assert!(Journal::new(&format!("J{version};1,Q:ROOT:42:1:3=")).is_err());
            let old = format!("J{version};1,T:ROOT:42:1=");
            let mut restored = Journal::new(&old).unwrap();
            assert!(!restored.scene_phase_checkpoint_enabled());
            restored.observe("T:ROOT:42:1");
            assert_eq!(restored.snapshot().unwrap(), old);
        }
    }

    #[test]
    fn animation_phase_save_rejects_snapshots_exhausted_at_poll_or_endpoint() {
        let poll_bytes = "animation-phase-save:1:1=true".len();
        let endpoint_bytes = "Q:ROOT:42:1:1=".len();
        for (events, bytes) in [
            (MAX_EVENTS, 0),
            (MAX_EVENTS - 1, 0),
            (0, MAX_DECODED_BYTES - poll_bytes + 1),
            (0, MAX_DECODED_BYTES - poll_bytes - endpoint_bytes + 1),
        ] {
            let mut journal = Journal::new("").unwrap();
            journal.recorded_events = events;
            journal.recorded_bytes = bytes;
            assert!(journal.exchange_animation_phase_save("ROOT", 42, 1, 1, true));
            assert!(journal.snapshot().is_none());
            assert!(journal.runs.is_empty());
        }
    }

    #[test]
    fn phase_endpoint_replays_prior_saves_without_a_new_input() {
        let mut live = Journal::new("").unwrap();
        assert!(live.phase_checkpoint_enabled());
        live.observe("T:CO_01:2278:1");
        for ordinal in 1..=3 {
            live.exchange(
                &format!("phase-save:1:{ordinal}"),
                &(ordinal != 2).to_string(),
            );
            if ordinal != 2 {
                live.observe(&format!("P:CO_01:2278:1:{ordinal}"));
            }
            if ordinal != 3 {
                live.observe("tick:16");
            }
        }
        let saved = live.snapshot().unwrap();
        let mut replay = Journal::new(&saved).unwrap();
        replay.observe("T:CO_01:2278:1");
        for ordinal in 1..=3 {
            assert_eq!(
                replay.exchange(&format!("phase-save:1:{ordinal}"), "false"),
                (ordinal != 2).to_string()
            );
            if ordinal != 2 {
                replay.observe(&format!("P:CO_01:2278:1:{ordinal}"));
            }
            assert_eq!(replay.at_target(), ordinal == 3);
            if ordinal != 3 {
                replay.observe("tick:16");
            }
        }
        assert_eq!(replay.snapshot().unwrap(), saved);
        replay.finish_restore();
        assert_eq!(replay.exchange("p:1", "false"), "false");
        for version in 1..=6 {
            assert!(Journal::new(&format!("J{version};1,P:CO_01:2278:1:3=")).is_err());
            assert!(!Journal::new(&format!("J{version};1,T:CO_01:2278:1="))
                .unwrap()
                .phase_checkpoint_enabled());
        }
    }

    #[test]
    fn marker_endpoint_replays_non_text_input_then_continues_without_an_advance() {
        let mut live = Journal::new("").unwrap();
        live.observe("animation-wait:CO_01:1301:1");
        assert!(live.exchange_animation_input(1, true));
        live.observe("auto:CO_01:2279:1:true");
        live.exchange("skip", "false");
        live.observe_marker_boundary("CO_01", 2279, 1, true);
        let saved = live.snapshot().unwrap();
        assert!(saved.starts_with("J11;"));
        assert!(saved.ends_with(";1,A:CO_01:2279:1:true="));
        let mut replay = Journal::new(&saved).unwrap();
        replay.observe("animation-wait:CO_01:1301:1");
        assert!(replay.exchange_animation_input(1, false));
        replay.observe("auto:CO_01:2279:1:true");
        replay.exchange("skip", "true");
        assert!(!replay.at_target());
        replay.observe_marker_boundary("CO_01", 2279, 1, true);
        assert!(replay.at_target());
        assert_eq!(replay.snapshot().unwrap(), saved);
        assert!(replay.requires_input_replay());
        replay.finish_restore();
        // A marker consumes no gesture; the next T publishes with a fresh decision.
        replay.observe("T:CO_01:2476:2");
        assert_eq!(replay.exchange("a:2", "true"), "true");
    }

    #[test]
    fn old_journals_do_not_acquire_marker_tokens_or_endpoints() {
        for version in 1..=4 {
            let saved = format!("J{version};1,T:CO_01:2278:1=");
            let mut replay = Journal::new(&saved).unwrap();
            replay.observe("T:CO_01:2278:1");
            replay.finish_restore();
            replay.observe_marker_boundary("CO_01", 2279, 1, true);
            assert_eq!(replay.snapshot().unwrap(), saved);
            assert!(Journal::new(&format!("J{version};1,A:CO_01:2279:1:true=")).is_err());
        }
        assert!(Journal::new("J5;2,A:CO_01:2279:1:true=").is_err());
        assert!(Journal::new("J5;1,auto:CO_01:2279:1:true=;1,skip=false").is_err());
    }

    #[test]
    #[should_panic(expected = "checkpoint journal divergence")]
    fn marker_endpoint_rejects_a_different_call_ordinal() {
        let mut replay = Journal::new("J5;1,A:CO_01:2279:2:true=").unwrap();
        replay.observe_marker_boundary("CO_01", 2279, 1, true);
    }

    #[test]
    fn timed_text_preserves_prior_idle_ticks_without_changing_j1_to_j4_tokens() {
        let mut fresh = Journal::new("").unwrap();
        fresh.mark_timed_text();
        fresh.observe("T:CLAIRE_13:24805:124");
        assert_eq!(
            fresh.snapshot_event("T"),
            "S\tT\ttrue\tJ11;1,T:CLAIRE_13:24805:124="
        );
        for version in [1, 2, 3, 4] {
            let encoded = format!(
                "J{version};1,visible:124:false=;1,skip=false;1,T:CLAIRE_13:24805:124=;2,poll:124=|skip=false|p:124=false|tick:16=|skip=false;1,poll:124=;1,skip=false;1,p:124=true;1,T:CLAIRE_13:24969:125="
            );
            let mut journal = Journal::new(&encoded).unwrap();
            journal.observe("visible:124:false");
            journal.exchange("skip", "true");
            journal.mark_timed_text();
            journal.observe("T:CLAIRE_13:24805:124");
            assert!(journal.requires_input_replay());
            let mut elapsed = 0;
            for expected in [false, false, true] {
                journal.observe("poll:124");
                journal.exchange("skip", "true");
                let advance = journal.exchange("p:124", "true");
                assert_eq!(advance, expected.to_string());
                if !expected {
                    journal.observe("tick:16");
                    journal.exchange("skip", "true");
                    elapsed += 16;
                }
            }
            journal.observe("T:CLAIRE_13:24969:125");
            assert_eq!(elapsed, 32);
            assert!(journal.at_target());
            assert_eq!(journal.snapshot().unwrap(), encoded);
            assert_eq!(
                journal.snapshot_event("T"),
                format!("S\tT\ttrue\t{encoded}")
            );
            journal.finish_restore();
            // Later static pages and temporary unavailable states must not lose
            // the requirement established by the earlier timed page.
            journal.observe("T:CLAIRE_13:25139:126");
            assert!(journal
                .snapshot_event("T")
                .starts_with(&format!("S\tT\ttrue\tJ{version};")));
            assert_eq!(journal.unavailable_snapshot_event(), "S\t-\ttrue\t");
            journal.disable();
            assert_eq!(journal.snapshot_event("T"), "S\t-\ttrue\t");
        }
    }

    #[test]
    fn pc_restore_text_polls_record_natural_wait_before_safe_consumption() {
        let mut journal = Journal::new("").unwrap();
        for safe in [false, false, true] {
            journal.observe("poll:1");
            journal.exchange("skip", "false");
            assert_eq!(journal.exchange("p:1", &safe.to_string()), safe.to_string());
            if !safe {
                journal.observe("tick:16");
                journal.exchange("skip", "true");
            }
        }
        journal.observe("T:CO_01:2323:2");
        let recorded = journal.snapshot().unwrap();
        assert!(recorded.contains("p:1=false"));
        assert!(recorded.contains("p:1=true"));
        let mut restored = Journal::new(&recorded).unwrap();
        for expected in [false, false, true] {
            restored.observe("poll:1");
            restored.exchange("skip", "false");
            // Journal restores consume recorded decisions, regardless of the
            // current host's opposite automatic/live input recommendation.
            let actual: bool = restored
                .exchange("p:1", &(!expected).to_string())
                .parse()
                .unwrap();
            assert_eq!(actual, expected);
            if !actual {
                restored.observe("tick:16");
                restored.exchange("skip", "false");
            }
        }
        restored.observe("T:CO_01:2323:2");
        assert!(restored.at_target());
        assert_eq!(restored.snapshot().unwrap(), recorded);
    }

    #[test]
    fn wait_input_capabilities_follow_the_preserved_journal_version() {
        let mut fresh = Journal::new("").unwrap();
        assert!(fresh.timer_input_enabled());
        assert!(fresh.pna_input_enabled());
        fresh.observe("T:CO_01:2278:1");
        assert!(fresh.snapshot().unwrap().starts_with("J11;"));
        for version in [1, 2, 3, 4, 5, 6] {
            let original = format!("J{version};1,T:CO_01:2278:1=");
            let mut restored = Journal::new(&original).unwrap();
            assert_eq!(restored.timer_input_enabled(), version >= 3);
            assert_eq!(restored.pna_input_enabled(), version >= 4);
            assert_eq!(restored.legacy(), version == 1);
            assert_eq!(restored.marker_boundary_enabled(), version >= 5);
            assert_eq!(restored.window_effects_enabled(), version >= 6);
            restored.observe("T:CO_01:2278:1");
            restored.finish_restore();
            assert_eq!(restored.snapshot().unwrap(), original);
            assert_eq!(restored.timer_input_enabled(), version >= 3);
            assert_eq!(restored.pna_input_enabled(), version >= 4);
        }
    }

    #[test]
    fn old_j2_animation_input_replays_without_enabling_new_timer_input() {
        let original = "J2;1,resources:abc=;1,B:CO_01:1301:1=;1,ap:1=true;1,T:CO_01:2278:1=";
        let mut journal = Journal::new(original).unwrap();
        assert!(!journal.timer_input_enabled());
        assert!(!journal.legacy());
        journal.observe("resources:abc");
        journal.observe_animation_boundary("CO_01", 1301, 1);
        assert!(journal.exchange_animation_input(1, false));
        journal.observe("T:CO_01:2278:1");
        assert!(journal.at_target());
        journal.finish_restore();
        assert_eq!(journal.snapshot().unwrap(), original);
        assert!(!journal.timer_input_enabled());
        assert!(journal.snapshot_event("T").starts_with("S\tT\ttrue\tJ2;"));
    }

    #[test]
    fn old_j3_timer_input_keeps_its_identity_and_does_not_enable_pna_input() {
        let id = (1u64 << 62) | 1;
        let original = format!("J3;1,B:CO_01:1332:{id}=;1,ap:{id}=true;1,T:CO_01:2278:1=");
        let mut journal = Journal::new(&original).unwrap();
        assert!(journal.timer_input_enabled());
        assert!(!journal.pna_input_enabled());
        journal.observe_animation_boundary("CO_01", 1332, id);
        assert!(journal.exchange_animation_input(id, false));
        journal.observe("T:CO_01:2278:1");
        journal.finish_restore();
        assert_eq!(journal.snapshot().unwrap(), original);
        assert!(!journal.pna_input_enabled());
    }

    #[test]
    fn recorded_text_input_can_require_full_replay_without_new_journal_tokens() {
        for version in ["J1", "J2", "J3", "J4"] {
            let original = format!(
                "{version};1,resources:abc=;1,T:CO_01:2278:1=;1,a:1=true;1,T:CO_01:2323:2="
            );
            let mut journal = Journal::new(&original).unwrap();
            journal.observe("resources:abc");
            journal.observe("T:CO_01:2278:1");
            assert!(!journal.requires_input_replay());
            assert_eq!(journal.exchange("a:1", "false"), "true");
            // The VM has applied the already recorded text decision and reports
            // its actual animation side effect, without adding a host decision.
            journal.mark_animation_input_accepted();
            assert!(journal.requires_input_replay());
            assert_eq!(journal.unavailable_snapshot_event(), "S\t-\ttrue\t");
            journal.observe("T:CO_01:2323:2");
            assert!(journal.at_target());
            assert_eq!(journal.snapshot().unwrap(), original);
            assert_eq!(
                journal.snapshot_event("T"),
                format!("S\tT\ttrue\t{original}")
            );
            journal.finish_restore();
            journal.disable();
            assert_eq!(journal.snapshot_event("T"), "S\t-\ttrue\t");
        }
    }

    #[test]
    fn ordinary_and_callback_snapshots_do_not_require_accepted_animation_input() {
        let mut journal = Journal::new("").unwrap();
        journal.observe("checkpoint:false");
        journal.exchange("skip", "false");
        journal.observe("resources:abc");
        journal.observe("T:CO_01:2278:1");
        assert!(journal.snapshot_event("T").starts_with("S\tT\tfalse\tJ11;"));
        let mut restored = Journal::new(&journal.snapshot().unwrap()).unwrap();
        for identity in [
            "checkpoint:false",
            "skip",
            "resources:abc",
            "T:CO_01:2278:1",
        ] {
            restored.exchange(identity, "unused");
        }
        assert!(restored.at_target());
        restored.finish_restore();
        restored.observe("checkpoint:true");
        restored.exchange("skip", "false");
        restored.observe("T:CO_01:2323:2");
        assert!(restored
            .snapshot_event("T")
            .starts_with("S\tT\tfalse\tJ11;"));
        // Ordinary PC/marker saves remain eligible after leaving the callback;
        // neither J2 nor a fingerprint implies animation input history.
        let legacy = Journal::new("J1;1,T:CO_01:2278:1=").unwrap();
        assert_eq!(legacy.snapshot_event("T"), "S\tT\tfalse\tJ1");
    }

    #[test]
    fn natural_animation_boundary_does_not_force_later_text_or_marker_journal() {
        let mut journal = Journal::new("").unwrap();
        journal.observe("resources:abc");
        journal.observe_animation_boundary("CO_01", 1299, 1);
        assert!(journal.snapshot_event("B").starts_with("S\tB\ttrue\tJ11;"));
        assert!(!journal.exchange_animation_input(1, false));
        journal.observe("animation-end:1");
        assert_eq!(journal.unavailable_snapshot_event(), "S\t-\tfalse\t");
        journal.observe("T:CO_01:2278:1");
        assert!(journal.snapshot_event("T").starts_with("S\tT\tfalse\tJ11;"));
        let mut restored = Journal::new(&journal.snapshot().unwrap()).unwrap();
        restored.observe("resources:abc");
        restored.observe_animation_boundary("CO_01", 1299, 1);
        assert!(!restored.exchange_animation_input(1, true));
        restored.observe("animation-end:1");
        restored.observe("T:CO_01:2278:1");
        assert!(restored.at_target());
        assert!(restored
            .snapshot_event("T")
            .starts_with("S\tT\tfalse\tJ11;"));
    }

    #[test]
    fn animation_boundary_and_decisions_replay_in_j5() {
        let mut journal = Journal::new("").unwrap();
        assert!(!journal.legacy());
        journal.observe("animation-wait:CO_01:1299:1");
        journal.exchange("skip", "false");
        journal.observe("resources:abc");
        journal.observe_animation_boundary("CO_01", 1299, 1);
        let boundary = journal.snapshot().unwrap();
        assert!(boundary.starts_with("J11;"));
        let mut restored = Journal::new(&boundary).unwrap();
        restored.observe("animation-wait:CO_01:1299:1");
        restored.exchange("skip", "true");
        restored.observe("resources:abc");
        assert!(!restored.at_target());
        restored.observe_animation_boundary("CO_01", 1299, 1);
        assert!(restored.at_target());
        restored.finish_restore();
        restored.observe("animation-poll:1");
        restored.exchange("skip", "false");
        assert!(restored.exchange_animation_input(1, true));
        restored.observe("animation-end:1");
        restored.exchange("skip", "false");
        restored.observe("T:CO_01:2278:1");
        let continued = restored.snapshot().unwrap();
        let mut replay = Journal::new(&continued).unwrap();
        for identity in [
            "animation-wait:CO_01:1299:1",
            "skip",
            "resources:abc",
            "B:CO_01:1299:1",
            "animation-poll:1",
            "skip",
            "ap:1",
            "animation-end:1",
            "skip",
            "T:CO_01:2278:1",
        ] {
            if identity == "B:CO_01:1299:1" {
                replay.observe_animation_boundary("CO_01", 1299, 1);
            } else if identity == "ap:1" {
                assert!(replay.exchange_animation_input(1, false));
            } else {
                replay.exchange(identity, "unused");
            }
        }
        assert!(replay.at_target());
        assert!(replay.snapshot_event("T").starts_with("S\tT\ttrue\tJ11;"));
        assert_eq!(replay.snapshot().unwrap(), continued);
    }

    #[test]
    fn legacy_journal_keeps_version_and_requires_explicit_animation_omission() {
        let original = "J1;1,effect:16=;1,skip=false;1,T:CO_01:2278:1=";
        let mut journal = Journal::new(original).unwrap();
        assert!(journal.legacy());
        // The bridge omits only the five new animation event variants for J1;
        // the original effect/timing decisions still have to match exactly.
        for identity in ["effect:16", "skip", "T:CO_01:2278:1"] {
            journal.exchange(identity, "unused");
        }
        assert!(journal.at_target());
        assert_eq!(journal.snapshot().unwrap(), original);
        journal.finish_restore();
        journal.disable();
        assert!(!journal.available());
        assert!(journal.snapshot().is_none());
        assert!(Journal::new("J1;1,B:CO_01:1299:1=").is_err());
    }

    #[test]
    #[should_panic(expected = "checkpoint journal divergence")]
    fn j2_unknown_identity_is_not_skipped() {
        let mut journal = Journal::new("J2;1,unknown-animation:1=;1,B:CO_01:1299:1=").unwrap();
        journal.observe("animation-wait:CO_01:1299:1");
    }

    #[test]
    fn movie_prepare_mode_result_and_skip_replay_before_text_or_wait_boundary() {
        for mode in [1, 2] {
            for result in [format!("F1:{}", "ab".repeat(32)), "none".to_owned()] {
                for boundary in ["T:CO_01:2278:1", "W:CO_01:2278:2:true"] {
                    let play = format!("movie:1273:{mode}");
                    let completion = format!("movie-result:1273:{mode}");
                    let mut journal = Journal::new("").unwrap();
                    journal.observe("prepare:OP.cmv");
                    assert_eq!(journal.exchange("skip", "false"), "false");
                    journal.observe(&play);
                    assert_eq!(journal.exchange("skip", "false"), "false");
                    assert_eq!(journal.exchange(&completion, &result), result);
                    journal.observe(boundary);
                    let saved = journal.snapshot().unwrap();
                    let mut replay = Journal::new(&saved).unwrap();
                    replay.observe("prepare:OP.cmv");
                    assert_eq!(replay.exchange("skip", "true"), "false");
                    replay.observe(&play);
                    assert_eq!(replay.exchange("skip", "true"), "false");
                    assert_eq!(replay.exchange(&completion, "unused-live-result"), result);
                    assert!(!replay.at_target());
                    replay.observe(boundary);
                    assert!(replay.at_target());
                    assert_eq!(replay.snapshot().unwrap(), saved);
                    replay.finish_restore();
                    assert_eq!(replay.exchange("p:3", "true"), "true");
                }
            }
        }
    }
    #[test]
    fn idle_runs_replay_exactly_and_continue_after_target() {
        let mut journal = Journal::new("").unwrap();
        for _ in 0..10000 {
            assert_eq!(journal.exchange("p:1", "false"), "false");
        }
        journal.observe("W:CO_01:2278:2:true");
        let encoded = journal.snapshot().unwrap();
        assert!(encoded.len() < 100);
        let mut replay = Journal::new(&encoded).unwrap();
        for _ in 0..10000 {
            assert_eq!(replay.exchange("p:1", "true"), "false");
        }
        assert!(!replay.at_target());
        replay.observe("W:CO_01:2278:2:true");
        assert!(replay.at_target());
        assert_eq!(replay.snapshot().unwrap(), encoded);
        replay.finish_restore();
        assert_eq!(replay.exchange("p:2", "true"), "true");
    }
    #[test]
    fn interleaved_idle_runs_are_compact_and_disabling_rejects_snapshots() {
        let mut journal = Journal::new("").unwrap();
        assert!(!journal.restoring());
        for _ in 0..10000 {
            journal.observe("poll:1");
            journal.exchange("skip", "false");
            journal.exchange("p:1", "false");
            journal.observe("tick:16");
            journal.exchange("skip", "false");
        }
        journal.observe("T:CO_01:2278:1");
        let encoded = journal.snapshot().unwrap();
        assert!(encoded.len() < 200, "{}", encoded.len());
        let mut replay = Journal::new(&encoded).unwrap();
        assert!(replay.restoring());
        for _ in 0..10000 {
            replay.observe("poll:1");
            replay.exchange("skip", "true");
            assert_eq!(replay.exchange("p:1", "true"), "false");
            replay.observe("tick:16");
            replay.exchange("skip", "true");
        }
        replay.observe("T:CO_01:2278:1");
        assert!(replay.at_target());
        assert_eq!(replay.snapshot().unwrap(), encoded);
        replay.disable();
        assert!(replay.snapshot().is_none());
    }
    #[test]
    fn long_j11_route_crosses_the_former_event_limit_and_replays() {
        let mut journal = Journal::new("").unwrap();
        for _ in 0..500_000 {
            assert_eq!(journal.exchange("p:23", "false"), "false");
            journal.observe("tick:16");
        }
        journal.observe("T:IYO_12:110237:23");
        assert_eq!(journal.recorded_events, 1_000_001);
        let encoded = journal.snapshot().expect("long route checkpoint");
        assert_eq!(
            encoded,
            "J11;500000,p:23=false|tick:16=;1,T:IYO_12:110237:23="
        );
        drop(journal);

        let mut restored = Journal::new(&encoded).unwrap();
        for _ in 0..500_000 {
            assert_eq!(restored.exchange("p:23", "true"), "false");
            restored.observe("tick:16");
        }
        assert!(!restored.at_target());
        restored.observe("T:IYO_12:110237:23");
        assert!(restored.at_target());
        restored.finish_restore();
        assert_eq!(restored.snapshot().as_deref(), Some(encoded.as_str()));
    }

    #[test]
    fn bounds_expansion_and_live_recording() {
        let too_many_events = format!("J11;{MAX_EVENTS},tick:16=;1,T:a=");
        assert_eq!(
            Journal::new(&too_many_events).err().as_deref(),
            Some("Journal exceeds supported replay limit")
        );
        let token = format!("p:23={}", "x".repeat(64));
        let count = MAX_DECODED_BYTES / token.len() + 1;
        assert!(count < MAX_EVENTS);
        let too_many_bytes = format!("J11;{count},{token};1,T:a=");
        assert_eq!(
            Journal::new(&too_many_bytes).err().as_deref(),
            Some("Journal exceeds supported replay limit")
        );
        assert!(Journal::new("J1;18446744073709551615,a=|b=;1,T:a=").is_err());

        let mut journal = Journal::new("").unwrap();
        journal.mark_timed_text();
        for _ in 1..MAX_EVENTS {
            journal.observe("tick:16");
        }
        journal.observe("T:a");
        let encoded = journal.snapshot().expect("last available checkpoint");
        assert!(Journal::new(&encoded).is_ok());
        journal.observe("tick:16");
        assert!(!journal.available());
        assert!(journal.snapshot().is_none());
        assert!(journal.runs.is_empty());
        assert_eq!(journal.snapshot_event("T"), "S\t-\ttrue\t");
    }
    #[test]
    fn rejects_versions_runs_and_nonboundary_endpoints() {
        for value in [
            "J12;1,T:a=",
            "J1",
            "J1;0,T:a=",
            "J1;1,p:1=false",
            "J1;2,T:a=",
        ] {
            assert!(Journal::new(value).is_err(), "{value}");
        }
    }
    #[test]
    #[should_panic(expected = "checkpoint journal divergence")]
    fn refuses_changed_wait_identity() {
        let mut journal = Journal::new("J1;1,T:CO_01:2278:1=").unwrap();
        journal.observe("T:CO_01:2278:2");
    }
}

#[derive(Clone, Copy)]
pub(crate) struct JournalCursor {
    version: u8,
    requires_replay: bool,
    run_count: usize,
    last_count: usize,
    available: bool,
}
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct JournalPrefix {
    version: u8,
    requires_replay: bool,
    runs: Vec<(usize, String)>,
    available: bool,
}
struct PrefixPosition {
    version: u8,
    runs_consumed: usize,
    front_consumed: usize,
    events: usize,
    bytes: usize,
}
impl Journal {
    pub(crate) fn cursor(&self) -> JournalCursor {
        JournalCursor {
            version: self.version,
            requires_replay: self.requires_replay,
            run_count: self.runs.len(),
            last_count: self.runs.last().map_or(0, |(count, _)| *count),
            available: self.available,
        }
    }
    pub(crate) fn prefix_at(&self, cursor: JournalCursor) -> Result<JournalPrefix, String> {
        if !self.available
            || !cursor.available
            || self.version != cursor.version
            || self.runs.len() < cursor.run_count
        {
            return Err("snapshot journal prefix no longer available".into());
        }
        let mut runs = self.runs[..cursor.run_count].to_vec();
        if let Some((count, _)) = runs.last_mut() {
            if *count < cursor.last_count {
                return Err("snapshot journal prefix changed".into());
            }
            *count = cursor.last_count;
        }
        Ok(JournalPrefix {
            version: cursor.version,
            requires_replay: cursor.requires_replay,
            runs,
            available: cursor.available,
        })
    }
    /// Last published text in the authoritative target trace. Phase/marker/wait
    /// endpoints can then resume from this unique pretext and replay their tail.
    pub(crate) fn restore_anchor_location(
        &self,
        target_script: &str,
    ) -> Result<Option<(String, usize)>, String> {
        for (_, token) in self
            .replay
            .iter()
            .rev()
            .filter(|(_, token)| token.starts_with("T:"))
        {
            let identity = token
                .split_once('=')
                .ok_or("invalid snapshot text journal token")?
                .0;
            let mut fields = identity[2..].rsplitn(3, ':');
            fields
                .next()
                .and_then(|id| id.parse::<u64>().ok())
                .ok_or("invalid snapshot text wait ID")?;
            let pc = fields
                .next()
                .and_then(|pc| pc.parse::<usize>().ok())
                .ok_or("invalid snapshot text PC")?;
            let script = fields
                .next()
                .filter(|script| !script.is_empty())
                .ok_or("invalid snapshot text script")?;
            if script == target_script {
                return Ok(Some((script.to_owned(), pc)));
            }
        }
        Ok(None)
    }
    #[cfg(test)]
    pub(crate) fn prefix(&self) -> JournalPrefix {
        JournalPrefix {
            version: self.version,
            requires_replay: self.requires_replay,
            runs: self.runs.clone(),
            available: self.available,
        }
    }
    pub(crate) fn validate_prefix(&self, prefix: &JournalPrefix) -> Result<(), String> {
        self.prefix_position(prefix).map(|_| ())
    }
    fn prefix_position(&self, prefix: &JournalPrefix) -> Result<PrefixPosition, String> {
        if !(1..=11).contains(&prefix.version) {
            return Err("unsupported snapshot journal version".into());
        }
        // A sidecar preserves the source contract only for an unused PC-only
        // journal. Validation does not change even that journal until success.
        let version = if !self.restoring && self.runs.is_empty() && self.recorded_events == 0 {
            prefix.version
        } else {
            self.version
        };
        if prefix.version != version || !prefix.available {
            return Err("snapshot journal version/availability mismatch".into());
        }
        let mut position = PrefixPosition {
            version,
            runs_consumed: 0,
            front_consumed: 0,
            events: 0,
            bytes: 0,
        };
        for (count, token) in &prefix.runs {
            if *count == 0 {
                return Err("snapshot has empty journal run".into());
            }
            position.events = position
                .events
                .checked_add(*count)
                .ok_or("snapshot journal count overflow")?;
            position.bytes = token
                .len()
                .checked_mul(*count)
                .and_then(|n| position.bytes.checked_add(n))
                .ok_or("snapshot journal size overflow")?;
            if position.events > MAX_EVENTS || position.bytes > MAX_DECODED_BYTES {
                return Err("snapshot journal prefix exceeds limits".into());
            }
            if self.restoring {
                let mut remaining = *count;
                while remaining != 0 {
                    let Some((pending_count, pending_token)) =
                        self.replay.get(position.runs_consumed)
                    else {
                        return Err("snapshot journal prefix exceeds target".into());
                    };
                    if pending_token != token {
                        return Err("snapshot journal prefix differs from target".into());
                    }
                    let consumed = remaining.min(*pending_count - position.front_consumed);
                    remaining -= consumed;
                    position.front_consumed += consumed;
                    if position.front_consumed == *pending_count {
                        position.runs_consumed += 1;
                        position.front_consumed = 0;
                    }
                }
            }
        }
        Ok(position)
    }
    pub(crate) fn resume_prefix(&mut self, prefix: JournalPrefix) -> Result<(), String> {
        let position = self.prefix_position(&prefix)?;
        self.replay.drain(..position.runs_consumed);
        if position.front_consumed != 0 {
            self.replay.front_mut().unwrap().0 -= position.front_consumed;
        }
        self.version = position.version;
        self.runs = prefix.runs;
        self.recorded_events = position.events;
        self.recorded_bytes = position.bytes;
        self.requires_replay = prefix.requires_replay;
        Ok(())
    }
}

#[cfg(test)]
mod snapshot_prefix_tests {
    use super::*;
    fn state(journal: &Journal) -> Vec<u8> {
        bincode::serialize(&(
            journal.version,
            journal.requires_replay,
            &journal.runs,
            &journal.replay,
            journal.restoring,
            journal.available,
            journal.recorded_events,
            journal.recorded_bytes,
        ))
        .unwrap()
    }
    #[test]
    fn rejected_prefix_leaves_every_journal_field_and_replay_unchanged() {
        for pc_only in [false, true] {
            for variant in 0..7 {
                let mut journal = if pc_only {
                    Journal::new_session("", true).unwrap()
                } else {
                    Journal::new("J11;1,T:S:7:0=;3,p:0=false;1,T:S:12:1=").unwrap()
                };
                let mut prefix = JournalPrefix {
                    version: 11,
                    requires_replay: true,
                    runs: vec![(1, "T:S:7:0=".into()), (2, "p:0=false".into())],
                    available: true,
                };
                match variant {
                    0 => prefix.version = 12,
                    1 => prefix.available = false,
                    2 => prefix.runs[1].0 = 0,
                    3 => prefix.runs[1].0 = MAX_EVENTS,
                    4 => prefix.runs[1] = (MAX_EVENTS - 1, "x".repeat(64)),
                    5 => prefix.runs[1].0 = usize::MAX,
                    _ => {
                        // Mismatch occurs after a valid first run: validation
                        // must not advance the authoritative replay cursor.
                        prefix.runs[1].1 = "p:wrong=false".into();
                        if pc_only {
                            prefix.available = false;
                        }
                    }
                }
                let before = state(&journal);
                assert!(
                    journal.validate_prefix(&prefix).is_err(),
                    "{pc_only}/{variant}"
                );
                assert_eq!(state(&journal), before);
                assert!(
                    journal.resume_prefix(prefix).is_err(),
                    "{pc_only}/{variant}"
                );
                assert_eq!(state(&journal), before);
            }
        }
    }
    #[test]
    fn owned_prefix_moves_strings_and_preserves_all_versions_and_snapshot_bytes() {
        for version in 1..=11 {
            let mut source = Journal::new("").unwrap();
            source.version = version;
            source.observe("T:S:7:0");
            source.exchange("p:0", "false");
            source.exchange("p:0", "false");
            let prefix = source.prefix();
            let encoded = bincode::serialize(&prefix).unwrap();
            let runs_address = prefix.runs.as_ptr();
            let string_address = prefix.runs[1].1.as_ptr();
            let mut restored = Journal::new_session("", true).unwrap();
            restored.resume_prefix(prefix).unwrap();
            assert_eq!(restored.runs.as_ptr(), runs_address);
            assert_eq!(restored.runs[1].1.as_ptr(), string_address);
            assert_eq!(bincode::serialize(&restored.prefix()).unwrap(), encoded);
            for journal in [&mut source, &mut restored] {
                journal.exchange("p:0", "true");
                journal.observe("T:S:12:1");
            }
            assert_eq!(restored.snapshot(), source.snapshot());
        }
    }
    #[test]
    fn checked_cursor_handles_partial_and_split_runs_without_copying_replay_strings() {
        let mut journal = Journal::new("J11;1,T:S:7:0=;3,p:0=false;1,T:S:12:1=").unwrap();
        let replay_string = journal.replay[1].1.as_ptr();
        let prefix = JournalPrefix {
            version: 11,
            requires_replay: false,
            runs: vec![
                (1, "T:S:7:0=".into()),
                (1, "p:0=false".into()),
                (1, "p:0=false".into()),
            ],
            available: true,
        };
        journal.resume_prefix(prefix).unwrap();
        assert_eq!(journal.replay[0].0, 1);
        assert_eq!(journal.replay[0].1.as_ptr(), replay_string);
        assert_eq!(journal.exchange("p:0", ""), "false");
        journal.observe("T:S:12:1");
        assert!(journal.at_target());
        let mut too_short = Journal::new("J11;1,T:S:7:0=").unwrap();
        let before = state(&too_short);
        let prefix = journal.prefix();
        assert!(too_short.resume_prefix(prefix).is_err());
        assert_eq!(state(&too_short), before);
    }
    #[test]
    fn compressed_prefix_keeps_tail_and_reconstructs_identical_full_journal() {
        let mut source = Journal::new_session("", true).unwrap();
        source.observe("T:S:7:0");
        source.exchange("p:0", "false");
        source.exchange("p:0", "false");
        let prefix = source.prefix();
        source.exchange("p:0", "true");
        source.observe("T:S:12:1");
        let full = source.snapshot().unwrap();
        let mut restored = Journal::new(&full).unwrap();
        restored.resume_prefix(prefix.clone()).unwrap();
        assert_eq!(restored.exchange("p:0", ""), "true");
        restored.observe("T:S:12:1");
        assert!(restored.at_target());
        assert_eq!(restored.snapshot().unwrap(), full);
        let mut wrong = Journal::new("J7;1,T:S:99:0=").unwrap();
        assert!(wrong.resume_prefix(prefix).is_err());
        assert!(wrong.runs.is_empty());
    }
    #[test]
    fn pc_only_sidecar_preserves_source_contract_without_upgrading_explicit_journals() {
        let mut source = Journal::new("").unwrap();
        source.observe("T:S:7:0");
        let prefix = source.prefix();
        let mut pc_only = Journal::new_session("", true).unwrap();
        pc_only.resume_prefix(prefix.clone()).unwrap();
        assert_eq!(pc_only.version, 11);
        assert!(!pc_only.restoring());
        let mut explicit = Journal::new("J7;1,T:S:7:0=").unwrap();
        assert!(explicit.resume_prefix(prefix).is_err());
        assert_eq!(explicit.version, 7);
    }
}

#[cfg(test)]
mod snapshot_cursor_tests {
    use super::*;
    #[test]
    fn append_cursor_freezes_rle_tail_count_and_flags_without_copying_prefix() {
        let mut journal = Journal::new("").unwrap();
        journal.observe("T:S:7:1");
        journal.exchange("p:1", "false");
        let cursor = journal.cursor();
        for _ in 0..9000 {
            journal.exchange("p:1", "false");
        }
        journal.mark_timed_text();
        journal.observe("T:S:9:2");
        let prefix = journal.prefix_at(cursor).unwrap();
        assert_eq!(
            prefix.runs,
            vec![(1, "T:S:7:1=".into()), (1, "p:1=false".into())]
        );
        assert!(!prefix.requires_replay);
    }
    #[test]
    fn phase_target_chooses_last_published_text_in_its_own_script() {
        let journal =
            Journal::new("J7;1,T:ROOT:7:1=;1,T:ROOT:9:2=;1,T:CALLBACK:17:3=;1,P:ROOT:9:2:88=")
                .unwrap();
        assert_eq!(
            journal.restore_anchor_location("ROOT").unwrap(),
            Some(("ROOT".into(), 9))
        );
        assert_eq!(journal.restore_anchor_location("OTHER").unwrap(), None);
        let pure = Journal::new("J8;1,Q:ROOT:29:1:2=").unwrap();
        assert_eq!(pure.restore_anchor_location("ROOT").unwrap(), None);
    }
}
