use amm_client::hub::{HubError, HubReply, HubTool};
use serde_json::Value;

pub struct ImageTool;

impl HubTool for ImageTool {
    type Args = Value;
    type Reply = Value;
    const NAME: &'static str = "shot";
    const DESCRIPTION: &'static str = "Gives a picture";

    fn call(&self, _: Value) -> Result<HubReply<Value>, HubError> {
        Ok(HubReply::Image { png: vec![1, 2, 3, 4, 5], text: Some("a picture".to_owned()) })
    }
}
