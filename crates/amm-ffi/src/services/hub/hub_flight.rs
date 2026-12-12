use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use super::HubSlot;

/// The hub calls running now. At most `limit` run at once; `enter` past that is refused, so a flood of calls cannot
/// pile up blocked threads. The host stop waits on it until the running calls end.
#[derive(Debug)]
pub struct HubFlight {
    limit: usize,
    running: AtomicUsize,
}

impl HubFlight {
    const POLL: Duration = Duration::from_millis(1);

    pub fn new(limit: usize) -> HubFlight {
        HubFlight { limit, running: AtomicUsize::new(0) }
    }

    pub fn new_shared(limit: usize) -> Arc<HubFlight> {
        Arc::new(Self::new(limit))
    }

    /// Takes one slot, or `None` while `limit` calls run. The slot is given back when it is dropped.
    pub fn enter(self: &Arc<Self>) -> Option<HubSlot> {
        let taken = self
            .running
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |running| (running < self.limit).then_some(running + 1));
        taken.ok().map(|_| HubSlot::new(Arc::clone(self)))
    }

    pub fn running(&self) -> usize {
        self.running.load(Ordering::SeqCst)
    }

    /// Waits until no call runs, for at most `timeout`. True when none runs.
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while self.running() > 0 {
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Self::POLL);
        }
        true
    }

    pub(super) fn leave(&self) {
        self.running.fetch_sub(1, Ordering::SeqCst);
    }
}
