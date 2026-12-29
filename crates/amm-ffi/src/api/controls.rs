use amm_abi::types::{AmmControlKind, AmmControlSpec, AmmControlState, AmmHandle, AmmStatus};
use amm_core::services::{ControlBook, IconCheck};
use amm_core::structs::control::ControlValue;
use amml_hub_protocol::{ControlKind, ControlSpec};

use crate::services::{Boundary, HostCell};

// the longest UTF-8 form of one character
const CHAR_BYTES: usize = 4;
// `#RRGGBB`
const ACCENT_BYTES: usize = 7;

/// Controls table `publish_control`. See `AmmControlsTable` for the statuses.
///
/// # Safety
///
/// `spec` is null or a live `AmmControlSpec` that holds the bytes its `size` declares, and its texts are null with a
/// length of 0 or hold their lengths in readable bytes, for the call; `out_id` is null or writable for the call.
pub unsafe extern "C" fn amm_publish_control(
    handle: AmmHandle,
    spec: *const AmmControlSpec,
    out_id: *mut u16,
) -> AmmStatus {
    Boundary::status(Boundary::table(|| {
        let out_id = Boundary::writable(out_id)?;
        // SAFETY: the caller gives a null or live spec of its declared size for the call, copied here
        let spec = unsafe { Boundary::sized_input(spec) }?;
        let kind = ControlKind::from(AmmControlKind::try_from(spec.kind)?);
        // SAFETY: the caller gives id_len readable bytes at id for the call
        let id = unsafe { Boundary::bounded_text(spec.id, spec.id_len, ControlBook::ID_MAX) }?;
        // SAFETY: the caller gives label_len readable bytes at label for the call
        let label = unsafe { Boundary::bounded_text(spec.label, spec.label_len, ControlBook::LABEL_MAX * CHAR_BYTES) }?;
        // SAFETY: the caller gives icon_len readable bytes at icon for the call
        let icon = unsafe { Boundary::bounded_text(spec.icon, spec.icon_len, IconCheck::MAX_BYTES) }?;
        // SAFETY: the caller gives icon_on_len readable bytes at icon_on for the call
        let icon_on = unsafe { Boundary::bounded_text(spec.icon_on, spec.icon_on_len, IconCheck::MAX_BYTES) }?;
        // SAFETY: the caller gives accent_len readable bytes at accent for the call
        let accent = unsafe { Boundary::bounded_text(spec.accent, spec.accent_len, ACCENT_BYTES) }?;
        let [icon, icon_on, accent] = [icon, icon_on, accent].map(|text| (!text.is_empty()).then(|| text.to_owned()));
        let spec =
            ControlSpec { id: id.to_owned(), label: label.to_owned(), kind, icon, icon_on, accent, target: None };
        let number = HostCell::global().with(|runtime| runtime.publish_control(handle, spec))?;
        // SAFETY: out_id is non-null and aligned, as checked, and the caller gives it writable for the call
        unsafe { out_id.write(number) };
        Ok(())
    }))
}

/// Controls table `set_control_state`. See `AmmControlsTable` for the statuses.
///
/// # Safety
///
/// `state` is null or a live `AmmControlState` that holds the bytes its `size` declares, and its text is null with a
/// length of 0 or holds its length in readable bytes, for the call.
pub unsafe extern "C" fn amm_set_control_state(handle: AmmHandle, id: u16, state: *const AmmControlState) -> AmmStatus {
    Boundary::status(Boundary::table(|| {
        // SAFETY: the caller gives a null or live state of its declared size for the call, copied here
        let state = unsafe { Boundary::sized_input(state) }?;
        // SAFETY: the caller gives text_len readable bytes at text for the call
        let text = unsafe { Boundary::bounded_text(state.text, state.text_len, ControlBook::TEXT_MAX * CHAR_BYTES) }?;
        let value = ControlValue { on: state.on != 0, text: Some(text), available: state.available != 0 };
        HostCell::global().with(|runtime| runtime.set_control_state(handle, id, value))
    }))
}
