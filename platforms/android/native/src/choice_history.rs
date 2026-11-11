use std::collections::VecDeque;

pub(crate) fn parse_replay_choices(
    choices: &str,
) -> Result<VecDeque<(String, usize, u16)>, &'static str> {
    choices
        .lines()
        // Android's XML preference serializer can indent after the trailing
        // newline in checkpoints written by older releases.
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let mut fields = line.split(':');
            match (fields.next(), fields.next(), fields.next(), fields.next()) {
                (Some(script), Some(pc), Some(id), None) => {
                    let pc = pc.parse::<usize>().map_err(|_| "invalid saved choice PC")?;
                    let id = id.parse::<u16>().map_err(|_| "invalid saved choice ID")?;
                    Ok((script.to_owned(), pc, id))
                }
                _ => Err("invalid saved choice record"),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_choices_survive_android_xml_whitespace() {
        let expected = VecDeque::from([("CO_11_SELECT".to_owned(), 169, 1)]);
        for encoded in ["CO_11_SELECT:169:1", "CO_11_SELECT:169:1\n    "] {
            assert_eq!(parse_replay_choices(encoded), Ok(expected.clone()));
        }
        assert!(parse_replay_choices("").unwrap().is_empty());
        assert_eq!(
            parse_replay_choices("CO_11_SELECT:169:1\ninvalid"),
            Err("invalid saved choice record")
        );
    }
}
