use schemars::JsonSchema;
use serde::Deserialize;

/// The arguments of `probe_start` and `probe_stop`: none. The hub takes `instance` off before the call.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct ProbeNoArgs {}
