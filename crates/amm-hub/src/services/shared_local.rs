use std::sync::Arc;

use amml_hub::LocalNode;
use amml_hub_protocol::{CallReply, CallRequest, ControlState, NodeCatalog};

/// The local node of a `HubService` behind one pointer, so the service can start a node again on a new port with the
/// same local node.
pub(crate) struct SharedLocal {
    inner: Arc<dyn LocalNode>,
}

impl SharedLocal {
    pub(crate) fn new(inner: Arc<dyn LocalNode>) -> Self {
        Self { inner }
    }
}

impl LocalNode for SharedLocal {
    fn catalog(&self) -> NodeCatalog {
        self.inner.catalog()
    }

    fn catalog_version(&self) -> u64 {
        self.inner.catalog_version()
    }

    fn control_states(&self) -> Vec<ControlState> {
        self.inner.control_states()
    }

    fn control_version(&self) -> u64 {
        self.inner.control_version()
    }

    fn call(&self, request: CallRequest) -> CallReply {
        self.inner.call(request)
    }
}
