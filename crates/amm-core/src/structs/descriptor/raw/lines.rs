// The `lines` attribute of a text field: absent is one line; the range is checked by the descriptor checker.
pub struct RawLines;

impl RawLines {
    pub fn read(lines: Option<i64>, name: &str) -> Result<u8, String> {
        match lines {
            None => Ok(1),
            Some(value) => {
                u8::try_from(value).map_err(|_| format!("{name}: lines {value} is not a small whole number"))
            }
        }
    }
}
