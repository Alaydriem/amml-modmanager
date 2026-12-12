use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The text `probe_echo` takes and gives back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProbeText {
    pub text: String,
}
