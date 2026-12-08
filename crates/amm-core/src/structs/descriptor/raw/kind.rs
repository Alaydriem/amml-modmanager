use hcl::Value;
use serde::de::Error;
use serde::{Deserialize, Deserializer};

use crate::structs::descriptor::FieldKind;

// The `kind` attribute of a field block. The kinds that take sibling attributes are plain strings; the others
// are the externally tagged `FieldKind`.
#[derive(Debug)]
pub enum RawKind {
    Plain(FieldKind),
    Text,
    Image,
    List,
    // `kind = "int"`: the range is in the sibling attributes of a list item
    Int,
}

impl<'de> Deserialize<'de> for RawKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        match value.as_str() {
            Some("text") => Ok(Self::Text),
            Some("image") => Ok(Self::Image),
            Some("list") => Ok(Self::List),
            Some("int") => Ok(Self::Int),
            _ => hcl::from_value::<FieldKind>(value).map(Self::Plain).map_err(D::Error::custom),
        }
    }
}
