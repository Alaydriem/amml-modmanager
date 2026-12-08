use crate::structs::settings::{ConfigWarning, HclDocument};

/// A config document after the schema check. `warnings` holds at most one entry per schema field, and for a list
/// field one per dropped record or repaired item key, so its bound is the descriptor's field limit plus the
/// size of the lists in the file.
#[derive(Debug, Clone)]
pub struct CheckedConfig {
    pub document: HclDocument,
    pub warnings: Vec<ConfigWarning>,
}

impl CheckedConfig {
    /// True when the check changed the document, so the file must be written back.
    pub fn changed(&self) -> bool {
        !self.warnings.is_empty()
    }
}
