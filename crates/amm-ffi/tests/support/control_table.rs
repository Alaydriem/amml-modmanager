use amm_abi::types::{AmmControlKind, AmmControlSpec, AmmControlState, AmmControlsTable, AmmHandle, AmmStatus};
use amm_core::traits::AbiSized;
use amm_ffi::api::ManagerTables;

/// The calls of the controls table as a mod makes them.
pub struct ControlTable;

impl ControlTable {
    pub fn table() -> &'static AmmControlsTable {
        ManagerTables::CONTROLS
    }

    /// A spec that borrows `id` and `label`, with no icon and no accent.
    pub fn spec(id: &str, label: &str, kind: AmmControlKind) -> AmmControlSpec {
        AmmControlSpec {
            kind: kind as u32,
            id: id.as_ptr(),
            id_len: id.len(),
            label: label.as_ptr(),
            label_len: label.len(),
            ..AmmControlSpec::blank()
        }
    }

    pub fn publish_spec(handle: AmmHandle, spec: &AmmControlSpec) -> (AmmStatus, u16) {
        let publish = Self::table().publish_control.unwrap_or_else(|| panic!("publish_control"));
        let mut id = u16::MAX;
        // SAFETY: the spec, the texts it borrows and the id live for the call
        let status = unsafe { publish(handle, spec, &mut id) };
        (status, id)
    }

    pub fn publish(handle: AmmHandle, id: &str, kind: AmmControlKind) -> u16 {
        let (status, number) = Self::publish_spec(handle, &Self::spec(id, id, kind));
        assert_eq!(status, AmmStatus::Ok, "publish {id}");
        number
    }

    pub fn set(handle: AmmHandle, id: u16, on: bool, text: &str, available: bool) -> AmmStatus {
        let set = Self::table().set_control_state.unwrap_or_else(|| panic!("set_control_state"));
        let state = AmmControlState {
            on: u8::from(on),
            available: u8::from(available),
            text: text.as_ptr(),
            text_len: text.len(),
            ..AmmControlState::blank()
        };
        // SAFETY: the state and its text live for the call
        unsafe { set(handle, id, &state) }
    }
}
