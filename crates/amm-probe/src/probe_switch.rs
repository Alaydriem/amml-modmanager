use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use crate::ProbeRequest;

/// The probe's on/off state. The hub tools put a request here from the hub thread; `ProbeChecks::tick` takes it on
/// the game thread. `ProbeLayer` reads `is_active` on the render thread. Nothing here is saved: every game start is
/// idle.
pub struct ProbeSwitch {
    // One pending request: `NONE`, `START` or `STOP`. A newer request replaces one not taken yet.
    request: AtomicU8,
    active: AtomicBool,
}

impl ProbeSwitch {
    const NONE: u8 = 0;
    const START: u8 = 1;
    const STOP: u8 = 2;

    pub fn new() -> Self {
        Self { request: AtomicU8::new(Self::NONE), active: AtomicBool::new(false) }
    }

    pub fn new_shared() -> Arc<Self> {
        Arc::new(Self::new())
    }

    /// Asks for a start or a stop at the next tick.
    pub fn request(&self, request: ProbeRequest) {
        let value = match request {
            ProbeRequest::Start => Self::START,
            ProbeRequest::Stop => Self::STOP,
        };
        // Release: pairs with the Acquire swap in `take`, which the game thread runs
        self.request.store(value, Ordering::Release);
    }

    /// The pending request, if any, and clears it.
    pub fn take(&self) -> Option<ProbeRequest> {
        // Acquire: pairs with the Release store in `request`, which the hub thread runs
        match self.request.swap(Self::NONE, Ordering::Acquire) {
            Self::START => Some(ProbeRequest::Start),
            Self::STOP => Some(ProbeRequest::Stop),
            _ => None,
        }
    }

    /// Whether the checks run now.
    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    /// Set by `ProbeChecks` when a start or a stop is applied.
    pub fn set_active(&self, active: bool) {
        self.active.store(active, Ordering::Relaxed);
    }
}

impl Default for ProbeSwitch {
    fn default() -> Self {
        Self::new()
    }
}
