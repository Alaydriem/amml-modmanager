/// One `update_menu_entry` call the fake menu table got: the entry id, the detail text, and the badge text with its
/// wire tone when the call had a badge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuUpdate {
    pub id: u16,
    pub detail: String,
    pub badge: Option<(String, u32)>,
}
