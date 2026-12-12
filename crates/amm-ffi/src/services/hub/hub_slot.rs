use std::sync::Arc;

use super::HubFlight;

/// One running hub call in a `HubFlight`; dropping it ends the call's place.
#[derive(Debug)]
pub struct HubSlot {
    flight: Arc<HubFlight>,
}

impl HubSlot {
    pub(super) fn new(flight: Arc<HubFlight>) -> HubSlot {
        HubSlot { flight }
    }
}

impl Drop for HubSlot {
    fn drop(&mut self) {
        self.flight.leave();
    }
}
