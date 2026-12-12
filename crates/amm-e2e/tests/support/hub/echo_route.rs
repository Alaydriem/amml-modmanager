use amm_client::hub::{HubError, HubRoute, RouteInput, RouteMethod};
use serde_json::Value;

/// A POST route that gives the body back.
pub struct EchoRoute;

impl HubRoute for EchoRoute {
    type Request = Value;
    type Response = Value;
    const METHOD: RouteMethod = RouteMethod::Post;
    const PATH: &'static str = "/echo";
    const SUMMARY: &'static str = "Gives the body back";

    fn call(&self, input: RouteInput<Value>) -> Result<Value, HubError> {
        Ok(input.body)
    }
}
