use crate::structs::menu::MenuBadgeTone;

/// A short status word at the right of a menu entry, such as a red "Recording". The text is the mod's own words in
/// the person's language; it is 1 to `MenuEntries::BADGE_MAX` characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuBadge {
    pub text: String,
    pub tone: MenuBadgeTone,
}
