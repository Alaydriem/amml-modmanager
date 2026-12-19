use crate::structs::registry::ModIndex;
use crate::structs::toast::ToastKind;

/// What one chord reaches: the first live keybind on it, or, when every bind on it is blocked, the toast of the
/// first blocked one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChordHit {
    Live { index: ModIndex, action: u16 },
    Blocked(ToastKind),
}
