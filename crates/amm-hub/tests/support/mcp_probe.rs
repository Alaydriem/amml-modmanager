#![allow(clippy::unwrap_used)]

use std::net::{Ipv4Addr, TcpListener};
use std::sync::Arc;
use std::time::{Duration, Instant};

use amm_hub::services::HubService;
use amml_hub::{GateEntry, HubGate, HubRole};
use keyring_core::CredentialStore;
use keyring_core::api::CredentialStoreApi;
use keyring_core::mock::Store;
use rmcp::ServiceExt;
use rmcp::model::CallToolRequestParams;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use tokio::runtime::Runtime;

// An MCP client and the port helpers of the service tests.
pub struct McpProbe;

impl McpProbe {
    pub const WAIT: Duration = Duration::from_secs(10);
    pub const SECRET: &'static str = "test-secret";
    // the secret of `/controls`, which is not the agent secret
    pub const CONTROLS_SECRET: &'static str = "test-controls-secret";

    // a gate over a mock keyring store whose entry is switched on with `SECRET`
    pub fn gate() -> Arc<HubGate> {
        let store = Self::store(GateEntry::USER, Self::SECRET);
        HubGate::new_shared(store, Duration::ZERO)
    }

    // the same for the `/controls` entry
    pub fn controls_gate() -> Arc<HubGate> {
        Arc::new(HubGate::controls(Self::store(GateEntry::CONTROLS_USER, Self::CONTROLS_SECRET), Duration::ZERO))
    }

    fn store(user: &str, secret: &str) -> Arc<CredentialStore> {
        let store = Store::new().unwrap();
        let entry = store.build(GateEntry::SERVICE, user, None).unwrap();
        entry.set_password(&format!(r#"{{"enabled": true, "secret": "{}"}}"#, secret)).unwrap();
        store
    }

    // a loopback port that was free a moment ago
    pub fn free_port() -> u16 {
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port()
    }

    pub fn port_is_free(port: u16) -> bool {
        TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok()
    }

    // true once the service holds the hub port
    pub fn wait_for_hub(service: &HubService) -> bool {
        let start = Instant::now();
        while start.elapsed() < Self::WAIT {
            if service.role() == HubRole::Hub {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    // the tool names the hub on `port` lists, and the text of one call of `tool`
    pub fn list_and_call(port: u16, tool: &'static str) -> (Vec<String>, String) {
        let runtime = Runtime::new().unwrap();
        runtime.block_on(async {
            let uri = format!("http://127.0.0.1:{port}/mcp");
            let transport = StreamableHttpClientTransport::from_config(
                StreamableHttpClientTransportConfig::with_uri(uri).auth_header(Self::SECRET),
            );
            let client = ().serve(transport).await.unwrap();
            let names = client.list_all_tools().await.unwrap().into_iter().map(|tool| tool.name.to_string()).collect();
            let result = client.call_tool(CallToolRequestParams::new(tool)).await.unwrap();
            let text =
                result.content.iter().filter_map(|block| block.as_text()).map(|text| text.text.clone()).collect();
            let _ = client.cancel().await;
            (names, text)
        })
    }
}
