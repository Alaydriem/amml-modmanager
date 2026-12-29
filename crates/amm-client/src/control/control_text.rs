use std::fmt;

/// The state text of a control, at most `MAX_CHARS` characters, held in place: making one allocates nothing. Text
/// past the limit is cut at a character boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlText {
    // UTF-8 in the first `len` bytes; the rest is zero, so equal texts are equal values
    bytes: [u8; Self::CAPACITY],
    len: u8,
    chars: u8,
}

impl ControlText {
    pub const MAX_CHARS: usize = 16;
    // A character is at most four bytes of UTF-8
    const CAPACITY: usize = Self::MAX_CHARS * 4;
    /// No text.
    pub const EMPTY: Self = Self { bytes: [0; Self::CAPACITY], len: 0, chars: 0 };

    /// The text of `args`, as `ControlText::new(format_args!("{minutes}:{seconds:02}"))`.
    pub fn new(args: fmt::Arguments<'_>) -> Self {
        let mut text = Self::EMPTY;
        // A write here never fails; a `Display` that does leaves the text it wrote
        let _ = fmt::Write::write_fmt(&mut text, args);
        text
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or("")
    }
}

impl Default for ControlText {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl fmt::Write for ControlText {
    fn write_str(&mut self, part: &str) -> fmt::Result {
        for character in part.chars() {
            if usize::from(self.chars) == Self::MAX_CHARS {
                break;
            }
            let start = usize::from(self.len);
            self.len += character.encode_utf8(&mut self.bytes[start..]).len() as u8;
            self.chars += 1;
        }
        Ok(())
    }
}
