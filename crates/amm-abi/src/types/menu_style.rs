use amm_core::traits::AbiSized;

/// How a mod wants its menu entry to look: a detail line under the label and a badge at the right. `size` is
/// `size_of` the struct the mod was built with; the manager reads only that many bytes, and fields a later minor
/// version adds go after `badge_len`. `detail` and `badge` are UTF-8 of their lengths in bytes, valid only for the
/// call; a length of 0 means none, and the pointer may then be null. `badge_tone` is an `AmmMenuBadgeTone` value,
/// read when `badge_len` is above 0.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AmmMenuStyle {
    pub size: u32,
    pub badge_tone: u32,
    pub detail: *const u8,
    pub detail_len: usize,
    pub badge: *const u8,
    pub badge_len: usize,
}

impl AbiSized for AmmMenuStyle {
    const BASE_SIZE: usize = size_of::<Self>();

    fn blank() -> Self {
        Self {
            size: size_of::<Self>() as u32,
            badge_tone: 0,
            detail: std::ptr::null(),
            detail_len: 0,
            badge: std::ptr::null(),
            badge_len: 0,
        }
    }
}
