//! Untranslated, unvoiced, unoverridden history subset of 4C6720/4C6AD0.
//! This does not claim a save format or implement history-screen rendering.
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TextHistoryEntry {
    pub script: Vec<u16>,
    pub line_id: u32,
    /// Before markup removal, including K/P controls.
    pub raw_text: Vec<u16>,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TextHistoryRecord<C = Vec<u8>> {
    /// Native scalar +0; interpretation belongs to the message configuration.
    pub mode: u32,
    pub speaker: Vec<u16>,
    pub checkpoint: C,
    /// Count of the native 24-byte metadata records, not a script PC.
    pub metadata_index: u32,
    pub entries: Vec<TextHistoryEntry>,
}
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UnvoicedTextHistory<C = Vec<u8>> {
    pending: Vec<TextHistoryEntry>,
    records: VecDeque<TextHistoryRecord<C>>,
    previous: Option<TextHistoryRecord<C>>,
}
impl<C> Default for UnvoicedTextHistory<C> {
    fn default() -> Self {
        Self {
            pending: vec![],
            records: VecDeque::new(),
            previous: None,
        }
    }
}
impl<C: Clone> UnvoicedTextHistory<C> {
    /// Transform only host checkpoints; retain every pending/archived record.
    pub fn map_checkpoints<D: Clone>(
        &self,
        mut map: impl FnMut(&C) -> D,
    ) -> UnvoicedTextHistory<D> {
        let mut record = |record: &TextHistoryRecord<C>| TextHistoryRecord {
            mode: record.mode,
            speaker: record.speaker.clone(),
            checkpoint: map(&record.checkpoint),
            metadata_index: record.metadata_index,
            entries: record.entries.clone(),
        };
        UnvoicedTextHistory {
            pending: self.pending.clone(),
            records: self.records.iter().map(&mut record).collect(),
            previous: self.previous.as_ref().map(&mut record),
        }
    }

    /// Caller must reject translation, text overrides and voice metadata before
    /// entering this subset. Such data cannot be silently discarded here.
    pub fn append(&mut self, entry: TextHistoryEntry) {
        self.pending.push(entry);
    }
    pub fn pending(&self) -> &[TextHistoryEntry] {
        &self.pending
    }
    pub fn records(&self) -> &VecDeque<TextHistoryRecord<C>> {
        &self.records
    }
    pub fn previous(&self) -> Option<&TextHistoryRecord<C>> {
        self.previous.as_ref()
    }

    /// Native normal 14 uses keep_speaker=true and clear_speaker=false.
    /// Returns true iff a nonempty pending batch was archived. The caller must
    /// reset its override state only on true (native allocates a fresh object).
    pub fn finalize(&mut self, state: HistoryFinalize<C>, speaker: &mut Vec<u16>) -> bool {
        if self.pending.is_empty() {
            return false;
        }
        if self.records.len() == 250 {
            self.records.pop_front();
        }
        let mut record = TextHistoryRecord {
            mode: state.mode,
            speaker: speaker.clone(),
            checkpoint: state.source_checkpoint,
            metadata_index: state.metadata_index,
            entries: std::mem::take(&mut self.pending),
        };
        if state.keep_speaker {
            self.previous = Some(record.clone());
        } else {
            record.speaker.clear();
        }
        record.checkpoint = state.archive_checkpoint;
        self.records.push_back(record);
        if state.clear_speaker {
            speaker.clear();
        }
        true
    }
}
#[derive(Debug, Clone, Copy)]
pub struct HistoryFinalize<C = Vec<u8>> {
    pub mode: u32,
    pub source_checkpoint: C,
    pub archive_checkpoint: C,
    pub metadata_index: u32,
    pub keep_speaker: bool,
    pub clear_speaker: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }
    fn entry(script: &str, id: u32, text: &str) -> TextHistoryEntry {
        TextHistoryEntry {
            script: wide(script),
            line_id: id,
            raw_text: wide(text),
        }
    }
    #[test]
    fn checkpoint_mapping_retains_previous_pending_and_all_archive_metadata() {
        let mut state = crate::TextState::<u32>::default();
        state.history.append(entry("ROOT", 3, "first%K"));
        state.history.finalize(
            HistoryFinalize {
                mode: 7,
                source_checkpoint: 41,
                archive_checkpoint: 42,
                metadata_index: 19,
                keep_speaker: true,
                clear_speaker: false,
            },
            &mut wide("Alice"),
        );
        state.history.append(entry("CHILD", 4, "next%P"));
        let mapped = state.map_checkpoints(|checkpoint| checkpoint.to_string());
        assert_eq!(mapped.history.previous().unwrap().checkpoint, "41");
        assert_eq!(mapped.history.records().front().unwrap().checkpoint, "42");
        let restored = mapped.map_checkpoints(|checkpoint| checkpoint.parse::<u32>().unwrap());
        assert_eq!(
            bincode::serialize(&restored).unwrap(),
            bincode::serialize(&state).unwrap()
        );
    }

    #[test]
    fn original_archive_observations() {
        for row in include_str!("../../../tests/compatibility/ws2-text-history-evidence.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
        {
            let v: Vec<u32> = row.split_whitespace().map(|s| s.parse().unwrap()).collect();
            let [keep, clear, existing, append, count, speaker_empty, previous_changed, first_mode, override_created] =
                v[..]
            else {
                panic!("bad fixture");
            };
            let mut h = UnvoicedTextHistory::default();
            for mode in 0..existing {
                h.records.push_back(TextHistoryRecord {
                    mode,
                    speaker: vec![],
                    checkpoint: vec![],
                    metadata_index: 0,
                    entries: vec![],
                });
            }
            let old = TextHistoryRecord {
                mode: 99,
                speaker: wide("Previous"),
                checkpoint: b"old".to_vec(),
                metadata_index: 99,
                entries: vec![],
            };
            h.previous = Some(old.clone());
            let expected = vec![entry("SCENE", 9, "One%K"), entry("OTHER", 10, "Two%K%P")];
            if append != 0 {
                for e in &expected {
                    h.append(e.clone());
                }
            }
            let mut speaker = wide("Alice");
            assert_eq!(
                u32::from(h.finalize(
                    HistoryFinalize {
                        mode: 7,
                        source_checkpoint: b"initial".to_vec(),
                        archive_checkpoint: b"commit".to_vec(),
                        metadata_index: 3,
                        keep_speaker: keep != 0,
                        clear_speaker: clear != 0
                    },
                    &mut speaker
                )),
                override_created
            );
            assert_eq!(h.records.len() as u32, count);
            assert_eq!(u32::from(speaker.is_empty()), speaker_empty);
            assert_eq!(
                h.records.front().map(|r| r.mode).unwrap_or(u32::MAX),
                first_mode
            );
            assert_eq!(u32::from(h.previous() != Some(&old)), previous_changed);
            assert!(h.pending().is_empty());
            if append != 0 {
                let record = h.records.back().unwrap();
                assert_eq!(record.entries, expected);
                assert_eq!(record.checkpoint, b"commit");
                assert_eq!(record.metadata_index, 3);
                assert_eq!(
                    record.speaker,
                    if keep != 0 { wide("Alice") } else { vec![] }
                );
                if keep != 0 {
                    assert_eq!(h.previous().unwrap().checkpoint, b"initial");
                    assert_eq!(h.previous().unwrap().entries, expected);
                }
            }
        }
    }
}
