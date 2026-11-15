//! Verified text and span subset of native 4096F0.
//! Parsing controls does not submit a text object or register a VM wait.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TextMarkup {
    pub text: Vec<u16>,
    pub input_wait: bool,
    /// Native text-object +58, kept separate from wait selector +64.
    pub page_marker: bool,
    pub x_spans: Vec<XSpan>,
}
/// Native text object +0x3C. Positions count displayed UTF-16 units.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct XSpan {
    pub value: u8,
    pub range: std::ops::Range<usize>,
}
impl XSpan {
    /// Native 40A000 selects the point size; 437A10 converts it through
    /// MulDiv(size, 96, 72) at unit logical-canvas scale before creating a font.
    /// Device scaling belongs to the renderer, not the script parameter.
    pub fn logical_font_height(&self) -> u16 {
        (u16::from(self.value) * 96 + 36) / 72
    }

    /// The verified font constructor explicitly chooses bold for size 12.
    pub fn font_weight(&self) -> u16 {
        if self.value == 12 {
            700
        } else {
            400
        }
    }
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
            x_spans: Vec::new(),
        };
        let mut i = 0;
        let mut x_span = None;
        while i < source.len() {
            let c = source[i];
            if c == b'%' as u16 || c == b'\\' as u16 {
                match (c, source.get(i + 1).copied()) {
                    (37, Some(75)) => result.input_wait = true,
                    (37, Some(80 | 112)) => result.page_marker = true,
                    (37, Some(78)) | (92, Some(110)) => result.text.push(10),
                    (37, Some(88)) => {
                        let error = UnsupportedTextMarkup {
                            utf16_offset: i,
                            unit: c,
                        };
                        match source.get(i + 2) {
                            Some(83) if x_span.is_none() => {
                                let [first, second] = source
                                    .get(i + 3..i + 5)
                                    .and_then(|digits| <[u16; 2]>::try_from(digits).ok())
                                    .ok_or(error)?;
                                if !(48..=57).contains(&first) || !(48..=57).contains(&second) {
                                    return Err(error);
                                }
                                let value = ((first - 48) * 10 + second - 48) as u8;
                                x_span = Some((i, result.text.len(), value));
                                i += 5;
                            }
                            Some(69) => {
                                let (_, start, value) = x_span.take().ok_or(error)?;
                                if value != 0 {
                                    result.x_spans.push(XSpan {
                                        value,
                                        range: start..result.text.len(),
                                    });
                                }
                                i += 3;
                            }
                            _ => return Err(error),
                        }
                        continue;
                    }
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
        if let Some((utf16_offset, _, _)) = x_span {
            return Err(UnsupportedTextMarkup {
                utf16_offset,
                unit: 37,
            });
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
    fn native_x_span_preserves_value_and_visible_utf16_range() {
        let parse = |text: &str| TextMarkup::parse(&text.encode_utf16().collect::<Vec<_>>());
        let result = parse("A%XS21𠮷B%XEC%K%P").unwrap();
        assert_eq!(String::from_utf16(&result.text).unwrap(), "A𠮷BC");
        assert_eq!(
            result.x_spans,
            [XSpan {
                value: 21,
                range: 1..4
            }]
        );
        assert!(result.input_wait && result.page_marker);
        assert!(parse("%XS00A%XE").unwrap().x_spans.is_empty());
        for bad in ["%XS21A", "%XE", "%XS2%XE", "%XS1A%XE", "%XS21%XS12B%XE%XE"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn x_span_font_matches_native_create_font_arguments() {
        // Captured from executing native 437A10 with MulDiv/GDI boundary stubs.
        for (value, height, weight) in [
            (1, 1, 400),
            (2, 3, 400),
            (3, 4, 400),
            (11, 15, 400),
            (12, 16, 700),
            (13, 17, 400),
            (21, 28, 400),
            (99, 132, 400),
        ] {
            let span = XSpan { value, range: 0..1 };
            assert_eq!(span.logical_font_height(), height);
            assert_eq!(span.font_weight(), weight);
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
