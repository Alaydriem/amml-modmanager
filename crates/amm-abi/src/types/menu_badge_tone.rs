/// The colour of a menu entry's badge, as the `badge_tone` field of `AmmMenuStyle` carries it. A value a manager does
/// not know is `InvalidArgument`, so a later tone is only used with a manager that has it.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmmMenuBadgeTone {
    Accent = 0,
    Success = 1,
    Warning = 2,
    Danger = 3,
}
