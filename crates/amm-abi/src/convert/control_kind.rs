use amml_hub_protocol::ControlKind;

use crate::types::{AmmControlKind, AmmStatus};

impl TryFrom<u32> for AmmControlKind {
    type Error = AmmStatus;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(AmmControlKind::Button),
            1 => Ok(AmmControlKind::Toggle),
            2 => Ok(AmmControlKind::Choice),
            3 => Ok(AmmControlKind::Stepper),
            _ => Err(AmmStatus::InvalidArgument),
        }
    }
}

impl From<AmmControlKind> for ControlKind {
    fn from(value: AmmControlKind) -> Self {
        match value {
            AmmControlKind::Button => ControlKind::Button,
            AmmControlKind::Toggle => ControlKind::Toggle,
            AmmControlKind::Choice => ControlKind::Choice,
            AmmControlKind::Stepper => ControlKind::Stepper,
        }
    }
}

impl From<ControlKind> for AmmControlKind {
    fn from(value: ControlKind) -> Self {
        match value {
            ControlKind::Button => AmmControlKind::Button,
            ControlKind::Toggle => AmmControlKind::Toggle,
            ControlKind::Choice => AmmControlKind::Choice,
            ControlKind::Stepper => AmmControlKind::Stepper,
        }
    }
}
