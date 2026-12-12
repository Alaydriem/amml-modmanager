use amm_client::hub::{HubError, HubReply, HubTool};
use serde_json::Value;

pub struct FailTool;

impl HubTool for FailTool {
    type Args = Value;
    type Reply = Value;
    const NAME: &'static str = "fail";
    const DESCRIPTION: &'static str = "Always fails";

    fn call(&self, _: Value) -> Result<HubReply<Value>, HubError> {
        Err(HubError::not_found("no such player"))
    }
}
