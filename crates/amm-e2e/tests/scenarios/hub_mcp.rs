use std::net::{Ipv4Addr, TcpListener};
use std::sync::Arc;
use std::time::{Duration, Instant};

use amm_client::hub::HubRegistrar;
use amm_ffi::services::HubInvoker;
use amm_hub::services::HubService;
use amml_hub::{GateEntry, HubGate, HubRole, InstanceId};
use keyring_core::CredentialStore;
use keyring_core::api::CredentialStoreApi;
use keyring_core::mock::Store;
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde_json::json;
use tokio::runtime::Runtime;

use crate::support::{EchoTool, HostFixture};

const WAIT: Duration = Duration::from_secs(10);
const REFRESH: Duration = Duration::from_secs(5);

struct Chain;

impl Chain {
    fn free_port() -> u16 {
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .and_then(|listener| listener.local_addr())
            .map(|address| address.port())
            .unwrap_or_else(|error| panic!("no free port: {error}"))
    }

    const SECRET: &'static str = "e2e-secret";

    // a gate over a mock keyring store whose entry is switched on with `SECRET`
    fn gate() -> Arc<HubGate> {
        let store = Store::new().unwrap_or_else(|error| panic!("mock store: {error}"));
        let entry = store
            .build(GateEntry::SERVICE, GateEntry::USER, None)
            .unwrap_or_else(|error| panic!("gate entry: {error}"));
        entry
            .set_password(&format!(r#"{{"enabled": true, "secret": "{}"}}"#, Self::SECRET))
            .unwrap_or_else(|error| panic!("write entry: {error}"));
        let store: Arc<CredentialStore> = store;
        HubGate::new_shared(store, Duration::ZERO)
    }

    fn text(result: &CallToolResult) -> String {
        result.content.iter().filter_map(|block| block.as_text()).map(|text| text.text.clone()).collect()
    }
}

#[test]
fn registered_tool_reaches_an_mcp_client_and_leaves_with_its_registrar() {
    let fixture = HostFixture::new();
    let registry = fixture.loader().ctx().registry();
    let registrar = HubRegistrar::open(&registry, "e2e").unwrap_or_else(|error| panic!("open the hub: {error:?}"));
    registrar.tool(Arc::new(EchoTool)).unwrap_or_else(|error| panic!("register: {error:?}"));
    let port = Chain::free_port();
    let mut service =
        HubService::new(InstanceId::new("e2e-instance"), HubInvoker::new_shared(), Chain::gate(), Chain::gate())
            .unwrap_or_else(|error| panic!("hub service: {error}"));
    service.follow(port);
    let started = Instant::now();
    while service.role() != HubRole::Hub && started.elapsed() < WAIT {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(service.role(), HubRole::Hub);

    let runtime = Runtime::new().unwrap_or_else(|error| panic!("client runtime: {error}"));
    runtime.block_on(async {
        let uri = format!("http://127.0.0.1:{port}/mcp");
        let transport = StreamableHttpClientTransport::from_config(
            StreamableHttpClientTransportConfig::with_uri(uri).auth_header(Chain::SECRET),
        );
        let client = ().serve(transport).await.unwrap_or_else(|error| panic!("connect: {error}"));

        let tools = client.list_all_tools().await.unwrap_or_else(|error| panic!("list: {error}"));
        let echo =
            tools.iter().find(|tool| tool.name == "e2e_echo").unwrap_or_else(|| panic!("no e2e_echo: {tools:?}"));
        assert!(echo.input_schema.get("properties").and_then(|props| props.get("instance")).is_some());
        assert!(tools.iter().any(|tool| tool.name == "list_instances"));

        let instances = client
            .call_tool(CallToolRequestParams::new("list_instances"))
            .await
            .unwrap_or_else(|error| panic!("list_instances: {error}"));
        assert!(Chain::text(&instances).contains("e2e-instance"), "{instances:?}");

        let args = json!({ "text": "hi" });
        let params =
            CallToolRequestParams::new("e2e_echo").with_arguments(args.as_object().cloned().unwrap_or_default());
        let reply = client.call_tool(params).await.unwrap_or_else(|error| panic!("call: {error}"));
        assert!(!reply.is_error.unwrap_or(false), "{reply:?}");
        assert!(Chain::text(&reply).contains("hi"), "{reply:?}");

        registrar.close();
        let closed = Instant::now();
        loop {
            let names: Vec<String> = client
                .list_all_tools()
                .await
                .unwrap_or_else(|error| panic!("list: {error}"))
                .into_iter()
                .map(|tool| tool.name.to_string())
                .collect();
            if !names.iter().any(|name| name == "e2e_echo") {
                break;
            }
            assert!(closed.elapsed() < REFRESH, "e2e_echo still listed after {:?}", closed.elapsed());
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let _ = client.cancel().await;
    });
    service.shutdown(Duration::from_secs(1));
}

#[test]
fn hub_mcp_refuses_without_bearer() {
    let fixture = HostFixture::new();
    let registry = fixture.loader().ctx().registry();
    let registrar = HubRegistrar::open(&registry, "e2e").unwrap_or_else(|error| panic!("open the hub: {error:?}"));
    registrar.tool(Arc::new(EchoTool)).unwrap_or_else(|error| panic!("register: {error:?}"));
    let port = Chain::free_port();
    let mut service =
        HubService::new(InstanceId::new("e2e-instance"), HubInvoker::new_shared(), Chain::gate(), Chain::gate())
            .unwrap_or_else(|error| panic!("hub service: {error}"));
    service.follow(port);
    let started = Instant::now();
    while service.role() != HubRole::Hub && started.elapsed() < WAIT {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(service.role(), HubRole::Hub);

    let runtime = Runtime::new().unwrap_or_else(|error| panic!("client runtime: {error}"));
    runtime.block_on(async {
        let uri = format!("http://127.0.0.1:{port}/mcp");
        let transport = StreamableHttpClientTransport::from_config(StreamableHttpClientTransportConfig::with_uri(uri));
        assert!(().serve(transport).await.is_err(), "the hub served a client without the bearer");
    });
    service.shutdown(Duration::from_secs(1));
}
