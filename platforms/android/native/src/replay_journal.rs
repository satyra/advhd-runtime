use std::collections::VecDeque;

const MAX_EVENTS: usize = 1_000_000;
const MAX_DECODED_BYTES: usize = 64 * 1024 * 1024;

/// Versioned host decisions, cut only at a published text/wait boundary.
/// Runs compress idle false polls without changing their ordering.
pub(crate) struct Journal {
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
        let mut decoded_events = 0usize;
        let mut decoded_bytes = 0usize;
        if !encoded.is_empty() {
            let mut parts = encoded.split(';');
            if parts.next() != Some("J1") {
                return Err("Unsupported checkpoint journal version".into());
            }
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
            if end.0 != 1 || !(end.1.starts_with("T:") || end.1.starts_with("W:")) {
                return Err("Journal must end at a text/wait boundary".into());
            }
        }
        Ok(Self {
            runs: Vec::new(),
            restoring: !encoded.is_empty(),
            replay,
            available: true,
            recorded_events: 0,
            recorded_bytes: 0,
        })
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
    pub fn snapshot(&self) -> Option<String> {
        if !self.available {
            return None;
        }
        let mut encoded = vec!["J1".to_owned()];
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
    fn bounds_expansion_and_live_recording() {
        assert!(Journal::new("J1;1000001,p:1=false|tick:16=;1,T:a=").is_err());
        assert!(Journal::new("J1;18446744073709551615,a=|b=;1,T:a=").is_err());
        let mut journal = Journal::new("").unwrap();
        journal.recorded_events = MAX_EVENTS;
        journal.observe("tick:16");
        assert!(journal.snapshot().is_none());
        assert!(journal.runs.is_empty());
    }
    #[test]
    fn rejects_versions_runs_and_nonboundary_endpoints() {
        for value in [
            "J2;1,T:a=",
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
