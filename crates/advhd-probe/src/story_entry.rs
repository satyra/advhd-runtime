use std::str::FromStr;

/// Reproducible story start, including the permanent flags before MAINMENU resets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoryEntry {
    Opening,
    After {
        selection: u8,
        permanent_flags: Vec<u16>,
    },
}
impl StoryEntry {
    pub fn validate(&self) -> Result<(), String> {
        if let Self::After {
            selection,
            permanent_flags,
        } = self
        {
            if !(1..=5).contains(selection) {
                return Err(format!("Unverified AFTER selection {selection}"));
            }
            if permanent_flags
                .iter()
                .any(|flag| !(1000..4000).contains(flag))
                || permanent_flags.windows(2).any(|pair| pair[0] >= pair[1])
            {
                return Err(
                    "AFTER permanent flags must be sorted unique indices in 1000..4000".into(),
                );
            }
            if !permanent_flags.contains(&(1007 + u16::from(*selection))) {
                return Err("AFTER selection is locked in its initial snapshot".into());
            }
        }
        Ok(())
    }
    pub fn encode(&self) -> String {
        self.validate().expect("valid story entry");
        match self {
            Self::Opening => "S1:opening".into(),
            Self::After {
                selection,
                permanent_flags,
            } => format!(
                "S1:after:{selection}:{}",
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
        let tail = token
            .strip_prefix("S1:after:")
            .ok_or("Unsupported story entry token version or kind")?;
        let (selection, flags) = tail.split_once(':').ok_or("Missing AFTER snapshot")?;
        let entry = Self::After {
            selection: selection.parse::<u8>().map_err(|e| e.to_string())?,
            permanent_flags: flags
                .split(',')
                .map(|flag| flag.parse::<u16>().map_err(|e| e.to_string()))
                .collect::<Result<_, _>>()?,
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
            StoryEntry::After {
                selection: 3,
                permanent_flags: vec![1008, 1010, 3999],
            },
        ] {
            assert_eq!(StoryEntry::parse(&entry.encode()).unwrap(), entry);
        }
        for token in [
            "",
            "S2:opening",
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
