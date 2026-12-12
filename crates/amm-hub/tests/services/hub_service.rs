#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use amm_hub::services::HubService;
use amml_hub::{HubRole, InstanceId};

use crate::support::{McpProbe, OneToolNode};

fn service() -> HubService {
    HubService::new(InstanceId::new("test"), Arc::new(OneToolNode), McpProbe::gate()).unwrap()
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

    let mut other = HubService::new(InstanceId::new("other"), Arc::new(OneToolNode), McpProbe::gate()).unwrap();
    other.follow(port);

    let start = Instant::now();
    while other.role() != HubRole::Member && start.elapsed() < McpProbe::WAIT {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(other.role(), HubRole::Member);
    other.shutdown(Duration::from_secs(1));
    hub.shutdown(Duration::from_secs(1));
}
