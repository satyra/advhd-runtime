//! Lossless final host state for the existing Android restore-only event path.
//! Text T is projected to H by QuietEvents before it reaches this reducer.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct HostState {
    pub(crate) speaker: String,
    pub(crate) speaker_alpha_touched: bool,
    pub(crate) history: Vec<String>,
    pub(crate) gestures: Option<GestureState>,
    /// The original L boolean; Android sets callbackRequiresJournal to its inverse.
    pub(crate) callback_allowed: Option<bool>,
    pub(crate) resources: Option<String>,
    pub(crate) gallery: BTreeSet<String>,
    pub(crate) loop_ordinals: BTreeMap<String, i32>,
    pub(crate) voice_ordinals: BTreeMap<String, i32>,
    pub(crate) replayed_gain_bases: BTreeMap<String, i32>,
    /// Replacement removes the old slot first, then appends the retained source.
    pub(crate) sounds: Vec<SoundState>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct GestureState {
    pub(crate) gestures_disabled: bool,
    pub(crate) data_disabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct SoundState {
    /// The complete A command. After P, fields 9 and 11 contain the pan with
    /// enable_pan=true and the final associated flag, respectively.
    pub(crate) command: [String; 12],
    /// Final field 9 with enable_pan=false, including earlier associated->plain P.
    pub(crate) pan_disabled: i32,
}

impl HostState {
    pub(crate) fn from_events(events: &[String]) -> Result<Self, String> {
        let mut state = Self::default();
        for event in events {
            state.apply(event)?;
        }
        Ok(state)
    }

    pub(crate) fn apply(&mut self, event: &str) -> Result<(), String> {
        let kind = event.split('\t').next().unwrap();
        match kind {
            "N" => {
                self.speaker = payload(event, kind)?.to_owned();
                self.speaker_alpha_touched = true;
            }
            "H" => self.history.push(payload(event, kind)?.to_owned()),
            "I" => {
                if event != "I" {
                    return Err(format!("host state I has unexpected payload: {event:?}"));
                }
                self.speaker.clear();
                self.history.clear();
            }
            "G" => {
                let fields = fields::<3>(event, kind)?;
                let gestures_disabled = boolean(fields[1], kind)?;
                let data_disabled = boolean(fields[2], kind)?;
                self.gestures = Some(GestureState {
                    gestures_disabled,
                    data_disabled,
                });
            }
            "L" => self.callback_allowed = Some(boolean(payload(event, kind)?, kind)?),
            "RESOURCE" => self.resources = Some(payload(event, kind)?.to_owned()),
            "GAL" => {
                self.gallery.extend(
                    payload(event, kind)?
                        .split(',')
                        .filter(|flag| !flag.is_empty())
                        .map(str::to_owned),
                );
            }
            "A" => {
                let fields = fields::<12>(event, kind)?;
                let repeats = integer(fields[5], kind)?;
                let pan = integer(fields[9], kind)?;
                associated(fields[11], kind)?;
                let slot = fields[1];
                // These counters observe every A, including sources later replaced
                // or stopped. They match Kotlin Int addition and are never cleared by F.
                if fields[2] == "Voice.arc" {
                    let ordinal = self.voice_ordinals.entry(slot.to_owned()).or_default();
                    *ordinal = ordinal.wrapping_add(1);
                }
                if repeats == -1 {
                    let ordinal = self.loop_ordinals.entry(slot.to_owned()).or_default();
                    *ordinal = ordinal.wrapping_add(1);
                }
                self.sounds.retain(|sound| sound.command[1] != slot);
                self.replayed_gain_bases.remove(slot);
                if fields[2] == "Bgm.arc" || fields[2] == "Voice.arc" || repeats == -1 {
                    self.sounds.push(SoundState {
                        command: fields.map(str::to_owned),
                        pan_disabled: pan,
                    });
                }
            }
            "AV" => {
                let fields = fields::<4>(event, kind)?;
                let base = integer(fields[2], kind)?;
                // Android parses the duration before taking its restore-only branch.
                fields[3]
                    .parse::<i64>()
                    .map_err(|_| format!("host state AV invalid duration: {event:?}"))?;
                if self
                    .sounds
                    .iter()
                    .any(|sound| sound.command[1] == fields[1] && sound.command[5] == "-1")
                {
                    self.replayed_gain_bases.insert(fields[1].to_owned(), base);
                }
            }
            "P" => {
                let fields = fields::<4>(event, kind)?;
                let pan = integer(fields[2], kind)?;
                let next_associated = associated(fields[3], kind)?;
                if let Some(sound) = self
                    .sounds
                    .iter_mut()
                    .find(|sound| sound.command[1] == fields[1])
                {
                    let was_associated = sound.command[11] == "1";
                    sound.pan_disabled = if was_associated && !next_associated {
                        0
                    } else {
                        pan
                    };
                    sound.command[9] = pan.to_string();
                    sound.command[11] = fields[3].to_owned();
                }
            }
            "F" => {
                let fields = fields::<3>(event, kind)?;
                self.sounds.retain(|sound| sound.command[1] != fields[1]);
                self.replayed_gain_bases.remove(fields[1]);
            }
            _ => {
                return Err(format!(
                    "unsupported host state event kind={kind:?}: {event:?}"
                ))
            }
        }
        Ok(())
    }

    /// V1 schema, all tokens framed by decimal UTF-16 code-unit length and ':':
    /// version, speaker, alpha-touched, history-count/history*, G-present/G-bools,
    /// L-present/L-original-bool, resource-present/resource, GAL-count/GAL*,
    /// loop-count/(slot,ordinal)*, voice-count/(slot,ordinal)*,
    /// gain-count/(slot,base)*, sound-count/(complete-A,pan-disabled)*.
    /// Optional payloads are present only after a true presence token. Maps and
    /// the flag set are sorted; history and retained source order are preserved.
    pub(crate) fn encode_wire(&self) -> String {
        use std::fmt::Write;
        fn token(output: &mut String, value: &str) {
            write!(output, "{}:{value}", value.encode_utf16().count()).unwrap();
        }
        fn flag(output: &mut String, value: bool) {
            token(output, if value { "true" } else { "false" });
        }
        fn map(output: &mut String, values: &BTreeMap<String, i32>) {
            token(output, &values.len().to_string());
            for (slot, value) in values {
                token(output, slot);
                token(output, &value.to_string());
            }
        }
        let mut output = String::from("HOST_STATE\t");
        token(&mut output, "V1");
        token(&mut output, &self.speaker);
        flag(&mut output, self.speaker_alpha_touched);
        token(&mut output, &self.history.len().to_string());
        for text in &self.history {
            token(&mut output, text);
        }
        flag(&mut output, self.gestures.is_some());
        if let Some(gestures) = &self.gestures {
            flag(&mut output, gestures.gestures_disabled);
            flag(&mut output, gestures.data_disabled);
        }
        flag(&mut output, self.callback_allowed.is_some());
        if let Some(allowed) = self.callback_allowed {
            flag(&mut output, allowed);
        }
        flag(&mut output, self.resources.is_some());
        if let Some(resources) = &self.resources {
            token(&mut output, resources);
        }
        token(&mut output, &self.gallery.len().to_string());
        for gallery in &self.gallery {
            token(&mut output, gallery);
        }
        map(&mut output, &self.loop_ordinals);
        map(&mut output, &self.voice_ordinals);
        map(&mut output, &self.replayed_gain_bases);
        token(&mut output, &self.sounds.len().to_string());
        for sound in &self.sounds {
            token(&mut output, &sound.command.join("\t"));
            token(&mut output, &sound.pan_disabled.to_string());
        }
        output
    }
}

fn payload<'a>(event: &'a str, kind: &str) -> Result<&'a str, String> {
    event
        .split_once('\t')
        .map(|(_, payload)| payload)
        .ok_or_else(|| format!("host state {kind} missing payload: {event:?}"))
}
fn fields<'a, const N: usize>(event: &'a str, kind: &str) -> Result<[&'a str; N], String> {
    event
        .split('\t')
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| format!("host state {kind} expected {N} fields: {event:?}"))
}
fn boolean(value: &str, kind: &str) -> Result<bool, String> {
    value
        .parse()
        .map_err(|_| format!("host state {kind} invalid boolean: {value:?}"))
}
fn integer(value: &str, kind: &str) -> Result<i32, String> {
    value
        .parse()
        .map_err(|_| format!("host state {kind} invalid integer: {value:?}"))
}
fn associated(value: &str, kind: &str) -> Result<bool, String> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(format!(
            "host state {kind} invalid associated pan flag: {value:?}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reduce(events: &[&str]) -> HostState {
        HostState::from_events(
            &events
                .iter()
                .map(|event| (*event).to_owned())
                .collect::<Vec<_>>(),
        )
        .unwrap()
    }
    fn sound<'a>(state: &'a HostState, slot: &str) -> &'a SoundState {
        state
            .sounds
            .iter()
            .find(|sound| sound.command[1] == slot)
            .unwrap()
    }

    #[test]
    fn old_restore_sequence_keeps_source_replacement_stop_order_and_both_ordinals() {
        // Independent expected state of MainActivity's restore-only A/F/AV path:
        // finite SE replaces/removes a retained source, F never erases ordinals.
        let events = [
            "A\tx\tSe.arc\t0\t20\t-1\t700\t0\t0\t100\t2\t1",
            "AV\tx\t600\t50",
            "A\tv\tVoice.arc\t20\t10\t0\t1000\t0\t0\t5\t1\t0",
            "A\tb\tBgm.arc\t30\t50\t0\t800\t0\t0\t0\t2\t0",
            "A\tx\tSe.arc\t90\t10\t0\t700\t0\t0\t0\t1\t0",
            "F\tv\t0",
            "A\tv\tVoice.arc\t100\t20\t-1\t900\t0\t0\t4\t1\t0",
            "AV\tv\t333\t200",
            "A\tb\tBgm.arc\t120\t30\t-1\t800\t0\t0\t0\t2\t0",
            "AV\tb\t444\t0",
            "AV\tmissing\t10\t0",
            "F\tx\t123",
            "F\tv\t25",
            "A\tv\tVoice.arc\t200\t30\t0\t900\t0\t0\t7\t1\t0",
            "AV\tv\t222\t10",
        ];
        let state = reduce(&events);
        assert_eq!(
            state
                .sounds
                .iter()
                .map(|sound| sound.command[1].as_str())
                .collect::<Vec<_>>(),
            ["b", "v"]
        );
        assert_eq!(
            state.loop_ordinals,
            BTreeMap::from([("b".into(), 1), ("v".into(), 1), ("x".into(), 1)])
        );
        assert_eq!(state.voice_ordinals, BTreeMap::from([("v".into(), 3)]));
        assert_eq!(
            state.replayed_gain_bases,
            BTreeMap::from([("b".into(), 444)])
        );
        assert_eq!(sound(&state, "b").command.join("\t"), events[8]);
        assert_eq!(sound(&state, "v").command.join("\t"), events[13]);
        assert_eq!(sound(&state, "v").pan_disabled, 7);
    }

    #[test]
    fn pan_matches_enabled_and_disabled_android_paths_at_each_association_change() {
        let mut state = reduce(&["A\tv\tVoice.arc\t0\t20\t0\t900\t0\t0\t240\t1\t1"]);
        for (event, enabled, disabled, associated) in [
            ("P\tv\t70\t0", "70", 0, "0"),
            ("P\tv\t-50\t0", "-50", -50, "0"),
            ("P\tv\t500\t1", "500", 500, "1"),
            ("P\tv\t123\t0", "123", 0, "0"),
        ] {
            state.apply(event).unwrap();
            let sound = sound(&state, "v");
            assert_eq!(sound.command[9], enabled);
            assert_eq!(sound.pan_disabled, disabled);
            assert_eq!(sound.command[11], associated);
        }
        state
            .apply("A\tv\tVoice.arc\t0\t20\t0\t900\t0\t0\t7\t1\t0")
            .unwrap();
        assert_eq!(sound(&state, "v").pan_disabled, 7);
        state.apply("P\tv\t9\t0").unwrap();
        assert_eq!(sound(&state, "v").command[9], "9");
        assert_eq!(sound(&state, "v").pan_disabled, 9);
        let before = state.clone();
        state.apply("P\tmissing\t999\t1").unwrap();
        assert_eq!(state, before);
    }

    #[test]
    fn text_and_controls_keep_history_order_exact_unicode_and_last_optional_values() {
        let state = reduce(&[
            "N\t旧名",
            "H\told",
            "GAL\t2,1,,2",
            "G\tfalse\tfalse",
            "L\ttrue",
            "RESOURCE\told",
            "I",
            "N\t名\t前\n😀\0",
            "H\t1:冒号\t行\n🚀\0",
            "H\t",
            "H\tthird",
            "GAL\t3,1, opaque ",
            "G\ttrue\tfalse",
            "L\tfalse",
            "RESOURCE\tfinal\nvalue",
        ]);
        assert_eq!(state.speaker, "名\t前\n😀\0");
        assert!(state.speaker_alpha_touched);
        assert_eq!(state.history, ["1:冒号\t行\n🚀\0", "", "third"]);
        assert_eq!(
            state.gallery,
            BTreeSet::from([" opaque ".into(), "1".into(), "2".into(), "3".into()])
        );
        assert_eq!(
            state.gestures,
            Some(GestureState {
                gestures_disabled: true,
                data_disabled: false
            })
        );
        assert_eq!(state.callback_allowed, Some(false));
        assert_eq!(state.resources.as_deref(), Some("final\nvalue"));
        let cleared = reduce(&["N\tname", "H\tpage", "I"]);
        assert_eq!(cleared.speaker, "");
        assert!(cleared.history.is_empty());
        assert!(cleared.speaker_alpha_touched); // I does not undo the N alpha assignment.
        assert!(!reduce(&["I"]).speaker_alpha_touched);
    }

    #[test]
    fn compact_state_composes_at_any_prefix_without_losing_gain_or_pan_history() {
        let events: Vec<String> = [
            "N\tname",
            "H\tfirst",
            "A\tx\tSe.arc\t0\t20\t-1\t700\t0\t0\t5\t2\t1",
            "P\tx\t20\t0",
            "AV\tx\t333\t100",
            "H\tsecond",
            "F\tx\t0",
            "A\tx\tVoice.arc\t30\t20\t-1\t800\t0\t0\t9\t1\t0",
            "GAL\ta,b",
            "L\tfalse",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let expected = HostState::from_events(&events).unwrap();
        for split in 0..=events.len() {
            let mut composed = HostState::from_events(&events[..split]).unwrap();
            for event in &events[split..] {
                composed.apply(event).unwrap();
            }
            assert_eq!(composed, expected);
        }
        let encoded = bincode::serialize(&expected).unwrap();
        assert_eq!(
            bincode::deserialize::<HostState>(&encoded).unwrap(),
            expected
        );
    }

    fn wire_tokens(wire: &str) -> Vec<String> {
        let utf16: Vec<u16> = wire
            .strip_prefix("HOST_STATE\t")
            .unwrap()
            .encode_utf16()
            .collect();
        let mut cursor = 0;
        let mut result = Vec::new();
        while cursor < utf16.len() {
            let separator = cursor
                + utf16[cursor..]
                    .iter()
                    .position(|unit| *unit == b':' as u16)
                    .unwrap();
            let length: usize = String::from_utf16(&utf16[cursor..separator])
                .unwrap()
                .parse()
                .unwrap();
            cursor = separator + 1;
            result.push(String::from_utf16(&utf16[cursor..cursor + length]).unwrap());
            cursor += length;
        }
        result
    }

    #[test]
    fn wire_v1_has_exact_confirmed_token_order_presence_and_utf16_boundaries() {
        assert_eq!(
            wire_tokens(&HostState::default().encode_wire()),
            ["V1", "", "false", "0", "false", "false", "false", "0", "0", "0", "0", "0"]
        );
        let state = reduce(&[
            "N\t名😀\t\n\0",
            "H\tpage:🚀",
            "G\tfalse\ttrue",
            "L\tfalse",
            "RESOURCE\tsha",
            "GAL\tz,a,z",
            "A\tv\tVoice.arc\t0\t20\t-1\t700\t0\t0\t5\t1\t1",
            "P\tv\t17\t0",
            "AV\tv\t222\t100",
        ]);
        let wire = state.encode_wire();
        assert!(wire.starts_with("HOST_STATE\t2:V16:名😀\t\n\0"));
        assert_eq!(
            wire_tokens(&wire),
            [
                "V1",
                "名😀\t\n\0",
                "true",
                "1",
                "page:🚀",
                "true",
                "false",
                "true",
                "true",
                "false",
                "true",
                "sha",
                "2",
                "a",
                "z",
                "1",
                "v",
                "1",
                "1",
                "v",
                "1",
                "1",
                "v",
                "222",
                "1",
                "A\tv\tVoice.arc\t0\t20\t-1\t700\t0\t0\t17\t1\t0",
                "0"
            ]
        );
    }

    #[test]
    fn unknown_and_malformed_events_fail_without_partial_state_changes() {
        let mut state = reduce(&[
            "N\tname",
            "H\tpage",
            "A\tv\tVoice.arc\t0\t20\t-1\t700\t0\t0\t5\t1\t1",
        ]);
        for event in [
            "T\t1\t2\ttrue\tS\tfalse\t\ttext",
            "VC",
            "unknown\tdata",
            "",
            "N",
            "H",
            "I\tdata",
            "G\ttrue\tbogus",
            "L\t1",
            "RESOURCE",
            "GAL",
            "A\tv\tVoice.arc\t0\t20\tbad\t700\t0\t0\t5\t1\t1",
            "A\tv\tVoice.arc\t0\t20\t-1\t700\t0\t0\t5\t1\t2",
            "AV\tv\t5\tbad",
            "P\tv\tbad\t1",
            "P\tv\t5\t2",
            "F\tv",
        ] {
            let before = state.clone();
            assert!(state.apply(event).is_err(), "accepted {event:?}");
            assert_eq!(state, before, "partially applied {event:?}");
        }
    }
}
