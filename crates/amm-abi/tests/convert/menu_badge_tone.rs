use amm_abi::types::{AmmMenuBadgeTone, AmmStatus};
use amm_core::structs::menu::MenuBadgeTone;

#[test]
fn every_core_tone_has_a_wire_value_that_comes_back_to_it() {
    for tone in [MenuBadgeTone::Accent, MenuBadgeTone::Success, MenuBadgeTone::Warning, MenuBadgeTone::Danger] {
        let wire = AmmMenuBadgeTone::from(tone);

        assert_eq!(AmmMenuBadgeTone::try_from(wire as u32).map(MenuBadgeTone::from), Ok(tone));
    }
}

#[test]
fn a_wire_value_no_tone_has_is_invalid() {
    assert_eq!(AmmMenuBadgeTone::try_from(4), Err(AmmStatus::InvalidArgument));
    assert_eq!(AmmMenuBadgeTone::try_from(u32::MAX), Err(AmmStatus::InvalidArgument));
}
