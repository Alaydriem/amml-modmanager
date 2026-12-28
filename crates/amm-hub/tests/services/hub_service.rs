#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use amm_hub::services::HubService;
use amml_hub::{HubRole, InstanceId};

use crate::support::{ControlsProbe, McpProbe, OneControlNode, OneToolNode};

fn service_named(id: &str) -> HubService {
    HubService::new(InstanceId::new(id), Arc::new(OneToolNode), McpProbe::gate(), McpProbe::controls_gate()).unwrap()
}

fn service() -> HubService {
    service_named("test")
}

#[test]
fn service_serves_local_tools_over_mcp() {
    let port = McpProbe::free_port();
    let mut service = service();
    service.follow(port);
    assert!(McpProbe::wait_for_hub(&service));

    let (names, text) = McpProbe::list_and_call(port, OneToolNode::TOOL);

    assert!(names.contains(&OneToolNode::TOOL.to_owned()), "{names:?}");
    assert_eq!(text, "pong");
    service.shutdown(Duration::from_secs(1));
}

#[test]
fn follow_moves_to_new_port() {
    let (first, second) = (McpProbe::free_port(), McpProbe::free_port());
    let mut service = service();
    service.follow(first);
    assert!(McpProbe::wait_for_hub(&service));

    service.follow(second);
    assert!(McpProbe::wait_for_hub(&service));

    assert_eq!(service.port(), Some(second));
    assert!(McpProbe::port_is_free(first));
    let (_, text) = McpProbe::list_and_call(second, OneToolNode::TOOL);
    assert_eq!(text, "pong");
    service.shutdown(Duration::from_secs(1));
}

#[test]
fn shutdown_frees_port_within_2s() {
    let port = McpProbe::free_port();
    let mut service = service();
    service.follow(port);
    assert!(McpProbe::wait_for_hub(&service));
    assert!(!McpProbe::port_is_free(port));

    let started = Instant::now();
    service.shutdown(Duration::from_millis(500));

    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    assert!(McpProbe::port_is_free(port));
}

#[test]
fn a_second_service_on_the_port_registers_as_member() {
    let port = McpProbe::free_port();
    let mut hub = service();
    hub.follow(port);
    assert!(McpProbe::wait_for_hub(&hub));

    let mut other = service_named("other");
    other.follow(port);

    let start = Instant::now();
    while other.role() != HubRole::Member && start.elapsed() < McpProbe::WAIT {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(other.role(), HubRole::Member);
    other.shutdown(Duration::from_secs(1));
    hub.shutdown(Duration::from_secs(1));
}

#[test]
fn the_controls_of_the_local_node_reach_a_controls_client_and_a_press_comes_back() {
    let port = McpProbe::free_port();
    let node = Arc::new(OneControlNode::new());
    let mut hub =
        HubService::new(InstanceId::new("game"), Arc::clone(&node), McpProbe::gate(), McpProbe::controls_gate())
            .unwrap();
    hub.follow(port);
    assert!(McpProbe::wait_for_hub(&hub));

    let messages = ControlsProbe::read_then_press(port, OneControlNode::MOD_ID, OneControlNode::CONTROL);

    assert_eq!(messages.catalog, [OneControlNode::CONTROL]);
    assert_eq!(messages.on, Some(true));
    assert!(messages.accepted);
    assert_eq!(node.pressed(), [OneControlNode::CONTROL]);
    hub.shutdown(Duration::from_secs(1));
}

#[test]
fn neither_secret_opens_the_path_of_the_other() {
    let port = McpProbe::free_port();
    let mut hub = service();
    hub.follow(port);
    assert!(McpProbe::wait_for_hub(&hub));

    let agent_on_controls = ControlsProbe::status(port, "/controls", McpProbe::SECRET);
    let controls_on_agent = ControlsProbe::status(port, "/mcp", McpProbe::CONTROLS_SECRET);

    assert_eq!((agent_on_controls, controls_on_agent), (403, 403));
    assert_eq!(ControlsProbe::status(port, "/controls", McpProbe::CONTROLS_SECRET), 101);
    hub.shutdown(Duration::from_secs(1));
}
