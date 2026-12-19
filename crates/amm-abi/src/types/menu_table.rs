use super::{AMM_ABI_MAJOR, AMM_ABI_MINOR, AmmHandle, AmmMenuStyle, AmmStatus};

/// The registry table `alaydriem.modmanager.menu`: how a mod's menu entry looks. It is optional: a manager without it
/// still has the core table's label-only entry, and a mod that finds no menu table keeps that entry. New functions are
/// only added at the end, with a higher minor. A null slot means the function is absent. Game thread. After the
/// manager is disabled every function answers `Disabled`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AmmMenuTable {
    pub size: u32,
    pub version: u32,
    /// Sets the detail line and the badge of entry `id` of the mod, replacing what it had; a style with no texts
    /// clears both. The entry is one `register_menu_entry` of the core table gave. A detail of more than 24
    /// characters, a badge text of more than 16, a `badge_tone` the manager does not know, a `size` below the 3.0
    /// style, text that is not UTF-8 and an id the mod has no entry for are `InvalidArgument`; a null `style` is
    /// `NullPointer`. A refused call changes nothing. Not for every frame: call it when the text changes.
    pub update_menu_entry:
        Option<unsafe extern "C" fn(handle: AmmHandle, id: u16, style: *const AmmMenuStyle) -> AmmStatus>,
}

// SAFETY: `AmmMenuTable` is `#[repr(C)]` and starts with `size: u32, version: u32`, and `size` is the byte size of
// the provider's table.
#[allow(unsafe_code)]
unsafe impl amml_api::Provided for AmmMenuTable {
    const NAME: &'static str = "alaydriem.modmanager.menu";
    const MAJOR: u16 = AMM_ABI_MAJOR as u16;
    const MINOR: u16 = AMM_ABI_MINOR as u16;
}
