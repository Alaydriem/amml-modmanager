use hcl::Map;
use serde::Deserialize;

use crate::structs::descriptor::ListItemField;
use crate::structs::descriptor::raw::RawListItem;

// The `item { }` block of a list field: labelled field blocks, in file order.
#[derive(Debug, Deserialize)]
pub struct RawItemBlock {
    #[serde(default)]
    pub field: Map<String, RawListItem>,
}

impl RawItemBlock {
    pub fn into_items(self) -> Result<Vec<ListItemField>, String> {
        self.field.into_iter().map(|(name, item)| item.into_item(name)).collect()
    }
}
