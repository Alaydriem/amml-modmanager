use amm_abi::types::{
    AMM_ABI_MINOR, AmmControlKind, AmmControlSpec, AmmControlState, AmmControlsTable, AmmHandle, AmmStatus,
};
use amm_core::structs::control::ControlValue;
use amm_core::structs::event::ModEvent;
use amm_core::structs::registry::ModIndex;
use amml_api::{ApiError, Ctx};
use amml_hub_protocol::{ControlKind, ControlSpec};

use super::{ControlUpdate, FakeTable, PublishedControl};
use crate::control::ControlId;

/// The manager's optional controls table for a client's tests, as a static. Each call is recorded in the `FakeState`
/// of `FakeTable` for the calling thread. It refuses what the manager refuses, with the same status, through the
/// manager's `ControlBook`: a field out of its bounds, a state text of more than 16 characters, a number with no
/// control, and a control more than the default limit of a mod. As in the manager, an id published again is no
/// refusal: it replaces the control and keeps its number. A test that does not provide this table is a manager built
/// before controls.
pub struct FakeControlsTable;

impl FakeControlsTable {
    // The fake has one mod
    const MOD: ModIndex = ModIndex(0);

    pub const TABLE: AmmControlsTable = AmmControlsTable {
        size: size_of::<AmmControlsTable>() as u32,
        version: AMM_ABI_MINOR,
        publish_control: Some(Self::publish_control),
        set_control_state: Some(Self::set_control_state),
    };

    /// Provides the controls table into the registry of `ctx`.
    pub fn provide(ctx: &Ctx) -> Result<(), ApiError> {
        static TABLE: AmmControlsTable = FakeControlsTable::TABLE;
        ctx.registry().provide(&TABLE)
    }

    /// Every `publish_control` call, refused ones too, in order.
    pub fn published() -> Vec<PublishedControl> {
        FakeTable::with(|state| state.published_controls.clone())
    }

    /// Every `set_control_state` call, in order.
    pub fn states() -> Vec<ControlUpdate> {
        FakeTable::with(|state| state.control_updates.clone())
    }

    /// The number of the control published with `id`.
    pub fn id_of(id: &str) -> Option<ControlId> {
        let number = FakeTable::with(|state| state.control_ids.iter().position(|held| held == id))?;
        u16::try_from(number).ok().map(ControlId)
    }

    /// Makes `publish_control` refuse the control with `id`.
    pub fn refuse(id: &str) {
        FakeTable::with(|state| state.refused_controls.push(id.to_owned()));
    }

    /// Queues a press of control `id` with `step` for the link's next `events`.
    pub fn press(id: ControlId, step: i8) {
        FakeTable::push_event(ModEvent::Control { control: id.0, step });
    }

    unsafe extern "C" fn publish_control(_: AmmHandle, spec: *const AmmControlSpec, out_id: *mut u16) -> AmmStatus {
        // SAFETY: the link passes a live spec for the call
        let spec = unsafe { *spec };
        // SAFETY: the link passes each text of the spec with its length in readable bytes for the call
        let published = unsafe {
            PublishedControl {
                id: Self::text(spec.id, spec.id_len),
                label: Self::text(spec.label, spec.label_len),
                kind: spec.kind,
                icon: Self::text(spec.icon, spec.icon_len),
                icon_on: Self::text(spec.icon_on, spec.icon_on_len),
                accent: Self::text(spec.accent, spec.accent_len),
            }
        };
        let number = FakeTable::with(|state| {
            state.calls.push("publish_control");
            state.published_controls.push(published.clone());
            if state.control_publish_status != AmmStatus::Ok {
                return Err(state.control_publish_status);
            }
            if state.refused_controls.contains(&published.id) {
                return Err(AmmStatus::InvalidArgument);
            }
            let kind = ControlKind::from(AmmControlKind::try_from(published.kind)?);
            let [icon, icon_on, accent] =
                [published.icon, published.icon_on, published.accent].map(|text| (!text.is_empty()).then_some(text));
            let spec = ControlSpec {
                id: published.id.clone(),
                label: published.label,
                kind,
                icon,
                icon_on,
                accent,
                target: None,
            };
            let number = state.control_book.publish(Self::MOD, spec).map_err(|error| AmmStatus::from(&error))?;
            if usize::from(number) == state.control_ids.len() {
                state.control_ids.push(published.id);
            }
            Ok(number)
        });
        match number {
            Ok(number) => {
                // SAFETY: the link passes a writable out pointer for the call
                unsafe { out_id.write(number) };
                AmmStatus::Ok
            }
            Err(status) => status,
        }
    }

    unsafe extern "C" fn set_control_state(_: AmmHandle, id: u16, state: *const AmmControlState) -> AmmStatus {
        // SAFETY: the link passes a live state for the call
        let sent = unsafe { *state };
        // SAFETY: the link passes the text with its length in readable bytes for the call
        let text = unsafe { Self::text(sent.text, sent.text_len) };
        let update = ControlUpdate { id, on: sent.on != 0, available: sent.available != 0, text };
        FakeTable::with(|state| {
            state.calls.push("set_control_state");
            state.control_updates.push(update.clone());
            let value = ControlValue { on: update.on, text: Some(&update.text), available: update.available };
            match state.control_book.set_state(Self::MOD, id, value) {
                Ok(_) => state.control_state_status,
                Err(error) => AmmStatus::from(&error),
            }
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
