use schemars::JsonSchema;
use serde::Serialize;

/// The reply of `GET /mods/probe/ping`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ProbePong {
    pub pong: bool,
}
