//! Verified plain-text/K/P/newline subset of native 4096F0.
//! Parsing controls does not submit a text object or register a VM wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextMarkup {
    pub text: Vec<u16>,
    pub input_wait: bool,
    /// Native text-object +58, kept separate from wait selector +64.
    pub page_marker: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsupportedTextMarkup {
    pub utf16_offset: usize,
    pub unit: u16,
}
impl TextMarkup {
    pub fn parse(source: &[u16]) -> Result<Self, UnsupportedTextMarkup> {
        let mut result = Self {
            text: Vec::new(),
            input_wait: false,
            page_marker: false,
        };
        let mut i = 0;
        while i < source.len() {
            let c = source[i];
            if c == b'%' as u16 || c == b'\\' as u16 {
                match (c, source.get(i + 1).copied()) {
                    (37, Some(75)) => result.input_wait = true,
                    (37, Some(80 | 112)) => result.page_marker = true,
                    (37, Some(78)) | (92, Some(110)) => result.text.push(10),
                    _ => {
                        return Err(UnsupportedTextMarkup {
                            utf16_offset: i,
                            unit: c,
                        })
                    }
                }
                i += 2;
            } else {
                result.text.push(c);
                i += 1;
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_markup_function_observations() {
        for (source, display, wait, page) in [
            ("Hello", "Hello", false, false),
            ("Hello%K", "Hello", true, false),
            ("Hello%P", "Hello", false, true),
            ("Hello%K%P", "Hello", true, true),
            ("Hello%P%K", "Hello", true, true),
            ("a\\nb%K%P", "a\nb", true, true),
            ("a%Nb%K%P", "a\nb", true, true),
            ("%K%K%P", "", true, true),
            ("%p", "", false, true),
        ] {
            let parsed = TextMarkup::parse(&source.encode_utf16().collect::<Vec<_>>()).unwrap();
            assert_eq!(
                String::from_utf16(&parsed.text).unwrap(),
                display,
                "{source}"
            );
            assert_eq!(
                (parsed.input_wait, parsed.page_marker),
                (wait, page),
                "{source}"
            );
        }
    }
    #[test]
    fn unsupported_controls_are_not_discarded() {
        for source in ["%", "%O", "%V", "%K%O", "%TS123", "\\d"] {
            assert!(TextMarkup::parse(&source.encode_utf16().collect::<Vec<_>>()).is_err());
        }
        let p = TextMarkup::parse(&[0xd83d, 0xde00, 10, 37, 75]).unwrap();
        assert_eq!(p.text, [0xd83d, 0xde00, 10]);
    }
}
