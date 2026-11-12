//! Normalize the Win32 Lua 5.3 chunk layout used by the verified AdvHD sample.
//! This handles container fields only. It does not validate executable bytecode.

const WIN32_HEADER: &[u8] =
    b"\x1bLua\x53\0\x19\x93\r\n\x1a\n\x04\x04\x04\x08\x08\x78\x56\0\0\0\0\0\0\0\0\0\0\0\x28\x77\x40";

#[derive(Debug, PartialEq, Eq)]
pub struct ChunkError {
    pub offset: usize,
    pub reason: &'static str,
}

impl std::fmt::Display for ChunkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Lua chunk at 0x{:X}: {}", self.offset, self.reason)
    }
}

impl std::error::Error for ChunkError {}

/// Re-encode long string lengths for a little-endian Lua 5.3 loader with
/// an 8-byte size_t. Instructions, constants, and debug data are preserved.
pub fn normalize_win32_chunk(input: &[u8]) -> Result<Vec<u8>, ChunkError> {
    normalize(input, None)
}

/// Extract a child function whose only captured value is supplied as its environment.
/// The caller must verify the meaning of the upvalue for the selected sample.
pub fn normalize_environment_function(input: &[u8], path: &[usize]) -> Result<Vec<u8>, ChunkError> {
    normalize(input, Some(path))
}

fn normalize(input: &[u8], path: Option<&[usize]>) -> Result<Vec<u8>, ChunkError> {
    if !input.starts_with(WIN32_HEADER) {
        return Err(ChunkError {
            offset: 0,
            reason: "unsupported Lua 5.3 header",
        });
    }

    let mut chunk = Chunk {
        input,
        offset: 0,
        output: Vec::with_capacity(input.len()),
        selected: None,
    };
    chunk.copy(WIN32_HEADER.len() + 1)?;
    chunk.output[13] = 8;
    chunk.prototype(0, path)?;
    if chunk.offset != input.len() {
        return Err(chunk.error("trailing bytes"));
    }
    if path.is_none() {
        return Ok(chunk.output);
    }
    let selected = chunk
        .selected
        .take()
        .ok_or_else(|| chunk.error("prototype path not found"))?;
    let header_size = WIN32_HEADER.len();
    let mut function = chunk.output[..header_size].to_vec();
    function.push(1);
    function.extend_from_slice(&chunk.output[selected]);
    Ok(function)
}

struct Chunk<'a> {
    input: &'a [u8],
    offset: usize,
    output: Vec<u8>,
    selected: Option<std::ops::Range<usize>>,
}

impl<'a> Chunk<'a> {
    fn error(&self, reason: &'static str) -> ChunkError {
        ChunkError {
            offset: self.offset,
            reason,
        }
    }

    fn read(&mut self, len: usize) -> Result<&'a [u8], ChunkError> {
        let remaining = &self.input[self.offset..];
        if len > remaining.len() {
            return Err(self.error("truncated field"));
        }
        self.offset += len;
        Ok(&remaining[..len])
    }

    fn copy(&mut self, len: usize) -> Result<&'a [u8], ChunkError> {
        let field = self.read(len)?;
        self.output.extend_from_slice(field);
        Ok(field)
    }

    fn count(&mut self) -> Result<usize, ChunkError> {
        let value = i32::from_le_bytes(self.copy(4)?.try_into().unwrap());
        usize::try_from(value).map_err(|_| self.error("negative array length"))
    }

    fn array(&mut self, element_size: usize) -> Result<(), ChunkError> {
        let bytes = self
            .count()?
            .checked_mul(element_size)
            .ok_or_else(|| self.error("array byte length overflow"))?;
        self.copy(bytes)?;
        Ok(())
    }

    fn string(&mut self) -> Result<(), ChunkError> {
        let prefix = self.copy(1)?[0];
        let size = if prefix == 255 {
            let size = u32::from_le_bytes(self.read(4)?.try_into().unwrap());
            if size < 255 {
                return Err(self.error("invalid long string length"));
            }
            self.output
                .extend_from_slice(&u64::from(size).to_le_bytes());
            size as usize
        } else {
            usize::from(prefix)
        };
        self.copy(size.saturating_sub(1))?;
        Ok(())
    }

    fn prototype(&mut self, depth: usize, path: Option<&[usize]>) -> Result<(), ChunkError> {
        if depth >= 200 {
            return Err(self.error("prototype nesting limit"));
        }
        let start = self.output.len();
        self.string()?;
        self.copy(11)?; // line range, parameter count, vararg, stack size
        self.array(4)?; // instructions
        for _ in 0..self.count()? {
            match self.copy(1)?[0] {
                0 => {}
                1 => {
                    self.copy(1)?;
                }
                3 | 19 => {
                    self.copy(8)?;
                }
                4 | 20 => self.string()?,
                _ => return Err(self.error("unknown constant type")),
            }
        }
        let upvalues = self.count()?;
        if path == Some(&[]) && upvalues != 1 {
            return Err(self.error("selected prototype must have one environment upvalue"));
        }
        self.copy(
            upvalues
                .checked_mul(2)
                .ok_or_else(|| self.error("upvalue byte length overflow"))?,
        )?;
        for index in 0..self.count()? {
            let child = path
                .and_then(|p| p.split_first())
                .and_then(|(&selected, rest)| (selected == index).then_some(rest));
            self.prototype(depth + 1, child)?;
        }
        self.array(4)?; // instruction line numbers
        for _ in 0..self.count()? {
            self.string()?;
            self.copy(8)?; // local variable lifetime
        }
        for _ in 0..self.count()? {
            self.string()?;
        }
        if path == Some(&[]) {
            self.selected = Some(start..self.output.len());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_long_strings_without_changing_data() {
        let mut source = WIN32_HEADER.to_vec();
        source.extend([0, 0]); // no root upvalues or source filename
        source.extend([0; 11]);
        source.extend(0u32.to_le_bytes());
        source.extend(1u32.to_le_bytes());
        source.extend([20, 255]);
        let length_offset = source.len();
        source.extend(301u32.to_le_bytes());
        source.extend([b'x'; 300]);
        source.extend([0; 20]); // no upvalues, child prototypes or debug entries
        let mut expected = source.clone();
        expected[13] = 8;
        expected.splice(length_offset..length_offset + 4, 301u64.to_le_bytes());
        assert_eq!(normalize_win32_chunk(&source).unwrap(), expected);
        assert!(normalize_win32_chunk(&source[..source.len() - 1]).is_err());
    }
}
