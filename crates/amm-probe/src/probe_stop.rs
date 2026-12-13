use std::sync::Arc;

use amm_client::hub::{HubError, HubReply, HubTool};

use crate::{ProbeAck, ProbeNoArgs, ProbeRequest, ProbeSwitch};

/// The hub tool `probe_stop`: asks the checks to let go of every key and lease and wait again.
pub struct ProbeStop {
    switch: Arc<ProbeSwitch>,
}

impl ProbeStop {
    pub fn new(switch: Arc<ProbeSwitch>) -> Self {
        Self { switch }
    }
}

impl HubTool for ProbeStop {
    type Args = ProbeNoArgs;
    type Reply = ProbeAck;
    const NAME: &'static str = "stop";
    const DESCRIPTION: &'static str = "Stops the probe's checks, lets go of every key and lease, and makes it idle.";

    fn call(&self, _args: ProbeNoArgs) -> Result<HubReply<ProbeAck>, HubError> {
        self.switch.request(ProbeRequest::Stop);
        Ok(HubReply::Json(ProbeAck { requested: "stop".to_owned() }))
    }
}
