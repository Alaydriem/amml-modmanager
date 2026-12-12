use amm_core::config::Budgets;
use amm_core::errors::HubError;
use amm_core::services::HubCatalog;
use amm_core::structs::hub::HubKind;
use amml_hub_protocol::{RouteMethod, RouteSpec, ToolSpec};

fn tool(name: &str) -> ToolSpec {
    ToolSpec {
        name: name.to_string(),
        description: String::new(),
        input_schema: serde_json::json!({}),
        default_timeout_ms: 1000,
        max_timeout_ms: 2000,
        timeout_field: None,
    }
}

fn route(path: &str) -> RouteSpec {
    RouteSpec {
        method: RouteMethod::Get,
        path: path.to_string(),
        tag: String::new(),
        operation_id: String::new(),
        summary: String::new(),
        timeout_ms: 1000,
        request_schema: None,
        response_schema: None,
    }
}

fn catalog() -> HubCatalog {
    HubCatalog::new(&Budgets::default())
}

#[test]
fn open_twice_for_one_module_is_taken() {
    let mut hub = catalog();
    hub.open("alpha").unwrap();
    assert_eq!(hub.open("alpha"), Err(HubError::ModuleTaken("alpha".to_string())));
}

#[test]
fn reopen_after_close_works() {
    let mut hub = catalog();
    let owner = hub.open("alpha").unwrap();
    hub.close(owner);
    assert!(hub.open("alpha").is_ok());
}

#[test]
fn bad_tool_name_is_refused() {
    let mut hub = catalog();
    let owner = hub.open("alpha").unwrap();
    assert!(matches!(hub.add_tool(owner, tool("bad name")), Err(HubError::BadName(_))));
    assert!(matches!(hub.add_tool(owner, tool("")), Err(HubError::BadName(_))));
    assert!(matches!(hub.add_route(owner, route("no-slash")), Err(HubError::BadName(_))));
    assert!(matches!(hub.add_route(owner, route("/a/../b")), Err(HubError::BadName(_))));
    assert!(hub.add_tool(owner, tool("good")).is_ok());
}

#[test]
fn bad_module_name_is_refused() {
    let mut hub = catalog();
    assert!(matches!(hub.open("bad module"), Err(HubError::BadName(_))));
    assert!(matches!(hub.open(""), Err(HubError::BadName(_))));
}

#[test]
fn duplicate_tool_is_refused() {
    let mut hub = catalog();
    let owner = hub.open("alpha").unwrap();
    hub.add_tool(owner, tool("one")).unwrap();
    assert_eq!(hub.add_tool(owner, tool("one")), Err(HubError::Duplicate("alpha_one".to_string())));
    hub.add_route(owner, route("/x")).unwrap();
    assert!(matches!(hub.add_route(owner, route("/x")), Err(HubError::Duplicate(_))));
}

#[test]
fn a_full_tool_name_is_unique_across_modules() {
    let mut hub = catalog();
    let long_module = hub.open("a_b").unwrap();
    let short_module = hub.open("a").unwrap();
    hub.add_tool(long_module, tool("c")).unwrap();

    assert_eq!(hub.add_tool(short_module, tool("b_c")), Err(HubError::Duplicate("a_b_c".to_string())));
    assert_eq!(hub.snapshot().mods.iter().map(|module| module.tools.len()).sum::<usize>(), 1);
    hub.close(long_module);
    assert!(hub.add_tool(short_module, tool("b_c")).is_ok(), "the name is free once its owner closes");
}

#[test]
fn unknown_owner_is_refused() {
    let mut hub = catalog();
    let owner = hub.open("alpha").unwrap();
    hub.close(owner);
    assert_eq!(hub.add_tool(owner, tool("one")), Err(HubError::UnknownOwner));
    assert_eq!(hub.add_route(owner, route("/x")), Err(HubError::UnknownOwner));
    assert!(hub.close(owner).is_empty());
}

#[test]
fn tools_past_hub_tools_per_mod_are_full() {
    let mut hub = HubCatalog::new(&Budgets { hub_tools_per_mod: 2, ..Budgets::default() });
    let owner = hub.open("alpha").unwrap();
    hub.add_tool(owner, tool("a")).unwrap();
    hub.add_tool(owner, tool("b")).unwrap();
    assert_eq!(hub.add_tool(owner, tool("c")), Err(HubError::Full));
    assert!(hub.find("alpha", "alpha_c", HubKind::Tool).is_none());
}

#[test]
fn routes_past_hub_routes_per_mod_are_full() {
    let mut hub = HubCatalog::new(&Budgets { hub_routes_per_mod: 1, ..Budgets::default() });
    let owner = hub.open("alpha").unwrap();
    hub.add_route(owner, route("/a")).unwrap();
    assert_eq!(hub.add_route(owner, route("/b")), Err(HubError::Full));
    assert!(hub.add_tool(owner, tool("a")).is_ok());
}

#[test]
fn mods_past_hub_mods_are_full() {
    let mut hub = HubCatalog::new(&Budgets { hub_mods: 2, ..Budgets::default() });
    hub.open("a").unwrap();
    let second = hub.open("b").unwrap();
    assert_eq!(hub.open("c"), Err(HubError::Full));
    hub.close(second);
    assert!(hub.open("c").is_ok());
}

#[test]
fn close_returns_all_callback_ids_and_removes_entries() {
    let mut hub = catalog();
    let owner = hub.open("alpha").unwrap();
    let other = hub.open("beta").unwrap();
    let first = hub.add_tool(owner, tool("one")).unwrap();
    let second = hub.add_route(owner, route("/x")).unwrap();
    let kept = hub.add_tool(other, tool("one")).unwrap();

    let mut closed = hub.close(owner);
    closed.sort_by_key(|id| id.0);

    assert_eq!(closed, vec![first, second]);
    assert!(hub.find("alpha", "alpha_one", HubKind::Tool).is_none());
    assert!(hub.find("alpha", "GET /x", HubKind::Route).is_none());
    assert_eq!(hub.find("beta", "beta_one", HubKind::Tool).map(|(id, _)| id), Some(kept));
    assert_eq!(hub.snapshot().mods.len(), 1);
}

#[test]
fn find_returns_the_entry_by_kind() {
    let mut hub = catalog();
    let owner = hub.open("alpha").unwrap();
    let id = hub.add_tool(owner, tool("one")).unwrap();
    let (found, entry) = hub.find("alpha", "alpha_one", HubKind::Tool).unwrap();
    assert_eq!(found, id);
    assert_eq!(entry.tool.as_ref().map(|spec| spec.name.as_str()), Some("alpha_one"));
    assert!(hub.find("alpha", "alpha_one", HubKind::Route).is_none());
}

#[test]
fn version_changes_on_add_and_close_only() {
    let mut hub = catalog();
    let start = hub.version();
    let owner = hub.open("alpha").unwrap();
    assert_eq!(hub.version(), start);

    hub.add_tool(owner, tool("one")).unwrap();
    let after_add = hub.version();
    assert_ne!(after_add, start);

    assert!(hub.add_tool(owner, tool("one")).is_err());
    assert!(hub.add_tool(owner, tool("bad name")).is_err());
    assert_eq!(hub.version(), after_add);
    assert!(hub.find("alpha", "alpha_one", HubKind::Tool).is_some());
    assert_eq!(hub.version(), after_add);

    hub.close(owner);
    assert_ne!(hub.version(), after_add);
}

#[test]
fn snapshot_lists_full_names() {
    let mut hub = catalog();
    let owner = hub.open("alpha").unwrap();
    hub.open("empty").unwrap();
    hub.add_tool(owner, tool("one")).unwrap();
    hub.add_route(owner, route("/x")).unwrap();

    let snapshot = hub.snapshot();

    assert_eq!(snapshot.mods.len(), 1);
    assert_eq!(snapshot.mods[0].module, "alpha");
    assert_eq!(snapshot.mods[0].tools[0].name, "alpha_one");
    assert_eq!(snapshot.mods[0].routes[0].path, "/x");
}
