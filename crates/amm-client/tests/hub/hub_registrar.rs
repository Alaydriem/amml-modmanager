use std::sync::Arc;

use amm_abi::types::AmmStatus;
use amm_client::hub::{HubRegistrar, HubSdkError};
use amm_client::test_support::FakeHubTable;
use amml_api::testing::FakeGame;

use super::support::{BadNameTool, EchoRoute, EchoTool, HubSetup, QueryRoute};

#[test]
fn tool_spec_has_full_name_schema_and_timeouts() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();

    let registered = registrar.tool(Arc::new(EchoTool));

    assert!(registered.is_ok());
    let specs = FakeHubTable::tool_specs();
    assert_eq!(specs.len(), 1);
    assert_eq!(specs[0].name, "positions_echo");
    assert_eq!(specs[0].description, "Gives the arguments back");
    assert_eq!(specs[0].default_timeout_ms, 15_000);
    assert_eq!(specs[0].max_timeout_ms, 60_000);
    assert_eq!(specs[0].timeout_field.as_deref(), Some("timeout_ms"));
    assert!(specs[0].input_schema.is_object());
}

#[test]
fn route_spec_has_method_path_tag_and_schemas() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();

    let get = registrar.route(Arc::new(QueryRoute));
    let post = registrar.route(Arc::new(EchoRoute));

    assert!(get.is_ok() && post.is_ok());
    let specs = FakeHubTable::route_specs();
    assert_eq!(specs.len(), 2);
    assert_eq!(specs[0].path, "/all");
    assert_eq!(specs[0].tag, "positions");
    assert!(specs[0].request_schema.is_none());
    assert!(specs[0].response_schema.is_some());
    assert_eq!(specs[1].path, "/echo");
    assert_eq!(specs[1].timeout_ms, 5_000);
    assert!(specs[1].request_schema.is_some());
    assert_ne!(specs[0].operation_id, specs[1].operation_id);
}

#[test]
fn bad_tool_name_returns_error_not_panic_and_a_valid_tool_after_it_registers() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();

    let bad = registrar.tool(Arc::new(BadNameTool));
    let good = registrar.tool(Arc::new(EchoTool));

    assert!(matches!(bad, Err(HubSdkError::Name(_))));
    assert!(good.is_ok());
    assert_eq!(FakeHubTable::held(), 1);
}

#[test]
fn a_refused_registration_is_an_error_and_keeps_no_reference() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();
    let tool = Arc::new(EchoTool);
    FakeHubTable::refuse_registrations(AmmStatus::QueueFull);

    let refused = registrar.tool(Arc::clone(&tool));

    assert!(matches!(refused, Err(HubSdkError::Refused(AmmStatus::QueueFull))));
    assert_eq!(Arc::strong_count(&tool), 1);
}

#[test]
fn registrations_past_the_capacity_are_refused_without_calling_the_table() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();
    for index in 0..HubRegistrar::CAPACITY {
        let registered = registrar.route(Arc::new(QueryRoute));
        assert!(registered.is_ok(), "registration {index} must work");
    }
    let calls_before = FakeHubTable::calls().len();

    let refused = registrar.route(Arc::new(EchoRoute));

    assert!(matches!(refused, Err(HubSdkError::Full(_))));
    assert_eq!(FakeHubTable::calls().len(), calls_before);
}

#[test]
fn close_releases_registration_reference() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();
    let tool = Arc::new(EchoTool);
    let route = Arc::new(QueryRoute);
    let _ = registrar.tool(Arc::clone(&tool));
    let _ = registrar.route(Arc::clone(&route));
    assert_eq!(Arc::strong_count(&tool), 3);

    registrar.close();

    assert_eq!(Arc::strong_count(&tool), 1);
    assert_eq!(Arc::strong_count(&route), 1);
    assert_eq!(FakeHubTable::held(), 0);
}

#[test]
fn forget_drops_the_references_without_calling_the_table() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();
    let tool = Arc::new(EchoTool);
    let _ = registrar.tool(Arc::clone(&tool));
    let calls_before = FakeHubTable::calls().len();

    registrar.forget();

    assert_eq!(FakeHubTable::calls().len(), calls_before);
    assert_eq!(Arc::strong_count(&tool), 2);
    FakeHubTable::host_close();
    assert_eq!(Arc::strong_count(&tool), 1);
}

#[test]
fn open_without_the_hub_table_is_an_error() {
    let game = FakeGame::new();

    let opened = HubRegistrar::open(&game.ctx().registry(), "positions");

    assert!(matches!(opened, Err(HubSdkError::TableMissing)));
}
