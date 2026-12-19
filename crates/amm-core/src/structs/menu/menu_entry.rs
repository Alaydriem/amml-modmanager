use crate::structs::menu::{MenuBadge, MenuEntryId, MenuScreens};
use crate::structs::registry::ModIndex;

/// A button a mod placed in the corner row, left of the Mods button: a short mark in a tile and a label, and when
/// the mod set them a detail line under the label and a badge at the right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    pub owner: ModIndex,
    pub id: MenuEntryId,
    pub label: String,
    pub mark: String,
    pub screens: MenuScreens,
    /// The line under the label, empty for none.
    pub detail: String,
    pub badge: Option<MenuBadge>,
}
