use super::{CallbackId, HubEntry, OwnerId};

/// The entries of one open module, in registration order.
#[derive(Debug)]
pub(crate) struct HubModule {
    pub owner: OwnerId,
    pub module: String,
    pub entries: Vec<(CallbackId, HubEntry)>,
}
