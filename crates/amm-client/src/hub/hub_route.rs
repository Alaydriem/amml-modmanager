use amml_hub_protocol::RouteMethod;
use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{HubError, RouteInput};

/// An HTTP route a mod offers, served at `/mods/<module><PATH>`. A `GET` route has `()` as its request.
pub trait HubRoute: Send + Sync + 'static {
    type Request: DeserializeOwned + JsonSchema;
    type Response: Serialize + JsonSchema;
    const METHOD: RouteMethod;
    const PATH: &'static str;
    const SUMMARY: &'static str;
    const DEFAULT_TIMEOUT_MS: u64 = 10_000;

    fn call(&self, input: RouteInput<Self::Request>) -> Result<Self::Response, HubError>;
}
