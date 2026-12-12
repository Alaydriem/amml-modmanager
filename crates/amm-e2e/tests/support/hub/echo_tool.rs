use amm_client::hub::{HubError, HubReply, HubTool};
use serde_json::Value;

/// A tool that gives its arguments back.
pub struct EchoTool;

impl HubTool for EchoTool {
    type Args = Value;
    type Reply = Value;
    const NAME: &'static str = "echo";
    const DESCRIPTION: &'static str = "Gives the arguments back";

    fn call(&self, args: Value) -> Result<HubReply<Value>, HubError> {
        Ok(HubReply::Json(args))
    }
}
