use amm_abi::types::AmmStatus;
use amm_client::test_support::FakeHubTable;
use amml_hub_protocol::{RouteReply, ToolContent, ToolReply};

use crate::support::ProbeRig;

const PING_REQUEST: &str =
    r#"{"method":"GET","path":"/ping","query":"","headers":[],"body":"","body_encoding":"utf8"}"#;
const REGISTERED: &str = "info probe hub registered tool=probe_echo route=/mods/probe/ping";

#[test]
fn probe_registers_echo_and_ping_when_the_hub_table_is_ready() {
    let rig = ProbeRig::new();
    rig.start();
    rig.mods_loaded();
    assert_eq!(FakeHubTable::held(), 0);

    rig.hub_ready();

    let tools = FakeHubTable::tool_specs();
    let routes = FakeHubTable::route_specs();
    assert_eq!(tools.iter().map(|tool| tool.name.as_str()).collect::<Vec<_>>(), ["probe_echo"]);
    assert_eq!(routes.iter().map(|route| route.path.as_str()).collect::<Vec<_>>(), ["/ping"]);
    assert_eq!(routes[0].tag, "probe");
    assert!(rig.logged(REGISTERED), "{:?}", rig.fake.logs());

    let (status, bytes) = FakeHubTable::call_tool("probe_echo", r#"{"text":"hi"}"#);
    assert_eq!(status, AmmStatus::Ok);
    let reply: ToolReply = serde_json::from_slice(&bytes).unwrap();
    assert!(!reply.is_error);
    assert_eq!(reply.content, vec![ToolContent::Text { text: r#"{"text":"hi"}"#.to_owned() }]);

    let (status, bytes) = FakeHubTable::call_route("GET /ping", PING_REQUEST);
    assert_eq!(status, AmmStatus::Ok);
    let reply: RouteReply = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, r#"{"pong":true}"#);
}

#[test]
fn probe_registers_nothing_for_the_manager_tables() {
    let rig = ProbeRig::new();
    rig.start();

    rig.mods_loaded();

    assert_eq!(FakeHubTable::held(), 0);
    assert!(!rig.logged(REGISTERED));
}

#[test]
fn probe_registers_once_when_the_hub_table_is_ready_twice() {
    let rig = ProbeRig::new();
    rig.start();
    rig.hub_ready();

    rig.hub_ready_again();

    assert_eq!(FakeHubTable::held(), 2);
    assert_eq!(FakeHubTable::calls().iter().filter(|call| **call == "open").count(), 1);
}

#[test]
fn probe_registers_logs_a_refusal_and_leaves_nothing_in_the_hub() {
    let rig = ProbeRig::new();
    rig.start();
    FakeHubTable::refuse_registrations(AmmStatus::Busy);

    rig.hub_ready();

    assert_eq!(FakeHubTable::held(), 0);
    assert!(rig.logged("warn probe hub refused error=the hub refused with Busy"), "{:?}", rig.fake.logs());
    assert!(!rig.logged(REGISTERED));
}

#[test]
fn probe_registers_are_closed_at_disable() {
    let rig = ProbeRig::new();
    rig.start();
    rig.hub_ready();
    assert_eq!(FakeHubTable::held(), 2);

    rig.fake.disable::<amml_managerprobe::ProbeMod>();

    assert_eq!(FakeHubTable::held(), 0);
    assert!(FakeHubTable::calls().contains(&"close"));
}

#[test]
fn probe_registers_are_forgotten_when_the_hub_table_is_gone() {
    let rig = ProbeRig::new();
    rig.start();
    rig.hub_ready();

    rig.hub_gone();
    rig.fake.disable::<amml_managerprobe::ProbeMod>();

    assert!(!FakeHubTable::calls().contains(&"close"), "{:?}", FakeHubTable::calls());
}

#[test]
fn probe_registers_when_the_hub_table_exists_before_enable() {
    let rig = ProbeRig::new();
    rig.start_after_hub();
    rig.mods_loaded();
    assert_eq!(FakeHubTable::held(), 0);

    rig.tick();
    rig.tick();

    let tools = FakeHubTable::tool_specs();
    let routes = FakeHubTable::route_specs();
    assert_eq!(tools.iter().map(|tool| tool.name.as_str()).collect::<Vec<_>>(), ["probe_echo"]);
    assert_eq!(routes.iter().map(|route| route.path.as_str()).collect::<Vec<_>>(), ["/ping"]);
    assert!(rig.logged(REGISTERED), "{:?}", rig.fake.logs());
}

#[test]
fn probe_registers_once_when_the_table_exists_and_is_ready_too() {
    let rig = ProbeRig::new();
    rig.start_after_hub();
    rig.mods_loaded();
    rig.tick();
    rig.tick();

    rig.hub_ready_again();
    rig.tick();

    assert_eq!(FakeHubTable::held(), 2);
    assert_eq!(FakeHubTable::calls().iter().filter(|call| **call == "open").count(), 1);
}
