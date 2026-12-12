use std::sync::Arc;

use amm_abi::types::AmmStatus;
use amm_client::test_support::FakeHubTable;
use amml_hub_protocol::{BodyEncoding, Problem, RouteReply, ToolContent, ToolReply};

use super::support::{
    EchoRoute, EchoTool, FailRoute, FailTool, HubSetup, ImageTool, PanicTool, QueryRoute, RouteRequestText,
};

#[test]
fn tool_call_returns_json_reply() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();
    let _ = registrar.tool(Arc::new(EchoTool));

    let (status, bytes) = FakeHubTable::call_tool("positions_echo", r#"{"x":1}"#);

    assert_eq!(status, AmmStatus::Ok);
    let Ok(reply) = serde_json::from_slice::<ToolReply>(&bytes) else { panic!("not a tool reply") };
    assert!(!reply.is_error);
    assert_eq!(reply.content, vec![ToolContent::Text { text: r#"{"x":1}"#.to_owned() }]);
}

#[test]
fn a_finished_call_leaves_the_strong_count_as_it_was() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();
    let tool = Arc::new(EchoTool);
    let _ = registrar.tool(Arc::clone(&tool));
    let before = Arc::strong_count(&tool);

    let _ = FakeHubTable::call_tool("positions_echo", "{}");

    assert_eq!(Arc::strong_count(&tool), before);
}

#[test]
fn bad_tool_arguments_become_an_is_error_reply() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();
    let _ = registrar.tool(Arc::new(EchoTool));

    let (status, bytes) = FakeHubTable::call_tool("positions_echo", "not json");

    assert_eq!(status, AmmStatus::Ok);
    let Ok(reply) = serde_json::from_slice::<ToolReply>(&bytes) else { panic!("not a tool reply") };
    assert!(reply.is_error);
}

#[test]
fn image_reply_becomes_mcp_image_content() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();
    let _ = registrar.tool(Arc::new(ImageTool));

    let (status, bytes) = FakeHubTable::call_tool("positions_shot", "{}");

    assert_eq!(status, AmmStatus::Ok);
    let Ok(reply) = serde_json::from_slice::<ToolReply>(&bytes) else { panic!("not a tool reply") };
    assert!(!reply.is_error);
    assert_eq!(
        reply.content,
        vec![
            ToolContent::Text { text: "a picture".to_owned() },
            ToolContent::Image { data: "AQIDBAU=".to_owned(), mime_type: "image/png".to_owned() },
        ]
    );
}

#[test]
fn tool_error_becomes_is_error_reply() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();
    let _ = registrar.tool(Arc::new(FailTool));

    let (status, bytes) = FakeHubTable::call_tool("positions_fail", "{}");

    assert_eq!(status, AmmStatus::Ok);
    let Ok(reply) = serde_json::from_slice::<ToolReply>(&bytes) else { panic!("not a tool reply") };
    assert!(reply.is_error);
    let [ToolContent::Text { text }] = reply.content.as_slice() else { panic!("one text content expected") };
    assert!(text.contains("no such player"));
}

#[test]
fn route_get_gets_the_query_and_answers_json() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();
    let _ = registrar.route(Arc::new(QueryRoute));

    let (status, bytes) = FakeHubTable::call_route("GET /all", &RouteRequestText::of("GET", "/all", "a=1", ""));

    assert_eq!(status, AmmStatus::Ok);
    let Ok(reply) = serde_json::from_slice::<RouteReply>(&bytes) else { panic!("not a route reply") };
    assert_eq!(reply.status, 200);
    assert_eq!(reply.content_type, "application/json");
    assert_eq!(reply.body_encoding, BodyEncoding::Utf8);
    assert_eq!(reply.body, r#"{"query":"a=1"}"#);
}

#[test]
fn route_post_gets_the_decoded_body() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();
    let _ = registrar.route(Arc::new(EchoRoute));
    let request = serde_json::json!({
        "method": "POST",
        "path": "/echo",
        "query": "",
        "headers": [],
        "body": "eyJ5IjoyfQ==",
        "body_encoding": "base64",
    })
    .to_string();

    let (status, bytes) = FakeHubTable::call_route("POST /echo", &request);

    assert_eq!(status, AmmStatus::Ok);
    let Ok(reply) = serde_json::from_slice::<RouteReply>(&bytes) else { panic!("not a route reply") };
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, r#"{"y":2}"#);
}

#[test]
fn route_bad_body_becomes_a_400_problem() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();
    let _ = registrar.route(Arc::new(EchoRoute));

    let (status, bytes) = FakeHubTable::call_route("POST /echo", &RouteRequestText::of("POST", "/echo", "", "{broken"));

    assert_eq!(status, AmmStatus::Ok);
    let Ok(reply) = serde_json::from_slice::<RouteReply>(&bytes) else { panic!("not a route reply") };
    assert_eq!(reply.status, 400);
    assert_eq!(reply.content_type, "application/problem+json");
}

#[test]
fn route_error_becomes_problem_details() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();
    let _ = registrar.route(Arc::new(FailRoute));

    let (status, bytes) = FakeHubTable::call_route("GET /fail", &RouteRequestText::of("GET", "/fail", "", ""));

    assert_eq!(status, AmmStatus::Ok);
    let Ok(reply) = serde_json::from_slice::<RouteReply>(&bytes) else { panic!("not a route reply") };
    assert_eq!(reply.status, 409);
    assert_eq!(reply.content_type, "application/problem+json");
    let Ok(problem) = serde_json::from_str::<Problem>(&reply.body) else { panic!("not a problem") };
    assert_eq!(problem.status, 409);
    assert_eq!(problem.detail, "already running");
}

#[test]
fn panic_in_handler_returns_panic_status_and_no_unwind() {
    let setup = HubSetup::new();
    let registrar = setup.registrar();
    let _ = registrar.tool(Arc::new(PanicTool));
    let _ = registrar.tool(Arc::new(EchoTool));

    let (status, bytes) = FakeHubTable::call_tool("positions_boom", "{}");
    let (after, _) = FakeHubTable::call_tool("positions_echo", "{}");

    assert_eq!(status, AmmStatus::Panic);
    let Ok(reply) = serde_json::from_slice::<ToolReply>(&bytes) else { panic!("not a tool reply") };
    assert!(reply.is_error);
    assert_eq!(after, AmmStatus::Ok);
}
