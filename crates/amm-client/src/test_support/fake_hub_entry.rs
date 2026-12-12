use std::ffi::c_void;

use amm_abi::types::{AmmHubCallback, AmmHubRetain};

/// One tool or route the fake hub holds: the spec text and the handler the SDK gave, as the host keeps them.
#[derive(Clone)]
pub struct FakeHubEntry {
    pub owner: u64,
    pub module: String,
    // The full tool name, or `METHOD /path` for a route
    pub key: String,
    pub is_route: bool,
    pub spec_json: String,
    pub callback: AmmHubCallback,
    pub user_data: usize,
    pub retain: AmmHubRetain,
    pub release: AmmHubRetain,
}

impl FakeHubEntry {
    pub fn data(&self) -> *const c_void {
        self.user_data as *const c_void
    }
}
