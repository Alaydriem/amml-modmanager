use hcl::Value;
use serde::Deserialize;

use crate::structs::descriptor::raw::{RawKind, RawLines};
use crate::structs::descriptor::{FieldKind, ListItemField, TextFormat};

// One `field "<name>"` block inside `item { }`. `help` and `apply` are accepted and unused.
#[derive(Debug, Deserialize)]
pub struct RawListItem {
    pub label: String,
    pub kind: RawKind,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub placeholder: Option<String>,
    #[serde(default)]
    pub format: Option<TextFormat>,
    #[serde(default)]
    pub min: Option<i64>,
    #[serde(default)]
    pub max: Option<i64>,
    #[serde(default)]
    pub step: Option<i64>,
    #[serde(default)]
    pub lines: Option<i64>,
    #[serde(default)]
    pub hint: Option<String>,
    #[serde(default)]
    pub row: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    pub help: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    pub apply: Option<String>,
}

impl RawListItem {
    pub fn into_item(self, name: String) -> Result<ListItemField, String> {
        let (kind, default) = match self.kind {
            RawKind::Text => (
                FieldKind::Text {
                    placeholder: self.placeholder,
                    format: self.format,
                    lines: RawLines::read(self.lines, &name)?,
                },
                self.default.unwrap_or_else(|| Value::from("")),
            ),
            RawKind::Image => (FieldKind::Image, self.default.unwrap_or_else(|| Value::from(""))),
            RawKind::Plain(FieldKind::Bool) => (FieldKind::Bool, self.default.unwrap_or(Value::Bool(false))),
            RawKind::Int => {
                let default = match (self.default, self.min) {
                    (Some(default), _) => default,
                    (None, Some(min)) => Value::from(min),
                    (None, None) => return Err(format!("list item {name} of kind int needs a default or a min")),
                };
                let kind = FieldKind::Int {
                    min: self.min.unwrap_or(i64::MIN),
                    max: self.max.unwrap_or(i64::MAX),
                    step: self.step.unwrap_or(1),
                };
                (kind, default)
            }
            RawKind::List => return Err(format!("list item {name} cannot be a list")),
            RawKind::Plain(_) => return Err(format!("list item {name} has a kind a list item cannot have")),
        };
        Ok(ListItemField { name, label: self.label, kind, default, hint: self.hint, row: self.row })
    }
}
