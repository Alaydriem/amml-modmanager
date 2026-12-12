use amm_client::hub::{HubError, HubReply, HubTool};
use serde_json::Value;

pub struct EchoTool;

impl HubTool for EchoTool {
    type Args = Value;
    type Reply = Value;
    const NAME: &'static str = "echo";
    const DESCRIPTION: &'static str = "Gives the arguments back";
    const DEFAULT_TIMEOUT_MS: u64 = 15_000;
    const MAX_TIMEOUT_MS: u64 = 60_000;
    const TIMEOUT_FIELD: Option<&'static str> = Some("timeout_ms");

    fn call(&self, args: Value) -> Result<HubReply<Value>, HubError> {
        Ok(HubReply::Json(args))
    }
}
