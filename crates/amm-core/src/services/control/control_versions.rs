use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Two counters another thread reads without the host lock: one moves when the control catalog would answer
/// differently, one when the control states would.
#[derive(Debug, Default)]
pub struct ControlVersions {
    catalog: AtomicU64,
    state: AtomicU64,
}

impl ControlVersions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn new_shared() -> Arc<Self> {
        Arc::new(Self::new())
    }

    pub fn catalog(&self) -> u64 {
        // Acquire pairs with the Release of the bump: a reader that sees the number sees the change it counts
        self.catalog.load(Ordering::Acquire)
    }

    pub fn state(&self) -> u64 {
        // Acquire pairs with the Release of the bump, as for `catalog`
        self.state.load(Ordering::Acquire)
    }

    /// The catalog changed. The states go with it, so they move too.
    pub fn bump_catalog(&self) {
        self.catalog.fetch_add(1, Ordering::Release);
        self.bump_state();
    }

    pub fn bump_state(&self) {
        self.state.fetch_add(1, Ordering::Release);
    }
}
