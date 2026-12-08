use serde::Deserialize;

use crate::structs::descriptor::{ColorEncoding, EnumOption, EnumStyle, ListItemField, ListSummary, TextFormat};

// `Text`, `Image` and `List` are not read by serde: they are plain strings in the HCL and carry attributes of
// the field block, so `RawKind` builds them.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FieldKind {
    Bool,
    Int {
        min: i64,
        max: i64,
        step: i64,
    },
    Float {
        min: f64,
        max: f64,
        step: f64,
        unit: Option<String>,
    },
    Enum {
        options: Vec<EnumOption>,
        #[serde(default)]
        style: EnumStyle,
    },
    Color {
        alpha: bool,
        encoding: ColorEncoding,
    },
    Chord,
    #[serde(skip_deserializing)]
    Text {
        placeholder: Option<String>,
        format: Option<TextFormat>,
        // visible rows, 1 to 8
        lines: u8,
    },
    /// A bare file name of an image in the mod's `images` folder; empty is no image.
    #[serde(skip_deserializing)]
    Image,
    /// An array of records; `add` is the label of the button that adds one.
    #[serde(skip_deserializing)]
    List {
        add: String,
        item: Vec<ListItemField>,
        summary: Option<ListSummary>,
    },
}
