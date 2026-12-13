/// What an MCP caller asked the probe to do. `ProbeChecks` applies it at the next tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeRequest {
    /// Run the checks from the overlay lease onward.
    Start,
    /// Let go of every key and lease and wait again.
    Stop,
}
