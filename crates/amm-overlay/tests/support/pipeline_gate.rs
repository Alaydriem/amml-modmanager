use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use amm_overlay::{D3d12Pipelines, PipelineMaker};

/// Holds the pipeline thread of the makers it gives while it is closed, so a test decides when pipelines come. It
/// starts open. Dropping it opens it, since the drop of a maker joins its thread.
pub struct PipelineGate {
    closed: Arc<(Mutex<bool>, Condvar)>,
}

impl PipelineGate {
    // a thread nobody lets go continues after this, so a broken test fails and does not hang
    const LIMIT: Duration = Duration::from_secs(20);

    pub fn new() -> Self {
        Self { closed: Arc::new((Mutex::new(false), Condvar::new())) }
    }

    /// A maker of real pipelines whose thread waits at this gate before each of them.
    pub fn maker(&self) -> PipelineMaker {
        let gate = self.closed.clone();
        PipelineMaker::with_make(move |device, format| {
            let (closed, opened) = &*gate;
            drop(opened.wait_timeout_while(closed.lock().unwrap(), Self::LIMIT, |closed| *closed).unwrap());
            D3d12Pipelines::new(device, format)
        })
    }

    pub fn close(&self) {
        *self.closed.0.lock().unwrap() = true;
    }

    pub fn open(&self) {
        *self.closed.0.lock().unwrap() = false;
        self.closed.1.notify_all();
    }
}

impl Drop for PipelineGate {
    fn drop(&mut self) {
        self.open();
    }
}
