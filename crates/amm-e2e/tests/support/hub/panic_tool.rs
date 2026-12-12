use amm_client::hub::{HubError, HubReply, HubTool};
use serde_json::Value;

/// A tool that always panics.
pub struct PanicTool;

impl HubTool for PanicTool {
    type Args = Value;
    type Reply = Value;
    const NAME: &'static str = "boom";
    const DESCRIPTION: &'static str = "Always panics";

    fn call(&self, _: Value) -> Result<HubReply<Value>, HubError> {
        panic!("handler panic")
    }
}
