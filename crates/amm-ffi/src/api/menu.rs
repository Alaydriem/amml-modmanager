use amm_abi::types::{AmmHandle, AmmMenuBadgeTone, AmmMenuStyle, AmmStatus};
use amm_core::structs::menu::{MenuBadge, MenuBadgeTone, MenuScreens};

use crate::services::{Boundary, HostCell};

/// Core table `register_menu_entry`.
///
/// # Safety
///
/// `label` and `mark` are null or hold their lengths in readable bytes for the call; `out_id` is null or writable
/// for the call.
pub unsafe extern "C" fn amm_register_menu_entry(
    handle: AmmHandle,
    label: *const u8,
    label_len: usize,
    mark: *const u8,
    mark_len: usize,
    screens: u8,
    out_id: *mut u16,
) -> AmmStatus {
    Boundary::status(Boundary::table(|| {
        let out_id = Boundary::writable(out_id)?;
        // SAFETY: the caller gives label_len readable bytes at label for the call
        let label = unsafe { Boundary::text(label, label_len) }?;
        // SAFETY: the caller gives mark_len readable bytes at mark for the call
        let mark = unsafe { Boundary::text(mark, mark_len) }?;
        let id = HostCell::global()
            .with(|runtime| runtime.register_menu_entry(handle, label, mark, MenuScreens::from_bits(screens)))?;
        // SAFETY: out_id is non-null and the caller gives it writable for the call
        unsafe { out_id.write(id) };
        Ok(())
    }))
}

/// Menu table `update_menu_entry`. A null `style` is `NullPointer`; a `size` below the 3.0 style, a tone the manager
/// does not know, text that is not UTF-8 or past its bound, and an id the mod has no entry for are `InvalidArgument`.
/// The style's texts are copied, so they need only live for the call.
///
/// # Safety
///
/// `style` is null or a live `AmmMenuStyle` that holds the bytes its `size` declares, and its texts are null with a
/// length of 0 or hold their lengths in readable bytes, for the call.
pub unsafe extern "C" fn amm_update_menu_entry(handle: AmmHandle, id: u16, style: *const AmmMenuStyle) -> AmmStatus {
    Boundary::status(Boundary::table(|| {
        // SAFETY: the caller gives a null or live style of its declared size for the call, copied here
        let style = unsafe { Boundary::sized_input(style) }?;
        // SAFETY: the caller gives detail_len readable bytes at detail for the call
        let detail = unsafe { Boundary::text(style.detail, style.detail_len) }?;
        // SAFETY: the caller gives badge_len readable bytes at badge for the call
        let badge = unsafe { Boundary::text(style.badge, style.badge_len) }?;
        let badge = if badge.is_empty() {
            None
        } else {
            let tone = MenuBadgeTone::from(AmmMenuBadgeTone::try_from(style.badge_tone)?);
            Some(MenuBadge { text: badge.to_owned(), tone })
        };
        HostCell::global().with(|runtime| runtime.update_menu_entry(handle, id, detail, badge))
    }))
}
