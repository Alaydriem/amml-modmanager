use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{HubError, HubReply};

/// A tool a mod offers to the hub, named `<module>_<NAME>`. `Args` is what the caller sends (without `instance`),
/// and its schema is the tool's input schema.
pub trait HubTool: Send + Sync + 'static {
    type Args: DeserializeOwned + JsonSchema;
    type Reply: Serialize;
    const NAME: &'static str;
    const DESCRIPTION: &'static str;
    const DEFAULT_TIMEOUT_MS: u64 = 10_000;
    const MAX_TIMEOUT_MS: u64 = 10_000;
    // The argument a caller may use to ask for a longer wait
    const TIMEOUT_FIELD: Option<&'static str> = None;

    fn call(&self, args: Self::Args) -> Result<HubReply<Self::Reply>, HubError>;
}
