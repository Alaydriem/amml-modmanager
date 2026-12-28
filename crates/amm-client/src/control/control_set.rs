use amm_abi::types::AmmStatus;
use amm_core::errors::LinkError;

use super::{ControlId, ControlSlot, ControlSpec, ControlState};
use crate::link::ManagerLink;

/// The controls of a mod, kept in step with the manager. Call `sync` on each client tick: it publishes the controls on
/// each new connection, then sends the states that changed. A tick with no change calls no table and allocates
/// nothing.
pub struct ControlSet {
    specs: &'static [ControlSpec],
    // One per spec, in the same order
    slots: Vec<ControlSlot>,
    // The connection the slots are of; `None` until the manager permitted the publish
    connection: Option<u64>,
    // A call the manager did not permit is already in the log
    deferred: bool,
}

impl ControlSet {
    pub fn new(specs: &'static [ControlSpec]) -> Self {
        Self { specs, slots: vec![ControlSlot::new(); specs.len()], connection: None, deferred: false }
    }

    /// Brings the manager up to date with `states`, one per spec and in the same order. It does nothing while `link`
    /// is not connected, or with a manager that has no controls. A call the manager does not permit now, as one from
    /// a layer callback, is made again on the next `sync`.
    pub fn sync(&mut self, link: &ManagerLink, states: &[ControlState]) {
        let Some(connection) = link.connection_serial() else {
            return;
        };
        if self.connection != Some(connection) {
            if !self.publish(link) {
                self.connection = None;
                return;
            }
            self.connection = Some(connection);
        }
        for ((spec, slot), state) in self.specs.iter().zip(&mut self.slots).zip(states) {
            let Some(id) = slot.id else { continue };
            if slot.sent == Some(*state) {
                continue;
            }
            let result = link.set_control_state(id, state);
            if result == Err(LinkError::from(AmmStatus::NotPermitted)) {
                Self::note_deferred(&mut self.deferred, link);
                continue;
            }
            // Kept also after a refusal, so the call is not made again on each tick
            slot.sent = Some(*state);
            if let Err(error) = result
                && !slot.state_refused
            {
                slot.state_refused = true;
                let error = error.to_string();
                link.ctx()
                    .log()
                    .warn("manager refused the state of a control", &[("control", spec.id), ("error", &error)]);
            }
        }
    }

    /// The index in the spec list of the control `ModEvent::Control` names, as
    /// `set.action(ControlId(control))`.
    pub fn action(&self, id: ControlId) -> Option<usize> {
        self.slots.iter().position(|slot| slot.id == Some(id))
    }

    // False when the manager does not permit the calls now, so the publish is still to do
    fn publish(&mut self, link: &ManagerLink) -> bool {
        self.slots.fill(ControlSlot::new());
        for (index, spec) in self.specs.iter().enumerate() {
            match link.publish_control(spec) {
                Ok(Some(id)) => {
                    if self.action(id).is_some() {
                        link.ctx().log().warn("two controls have one id", &[("control", spec.id)]);
                    }
                    self.slots[index].id = Some(id);
                }
                Ok(None) => {
                    link.ctx().log().info("the manager has no controls table, no control is shown", &[]);
                    break;
                }
                Err(error) if error == LinkError::from(AmmStatus::NotPermitted) => {
                    Self::note_deferred(&mut self.deferred, link);
                    return false;
                }
                Err(error) => {
                    let error = error.to_string();
                    link.ctx().log().warn("manager refused a control", &[("control", spec.id), ("error", &error)]);
                }
            }
        }
        true
    }

    // One line for the life of the set, so a mod that always calls from the wrong place logs no line on each tick
    fn note_deferred(deferred: &mut bool, link: &ManagerLink) {
        if !*deferred {
            *deferred = true;
            link.ctx().log().warn("the manager does not permit a control call now, it is made again later", &[]);
        }
    }
}
