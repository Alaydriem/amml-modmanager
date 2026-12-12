use amm_client::hub::{HubError, HubRoute, RouteInput, RouteMethod};
use serde_json::{Value, json};

pub struct QueryRoute;

impl HubRoute for QueryRoute {
    type Request = ();
    type Response = Value;
    const METHOD: RouteMethod = RouteMethod::Get;
    const PATH: &'static str = "/all";
    const SUMMARY: &'static str = "Gives the query back";

    fn call(&self, input: RouteInput<()>) -> Result<Value, HubError> {
        Ok(json!({ "query": input.query }))
    }
}
