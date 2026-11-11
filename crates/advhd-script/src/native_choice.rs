//! Inline option records for the AdvHD 1.9.9.10 choice handler.

use super::{fixed_end, parameters_end, string_end, DecodeErrorKind, Profile};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChoiceEntry<'a> {
    pub id: u16,
    pub label: &'a [u8],
    pub availability_mode: i8,
    pub availability_value: i16,
    pub action_opcode: u8,
    pub action_operands: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceParameterError {
    Decode(DecodeErrorKind),
    TrailingBytes,
}

pub fn parse_choices(operands: &[u8]) -> Result<Vec<ChoiceEntry<'_>>, ChoiceParameterError> {
    let mut offset = fixed_end(operands, 0, 1).map_err(ChoiceParameterError::Decode)?;
    let mut entries = Vec::with_capacity(operands[0].into());
    for _ in 0..operands[0] {
        let (entry, end) = read_entry(operands, offset).map_err(ChoiceParameterError::Decode)?;
        entries.push(entry);
        offset = end;
    }
    if offset != operands.len() {
        return Err(ChoiceParameterError::TrailingBytes);
    }
    Ok(entries)
}

pub(super) fn read_entry(
    bytes: &[u8],
    offset: usize,
) -> Result<(ChoiceEntry<'_>, usize), DecodeErrorKind> {
    let label_start = fixed_end(bytes, offset, 2)?;
    let label_end = string_end(bytes, label_start)?;
    let action_offset = fixed_end(bytes, label_end, 3)?;
    let action_start = fixed_end(bytes, action_offset, 1)?;
    let action_opcode = bytes[action_offset];
    // 4E04A0 reads the nested descriptor only, never its handler's extra data.
    let end = parameters_end(
        bytes,
        action_start,
        Profile::AdvHd19910Candidate,
        action_opcode,
    )
    .map_err(|kind| match kind {
        DecodeErrorKind::UnknownOpcode => DecodeErrorKind::UnknownNestedOpcode {
            offset: action_offset,
            opcode: action_opcode,
        },
        other => other,
    })?;
    Ok((
        ChoiceEntry {
            id: u16::from_le_bytes(bytes[offset..label_start].try_into().unwrap()),
            label: &bytes[label_start..label_end - 1],
            availability_mode: bytes[label_end] as i8,
            availability_value: i16::from_le_bytes(
                bytes[label_end + 1..action_offset].try_into().unwrap(),
            ),
            action_opcode,
            action_operands: &bytes[action_start..end],
        },
        end,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_entry_preserves_label_encoding_flag_and_transfer() {
        let args = b"\x01\x01\x00\x88\xc7\x93\xde\x8f\xdd\x00\x00\x0b\x00\x07ANNA_1_01\x00";
        let entries = parse_choices(args).unwrap();
        assert_eq!(
            entries,
            [ChoiceEntry {
                id: 1,
                label: &args[3..9],
                availability_mode: 0,
                availability_value: 11,
                action_opcode: 7,
                action_operands: b"ANNA_1_01\0",
            }]
        );
    }
}
