use serde::Serialize;

/// The reply of `probe_start` and `probe_stop`: the request is taken and runs at the next game tick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProbeAck {
    pub requested: String,
}
