use std::mem::{offset_of, size_of};

use amm_abi::types::{AMM_ABI_MAJOR, AMM_ABI_MINOR, AmmHubOwner, AmmHubReply, AmmHubTable};
use amml_api::Provided;

const HEADER: usize = 8;
const SLOT: usize = 8;

#[test]
fn hub_table_starts_with_size_and_version_and_keeps_its_slot_order() {
    assert_eq!((offset_of!(AmmHubTable, size), offset_of!(AmmHubTable, version)), (0, 4));
    let slots = [
        offset_of!(AmmHubTable, open),
        offset_of!(AmmHubTable, register_tool),
        offset_of!(AmmHubTable, register_route),
        offset_of!(AmmHubTable, close),
    ];
    assert_eq!(slots.to_vec(), (0..4).map(|slot| HEADER + slot * SLOT).collect::<Vec<_>>());
    assert_eq!(size_of::<AmmHubTable>(), HEADER + 4 * SLOT);
}

#[test]
fn hub_table_is_provided_under_its_name_at_the_abi_version() {
    assert_eq!(AmmHubTable::NAME, "alaydriem.modmanager.hub");
    assert_eq!((AmmHubTable::MAJOR, AmmHubTable::MINOR), (AMM_ABI_MAJOR as u16, AMM_ABI_MINOR as u16));
}

#[test]
fn hub_reply_and_owner_have_the_documented_layout() {
    assert_eq!(size_of::<AmmHubOwner>(), 8);
    assert_eq!(
        [offset_of!(AmmHubReply, data), offset_of!(AmmHubReply, len), offset_of!(AmmHubReply, free)],
        [0, 8, 16]
    );
}
