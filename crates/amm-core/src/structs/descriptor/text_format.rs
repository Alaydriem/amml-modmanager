use serde::Deserialize;

/// What a text value must look like beyond being a string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextFormat {
    /// An `http://` or `https://` address, or empty for none.
    Url,
}
