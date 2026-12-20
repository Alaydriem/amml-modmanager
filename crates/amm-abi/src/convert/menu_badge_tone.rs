use amm_core::structs::menu::MenuBadgeTone;

use crate::types::{AmmMenuBadgeTone, AmmStatus};

impl TryFrom<u32> for AmmMenuBadgeTone {
    type Error = AmmStatus;

    /// A value above 3 is `InvalidArgument`.
    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(AmmMenuBadgeTone::Accent),
            1 => Ok(AmmMenuBadgeTone::Success),
            2 => Ok(AmmMenuBadgeTone::Warning),
            3 => Ok(AmmMenuBadgeTone::Danger),
            _ => Err(AmmStatus::InvalidArgument),
        }
    }
}

impl From<AmmMenuBadgeTone> for MenuBadgeTone {
    fn from(value: AmmMenuBadgeTone) -> Self {
        match value {
            AmmMenuBadgeTone::Accent => MenuBadgeTone::Accent,
            AmmMenuBadgeTone::Success => MenuBadgeTone::Success,
            AmmMenuBadgeTone::Warning => MenuBadgeTone::Warning,
            AmmMenuBadgeTone::Danger => MenuBadgeTone::Danger,
        }
    }
}

impl From<MenuBadgeTone> for AmmMenuBadgeTone {
    fn from(value: MenuBadgeTone) -> Self {
        match value {
            MenuBadgeTone::Accent => AmmMenuBadgeTone::Accent,
            MenuBadgeTone::Success => AmmMenuBadgeTone::Success,
            MenuBadgeTone::Warning => AmmMenuBadgeTone::Warning,
            MenuBadgeTone::Danger => AmmMenuBadgeTone::Danger,
        }
    }
}
