use std::mem::{offset_of, size_of};

use amm_abi::types::{AMM_ABI_MAJOR, AMM_ABI_MINOR, AmmMenuStyle, AmmMenuTable};
use amm_core::traits::AbiSized;
use amml_api::Provided;

const HEADER: usize = 8;
const SLOT: usize = 8;

#[test]
fn menu_table_starts_with_size_and_version_and_keeps_its_slot_order() {
    assert_eq!((offset_of!(AmmMenuTable, size), offset_of!(AmmMenuTable, version)), (0, 4));
    assert_eq!(offset_of!(AmmMenuTable, update_menu_entry), HEADER);
    assert_eq!(size_of::<AmmMenuTable>(), HEADER + SLOT);
}

/// The menu table is optional: its name is its own, so a manager without it is a manager the other five tables
/// still work with.
#[test]
fn menu_table_is_its_own_table_at_the_abi_version() {
    assert_eq!(AmmMenuTable::NAME, "alaydriem.modmanager.menu");
    assert_eq!((AmmMenuTable::MAJOR, AmmMenuTable::MINOR), (AMM_ABI_MAJOR as u16, AMM_ABI_MINOR as u16));
}

/// The style is a sized struct that ends with a field, so a later field grows `size_of` and the declared size says
/// which fields the other side has.
#[test]
fn menu_style_is_a_sized_struct_without_tail_padding() {
    assert_eq!(offset_of!(AmmMenuStyle, size), 0);
    assert_eq!(offset_of!(AmmMenuStyle, badge_len) + 8, size_of::<AmmMenuStyle>());
    assert_eq!(
        (AmmMenuStyle::BASE_SIZE, AmmMenuStyle::blank().size as usize),
        (size_of::<AmmMenuStyle>(), size_of::<AmmMenuStyle>())
    );
}
