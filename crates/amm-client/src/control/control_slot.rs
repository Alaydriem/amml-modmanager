use super::{ControlId, ControlState};

/// What a `ControlSet` knows of one control on its present connection.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ControlSlot {
    // `None` while not published, and for a control the manager refused
    pub(crate) id: Option<ControlId>,
    // The state of the last `set_control_state` call
    pub(crate) sent: Option<ControlState>,
    // A refused state is already in the log
    pub(crate) state_refused: bool,
}

impl ControlSlot {
    pub(crate) const fn new() -> Self {
        Self { id: None, sent: None, state_refused: false }
    }
}
