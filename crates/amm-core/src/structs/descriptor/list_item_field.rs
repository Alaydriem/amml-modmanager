use crate::structs::descriptor::FieldKind;

/// One field of the records of a list field. `kind` is `Text`, `Int`, `Bool` or `Image`. A record is an HCL object
/// keyed by `name`.
#[derive(Debug, Clone, PartialEq)]
pub struct ListItemField {
    pub name: String,
    pub label: String,
    pub kind: FieldKind,
    pub default: hcl::Value,
    /// A caption right of the label.
    pub hint: Option<String>,
    /// Consecutive items with the same `row` share one line.
    pub row: Option<String>,
}
