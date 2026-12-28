use std::mem::{offset_of, size_of};

use amm_abi::types::{
    AMM_ABI_MAJOR, AMM_ABI_MINOR, AmmControlKind, AmmControlSpec, AmmControlState, AmmControlsTable, AmmEvent,
    AmmEventKind, AmmStatus,
};
use amm_core::structs::event::ModEvent;
use amm_core::traits::AbiSized;
use amml_api::Provided;

const HEADER: usize = 8;
const SLOT: usize = 8;

/// The controls table is optional: its name is its own, and its slots keep their offsets.
#[test]
fn controls_table_is_its_own_table_at_the_abi_version() {
    assert_eq!(AmmControlsTable::NAME, "alaydriem.modmanager.controls");
    assert_eq!((AmmControlsTable::MAJOR, AmmControlsTable::MINOR), (AMM_ABI_MAJOR as u16, AMM_ABI_MINOR as u16));
    assert_eq!((offset_of!(AmmControlsTable, size), offset_of!(AmmControlsTable, version)), (0, 4));
    assert_eq!(offset_of!(AmmControlsTable, publish_control), HEADER);
    assert_eq!(offset_of!(AmmControlsTable, set_control_state), HEADER + SLOT);
    assert_eq!(size_of::<AmmControlsTable>(), HEADER + 2 * SLOT);
}

#[test]
fn control_structs_are_sized_structs_without_tail_padding() {
    assert_eq!((offset_of!(AmmControlSpec, size), offset_of!(AmmControlSpec, kind)), (0, 4));
    assert_eq!(offset_of!(AmmControlSpec, accent_len) + 8, size_of::<AmmControlSpec>());
    assert_eq!(size_of::<AmmControlSpec>(), 88);
    assert_eq!(offset_of!(AmmControlState, text_len) + 8, size_of::<AmmControlState>());
    assert_eq!(size_of::<AmmControlState>(), 24);
    // a field added later must not raise the smallest size a mod may declare
    assert_eq!((AmmControlSpec::BASE_SIZE, AmmControlState::BASE_SIZE), (88, 24));
}

#[test]
fn a_kind_the_manager_does_not_know_is_refused() {
    assert_eq!(AmmControlKind::try_from(4), Err(AmmStatus::InvalidArgument));
}

#[test]
fn a_control_event_with_a_step_out_of_range_is_refused() {
    let bad = AmmEvent { kind: AmmEventKind::Control, capability: 0, other_mod: 0, phase: 3, code: 1, x: 0.0, y: 0.0 };
    assert_eq!(ModEvent::try_from(&bad), Err(AmmStatus::InvalidArgument));
}
