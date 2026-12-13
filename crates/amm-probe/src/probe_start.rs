use std::sync::Arc;

use amm_client::hub::{HubError, HubReply, HubTool};

use crate::{ProbeAck, ProbeNoArgs, ProbeRequest, ProbeSwitch};

/// The hub tool `probe_start`: asks the checks to start at the next tick.
pub struct ProbeStart {
    switch: Arc<ProbeSwitch>,
}

impl ProbeStart {
    pub fn new(switch: Arc<ProbeSwitch>) -> Self {
        Self { switch }
    }
}

impl HubTool for ProbeStart {
    type Args = ProbeNoArgs;
    type Reply = ProbeAck;
    const NAME: &'static str = "start";
    const DESCRIPTION: &'static str = "Starts the probe's in-game checks. The probe is idle until this call.";

    fn call(&self, _args: ProbeNoArgs) -> Result<HubReply<ProbeAck>, HubError> {
        self.switch.request(ProbeRequest::Start);
        Ok(HubReply::Json(ProbeAck { requested: "start".to_owned() }))
    }
}
