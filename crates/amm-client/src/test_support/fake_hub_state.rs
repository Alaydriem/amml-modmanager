use amm_abi::types::AmmStatus;

use super::FakeHubEntry;

/// What the fake hub table holds and records. The entries grow with every registration; a test makes few, so they
/// have no bound.
pub struct FakeHubState {
    // The open owners: id and module
    pub owners: Vec<(u64, String)>,
    pub next_owner: u64,
    pub entries: Vec<FakeHubEntry>,
    // The names of the table functions called, in order
    pub calls: Vec<&'static str>,
    // Answered by `register_tool` and `register_route` when it is not `Ok`
    pub register_status: AmmStatus,
}

impl FakeHubState {
    pub fn new() -> FakeHubState {
        FakeHubState {
            owners: Vec::new(),
            next_owner: 1,
            entries: Vec::new(),
            calls: Vec::new(),
            register_status: AmmStatus::Ok,
        }
    }
}

impl Default for FakeHubState {
    fn default() -> Self {
        Self::new()
    }
}
