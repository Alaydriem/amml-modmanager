/// The owner of a hub registration, returned by `AmmHubTable::open`. It names one module's tools and routes until
/// `close`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AmmHubOwner(pub u64);
