use super::{AMM_ABI_MAJOR, AMM_ABI_MINOR, AmmControlSpec, AmmControlState, AmmHandle, AmmStatus};

/// The registry table `alaydriem.modmanager.controls`: the controls a mod shows outside the game, and their state.
/// It is optional: a manager without it still shows a button for each `Global` key bind of the mod. A press of a
/// published control comes as a `Control` event from `poll_events`. New functions are only added at the end, with a
/// higher minor. A null slot means the function is absent. Game thread. After the manager is disabled every function
/// answers `Disabled`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AmmControlsTable {
    pub size: u32,
    pub version: u32,
    /// Publishes a control of the mod and writes its number to `out_id`. A published control with the id of a `Global`
    /// key bind replaces the button of that bind. Publishing an id again replaces the control and keeps its number.
    /// A field out of its bounds, a `kind` the manager does not know, a `size` below the 3.0 struct and text that is
    /// not UTF-8 are `InvalidArgument`; a null `spec` or `out_id`, and a null text with a length that is not 0, are
    /// `NullPointer`; one control more than the manager allows for a mod is `QueueFull`. A refused call changes
    /// nothing. A length over the bound of its field is refused before any byte of the text is read. A press that
    /// waits while the mod publishes the id again with another kind keeps its step: a mod ignores a step that does not
    /// fit the kind of the control. The manager checks the SVG only in part, so a reader of `/controls` must not
    /// trust it.
    pub publish_control:
        Option<unsafe extern "C" fn(handle: AmmHandle, spec: *const AmmControlSpec, out_id: *mut u16) -> AmmStatus>,
    /// Sets the state of control `id`, a number `publish_control` gave. A text of more than 16 characters and a number
    /// the mod has no control for are `InvalidArgument`; a null `state`, and a null text with a length that is not 0,
    /// are `NullPointer`. A call with the state the control has does nothing.
    pub set_control_state:
        Option<unsafe extern "C" fn(handle: AmmHandle, id: u16, state: *const AmmControlState) -> AmmStatus>,
}

// SAFETY: `AmmControlsTable` is `#[repr(C)]` and starts with `size: u32, version: u32`, and `size` is the byte size
// of the provider's table.
#[allow(unsafe_code)]
unsafe impl amml_api::Provided for AmmControlsTable {
    const NAME: &'static str = "alaydriem.modmanager.controls";
    const MAJOR: u16 = AMM_ABI_MAJOR as u16;
    const MINOR: u16 = AMM_ABI_MINOR as u16;
}
