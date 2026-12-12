use amm_client::hub::{HubError, HubRoute, RouteInput, RouteMethod};
use serde_json::Value;

pub struct FailRoute;

impl HubRoute for FailRoute {
    type Request = ();
    type Response = Value;
    const METHOD: RouteMethod = RouteMethod::Get;
    const PATH: &'static str = "/fail";
    const SUMMARY: &'static str = "Always fails";

    fn call(&self, _: RouteInput<()>) -> Result<Value, HubError> {
        Err(HubError::conflict("already running"))
    }
}
