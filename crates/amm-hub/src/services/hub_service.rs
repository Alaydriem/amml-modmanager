use std::sync::Arc;
use std::time::Duration;

use amml_hub::{HubConfig, HubGate, HubNode, HubRole, HubServer, InstanceId, LocalNode, ServeFn};
use tokio::runtime::{Builder, Runtime};

use super::shared_local::SharedLocal;
use crate::errors::HubServiceError;

/// The hub node of this process with the tokio runtime it runs on (two workers, thread name `amm-hub`). The node
/// serves the local catalog over MCP when it holds the hub port, and registers with the hub that does when it does
/// not. The service owns the runtime, as `IoThread` owns its thread. Methods block, so call them off the runtime.
pub struct HubService {
    runtime: Runtime,
    id: InstanceId,
    local: Arc<SharedLocal>,
    gate: Arc<HubGate>,
    controls: Arc<HubGate>,
    node: Option<HubNode>,
}

impl HubService {
    /// The longest the node of the service takes to stop, before its task is aborted.
    pub const NODE_STOP: Duration = Duration::from_millis(1500);
    const WORKERS: usize = 2;

    /// Builds the runtime. No node runs until `follow` names a port. Agent requests to the hub of this node pass `gate`,
    /// and clients of its `/controls` pass `controls`.
    pub fn new<L: LocalNode>(
        id: InstanceId,
        local: Arc<L>,
        gate: Arc<HubGate>,
        controls: Arc<HubGate>,
    ) -> Result<HubService, HubServiceError> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(Self::WORKERS)
            .thread_name("amm-hub")
            .enable_time()
            .enable_io()
            .build()?;
        Ok(Self { runtime, id, local: Arc::new(SharedLocal::new(local)), gate, controls, node: None })
    }

    /// Starts the node on `port`, or moves it there when it runs on another port. The same port again does nothing.
    pub fn follow(&mut self, port: u16) {
        if self.node.as_ref().is_some_and(|node| node.port() == port) {
            return;
        }
        if let Some(old) = self.node.take() {
            old.stop_within(Self::NODE_STOP);
        }
        let config = HubConfig::new(port);
        let node = HubNode::start_with(
            self.runtime.handle(),
            config,
            Arc::clone(&self.local),
            self.id.clone(),
            Self::serve(config, Arc::clone(&self.gate), Arc::clone(&self.controls)),
        );
        self.node = Some(node);
    }

    pub fn role(&self) -> HubRole {
        self.node.as_ref().map_or(HubRole::Off, HubNode::role)
    }

    /// The port the node is on, or `None` before `follow`.
    pub fn port(&self) -> Option<u16> {
        self.node.as_ref().map(HubNode::port)
    }

    /// Stops the node (up to `NODE_STOP`), then the runtime, waiting up to `timeout` for its tasks. The hub port is
    /// free when this returns, unless a task did not end in time.
    pub fn shutdown(mut self, timeout: Duration) {
        if let Some(node) = self.node.take() {
            node.stop_within(Self::NODE_STOP);
        }
        self.runtime.shutdown_timeout(timeout);
    }

    // The full server of the hub port, which logs once each time this node starts serving.
    fn serve(config: HubConfig, gate: Arc<HubGate>, controls: Arc<HubGate>) -> ServeFn {
        let full = HubServer::serve_fn_with_controls(config, gate, controls);
        ServeFn::new(move |listener, forwarder, cancel| {
            let url = listener.local_addr().map(|address| format!("http://{address}{}", HubServer::MCP_PATH));
            let handle = full.start(listener, forwarder, cancel)?;
            curia::info!("hub serving", { url: url.unwrap_or_default() });
            Ok(handle)
        })
    }
}
