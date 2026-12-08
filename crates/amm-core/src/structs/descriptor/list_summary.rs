use serde::Deserialize;

/// How a collapsed record of a list field is drawn. `title` and `picture` name item fields; `detail` is a template
/// of `{name}` item keys.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ListSummary {
    pub title: String,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub picture: Option<String>,
}
