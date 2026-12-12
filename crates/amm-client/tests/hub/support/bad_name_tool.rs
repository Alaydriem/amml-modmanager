use amm_client::hub::{HubError, HubReply, HubTool};
use serde_json::Value;

pub struct BadNameTool;

impl HubTool for BadNameTool {
    type Args = Value;
    type Reply = Value;
    const NAME: &'static str = "bad name!";
    const DESCRIPTION: &'static str = "Has a name the hub refuses";

    fn call(&self, args: Value) -> Result<HubReply<Value>, HubError> {
        Ok(HubReply::Json(args))
    }
}
