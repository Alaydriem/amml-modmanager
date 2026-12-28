use amm_abi::types::{AmmControlKind, AmmControlSpec};
use amm_core::traits::AbiSized;

use super::ControlKind;

/// What a control is, fixed for the life of the mod. `id` is 1 to 32 characters of a-z, 0-9 and _; a control with the
/// id of a `Global` key bind replaces the button of that bind. `label` is 1 to 40 characters. `icon` and `icon_on` are
/// SVG text of at most 8 KiB each, for `include_str!`; a `Stepper` uses `icon` for step down and `icon_on` for step
/// up. `accent` is `#RRGGBB`. The manager refuses a control with a field out of these bounds.
#[derive(Debug, Clone, Copy)]
pub struct ControlSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: ControlKind,
    pub icon: Option<&'static str>,
    pub icon_on: Option<&'static str>,
    pub accent: Option<&'static str>,
}

impl ControlSpec {
    /// A control with no icon and no colour; set those with `..ControlSpec::new(id, label, kind)`.
    pub const fn new(id: &'static str, label: &'static str, kind: ControlKind) -> Self {
        Self { id, label, kind, icon: None, icon_on: None, accent: None }
    }

    // Every text is `'static`, so the pointers stay valid for any call
    pub(crate) fn to_abi(self) -> AmmControlSpec {
        let mut spec = AmmControlSpec::blank();
        spec.kind = AmmControlKind::from(self.kind) as u32;
        (spec.id, spec.id_len) = (self.id.as_ptr(), self.id.len());
        (spec.label, spec.label_len) = (self.label.as_ptr(), self.label.len());
        if let Some(icon) = self.icon {
            (spec.icon, spec.icon_len) = (icon.as_ptr(), icon.len());
        }
        if let Some(icon_on) = self.icon_on {
            (spec.icon_on, spec.icon_on_len) = (icon_on.as_ptr(), icon_on.len());
        }
        if let Some(accent) = self.accent {
            (spec.accent, spec.accent_len) = (accent.as_ptr(), accent.len());
        }
        spec
    }
}
