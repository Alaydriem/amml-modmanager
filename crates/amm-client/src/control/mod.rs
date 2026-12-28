//! The controls a mod shows outside the game, such as on a Stream Deck key. A mod has a fixed list of `ControlSpec`
//! and an array of `ControlState` in the same order, and calls `ControlSet::sync` on each client tick. The manager's
//! controls table is looked up in the registry as needed: it is in no `uses` block, and a manager without it is no
//! error.

pub mod control_id;
pub mod control_set;
pub(crate) mod control_slot;
pub mod control_spec;
pub mod control_state;
pub mod control_text;

pub use amml_hub_protocol::ControlKind;
pub use control_id::ControlId;
pub use control_set::ControlSet;
pub(crate) use control_slot::ControlSlot;
pub use control_spec::ControlSpec;
pub use control_state::ControlState;
pub use control_text::ControlText;
