use crate::structs::descriptor::{ApplyMode, FieldKind, ShowWhen};

#[derive(Debug, Clone, PartialEq)]
pub struct SettingField {
    pub path: String,
    pub label: String,
    pub help: String,
    pub kind: FieldKind,
    pub default: hcl::Value,
    pub apply: ApplyMode,
    pub show_when: Option<ShowWhen>,
}
