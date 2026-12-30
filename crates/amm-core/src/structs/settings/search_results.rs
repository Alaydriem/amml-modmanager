use crate::structs::settings::SearchGroup;

/// What a text finds in the settings and key binds of one mod, best group first. No group is no match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResults {
    pub groups: Vec<SearchGroup>,
}
