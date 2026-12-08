use serde::Deserialize;

/// How an enum field is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EnumStyle {
    #[default]
    Dropdown,
    Segmented,
}
