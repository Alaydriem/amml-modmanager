use serde::Deserialize;

use crate::structs::descriptor::raw::{RawItemBlock, RawKind, RawLines};
use crate::structs::descriptor::{ApplyMode, FieldKind, ListSummary, SettingField, ShowWhen, TextFormat};

#[derive(Debug, Deserialize)]
pub struct RawField {
    pub label: String,
    #[serde(default)]
    pub help: String,
    pub kind: RawKind,
    #[serde(default)]
    pub placeholder: Option<String>,
    #[serde(default)]
    pub format: Option<TextFormat>,
    #[serde(default)]
    pub add: Option<String>,
    #[serde(default)]
    pub item: Option<RawItemBlock>,
    #[serde(default)]
    pub summary: Option<ListSummary>,
    #[serde(default)]
    pub lines: Option<i64>,
    #[serde(default)]
    pub show_when: Option<ShowWhen>,
    pub default: hcl::Value,
    pub apply: ApplyMode,
}

impl RawField {
    pub fn into_field(self, path: String) -> Result<SettingField, String> {
        let kind = match self.kind {
            RawKind::Plain(kind) => kind,
            RawKind::Text => FieldKind::Text {
                placeholder: self.placeholder,
                format: self.format,
                lines: RawLines::read(self.lines, &path)?,
            },
            RawKind::Image => FieldKind::Image,
            RawKind::List => {
                let item = self.item.ok_or_else(|| format!("list field {path} needs an item block"))?;
                FieldKind::List { add: self.add.unwrap_or_default(), item: item.into_items()?, summary: self.summary }
            }
            RawKind::Int => return Err(format!("field {path}: write an int kind as {{ int = {{ min, max, step }} }}")),
        };
        Ok(SettingField {
            path,
            label: self.label,
            help: self.help,
            kind,
            default: self.default,
            apply: self.apply,
            show_when: self.show_when,
        })
    }
}
