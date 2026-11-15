use std::str::FromStr;

/// Reproducible cold-title story start, including its permanent flag snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoryEntry {
    Opening,
    Scene {
        selection: u8,
        permanent_flags: Vec<u16>,
    },
    After {
        selection: u8,
        permanent_flags: Vec<u16>,
    },
}
impl StoryEntry {
    pub fn validate(&self) -> Result<(), String> {
        let (selection, permanent_flags, maximum, flag_base, kind) = match self {
            Self::Opening => return Ok(()),
            Self::After {
                selection,
                permanent_flags,
            } => (selection, permanent_flags, 5, 1007, "AFTER"),
            Self::Scene {
                selection,
                permanent_flags,
            } => (selection, permanent_flags, 18, 1099, "Scene"),
        };
        if !(1..=maximum).contains(selection) {
            return Err(format!("Unverified {kind} selection {selection}"));
        }
        if permanent_flags
            .iter()
            .any(|flag| !(1000..4000).contains(flag))
            || permanent_flags.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(format!(
                "{kind} permanent flags must be sorted unique indices in 1000..4000"
            ));
        }
        if !permanent_flags.contains(&(flag_base + u16::from(*selection))) {
            return Err(format!(
                "{kind} selection is locked in its initial snapshot"
            ));
        }
        Ok(())
    }
    /// Original LegacyGame openConfirm maps TITLE(1) to ALBUM(2) while
    /// flag127 is set. The verified Scene interval preserves that flag.
    pub fn return_confirmation_kind(&self) -> i32 {
        if matches!(self, Self::Scene { .. }) {
            2
        } else {
            1
        }
    }

    pub fn encode(&self) -> String {
        self.validate().expect("valid story entry");
        match self {
            Self::Opening => "S1:opening".into(),
            Self::After {
                selection,
                permanent_flags,
            }
            | Self::Scene {
                selection,
                permanent_flags,
            } => format!(
                "S1:{}:{selection}:{}",
                if matches!(self, Self::Scene { .. }) {
                    "scene"
                } else {
                    "after"
                },
                permanent_flags
                    .iter()
                    .map(u16::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        }
    }
    pub fn parse(token: &str) -> Result<Self, String> {
        if token == "S1:opening" {
            return Ok(Self::Opening);
        }
        let (kind, tail) = token
            .strip_prefix("S1:")
            .and_then(|tail| tail.split_once(':'))
            .filter(|(kind, _)| matches!(*kind, "after" | "scene"))
            .ok_or("Unsupported story entry token version or kind")?;
        let (selection, flags) = tail.split_once(':').ok_or("Missing story snapshot")?;
        let selection = selection.parse::<u8>().map_err(|e| e.to_string())?;
        let permanent_flags = flags
            .split(',')
            .map(|flag| flag.parse::<u16>().map_err(|e| e.to_string()))
            .collect::<Result<_, _>>()?;
        let entry = if kind == "scene" {
            Self::Scene {
                selection,
                permanent_flags,
            }
        } else {
            Self::After {
                selection,
                permanent_flags,
            }
        };
        entry.validate()?;
        if entry.encode() != token {
            return Err("Noncanonical story entry token".into());
        }
        Ok(entry)
    }
}
impl FromStr for StoryEntry {
    type Err = String;
    fn from_str(token: &str) -> Result<Self, Self::Err> {
        Self::parse(token)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn origin_tokens_roundtrip_and_reject_incomplete_snapshots() {
        for entry in [
            StoryEntry::Opening,
            StoryEntry::Scene {
                selection: 18,
                permanent_flags: vec![1100, 1117, 3999],
            },
            StoryEntry::After {
                selection: 3,
                permanent_flags: vec![1008, 1010, 3999],
            },
        ] {
            assert_eq!(StoryEntry::parse(&entry.encode()).unwrap(), entry);
            assert_eq!(
                entry.return_confirmation_kind(),
                if matches!(entry, StoryEntry::Scene { .. }) {
                    2
                } else {
                    1
                }
            );
        }
        for token in [
            "",
            "S2:opening",
            "S1:scene:0:1100",
            "S1:scene:19:1118",
            "S1:scene:1:1101",
            "S1:scene:1:1100,1100",
            "S1:scene:1:1100,999",
            "S1:scene:01:1100",
            "S1:scene:1:1100,4000",
            "S1:scene:1:",
            "S1:after:0:1008",
            "S1:after:1:999,1008",
            "S1:after:1:1009",
            "S1:after:1:1008,1008",
            "S1:after:01:1008",
        ] {
            assert!(StoryEntry::parse(token).is_err(), "{token}");
        }
    }
}
