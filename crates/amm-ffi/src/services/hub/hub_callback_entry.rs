use amm_abi::types::{AmmHubCallback, AmmHubRetain};

/// The handler a mod registered for one tool or route. `user_data` is the mod's pointer kept as a number, so the
/// entry is plain data; the registration holds one reference on it, which `release` gives back.
#[derive(Debug, Clone, Copy)]
pub struct HubCallbackEntry {
    pub callback: AmmHubCallback,
    pub user_data: usize,
    pub retain: AmmHubRetain,
    pub release: AmmHubRetain,
}
