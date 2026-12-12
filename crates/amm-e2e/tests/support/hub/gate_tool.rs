use std::sync::Mutex;
use std::sync::mpsc::{Receiver, SyncSender};
use std::time::Duration;

use amm_client::hub::{HubError, HubReply, HubTool};
use serde_json::{Value, json};

/// A tool that tells the test it started, then waits on a bounded channel until the test lets it go.
pub struct GateTool {
    started: Mutex<SyncSender<()>>,
    go: Mutex<Receiver<()>>,
}

impl GateTool {
    const WAIT: Duration = Duration::from_secs(10);

    pub fn new(started: SyncSender<()>, go: Receiver<()>) -> GateTool {
        GateTool { started: Mutex::new(started), go: Mutex::new(go) }
    }
}

impl HubTool for GateTool {
    type Args = Value;
    type Reply = Value;
    const NAME: &'static str = "gate";
    const DESCRIPTION: &'static str = "Waits until it is let go";

    fn call(&self, _: Value) -> Result<HubReply<Value>, HubError> {
        let started = self.started.lock().map_err(|_| HubError::internal("started lock"))?;
        started.send(()).map_err(|_| HubError::internal("test gone"))?;
        drop(started);
        let go = self.go.lock().map_err(|_| HubError::internal("go lock"))?;
        go.recv_timeout(Self::WAIT).map_err(|_| HubError::timeout("never let go"))?;
        Ok(HubReply::Json(json!({ "released": true })))
    }
}
