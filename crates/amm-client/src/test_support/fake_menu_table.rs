use amm_abi::types::{AMM_ABI_MINOR, AmmHandle, AmmMenuStyle, AmmMenuTable, AmmStatus};
use amml_api::{ApiError, Ctx};

use super::{FakeTable, MenuUpdate};

/// The manager's optional menu table for a client's tests, as a static. Each `update_menu_entry` call is recorded in
/// the `FakeState` of `FakeTable` for the calling thread, and the call answers with its `menu_update_status`. A test
/// that provides only the five tables is a manager built before the menu table.
pub struct FakeMenuTable;

impl FakeMenuTable {
    pub const TABLE: AmmMenuTable = AmmMenuTable {
        size: size_of::<AmmMenuTable>() as u32,
        version: AMM_ABI_MINOR,
        update_menu_entry: Some(Self::update_menu_entry),
    };

    /// Provides the menu table into the registry of `ctx`.
    pub fn provide(ctx: &Ctx) -> Result<(), ApiError> {
        static TABLE: AmmMenuTable = FakeMenuTable::TABLE;
        ctx.registry().provide(&TABLE)
    }

    unsafe extern "C" fn update_menu_entry(_: AmmHandle, id: u16, style: *const AmmMenuStyle) -> AmmStatus {
        // SAFETY: the link passes a live style for the call
        let style = unsafe { *style };
        // SAFETY: the link passes texts of their lengths in readable bytes for the call
        let (detail, badge) =
            unsafe { (Self::text(style.detail, style.detail_len), Self::text(style.badge, style.badge_len)) };
        let badge = (!badge.is_empty()).then_some((badge, style.badge_tone));
        FakeTable::with(|state| {
            state.calls.push("update_menu_entry");
            state.menu_updates.push(MenuUpdate { id, detail, badge });
            state.menu_update_status
        })
    }

    // The text at `ptr`, which holds `len` readable bytes
    unsafe fn text(ptr: *const u8, len: usize) -> String {
        if len == 0 {
            return String::new();
        }
        // SAFETY: the caller gives len readable bytes at a non-null ptr
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(ptr, len) }).into_owned()
    }
}
