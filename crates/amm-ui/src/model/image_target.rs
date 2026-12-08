use amm_core::structs::registry::ModIndex;

/// The setting an image pick fills: the field at `path` of the mod in `mod_index`, or key `name` of the
/// record at `index` when the field is a list (`record`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageTarget {
    pub mod_index: ModIndex,
    pub path: String,
    pub record: Option<(usize, String)>,
}
