/// The colour of a menu entry's badge: the status the badge reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuBadgeTone {
    Accent,
    Success,
    Warning,
    Danger,
}
