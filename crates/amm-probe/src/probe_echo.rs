use amm_client::hub::{HubError, HubReply, HubTool};

use crate::ProbeText;

/// The hub tool `probe_echo`: gives the text back.
pub struct ProbeEcho;

impl HubTool for ProbeEcho {
    type Args = ProbeText;
    type Reply = ProbeText;
    const NAME: &'static str = "echo";
    const DESCRIPTION: &'static str = "Gives the text back. A test tool of the probe mod.";

    fn call(&self, args: ProbeText) -> Result<HubReply<ProbeText>, HubError> {
        Ok(HubReply::Json(args))
    }
}
