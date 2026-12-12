use std::sync::Arc;
use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::Duration;

use amm_client::hub::HubRegistrar;
use amm_ffi::services::HubInvoker;
use amml_hub_protocol::{
    BodyEncoding, CallBody, CallFailure, CallReply, CallRequest, RouteMethod, RouteReply, RouteRequest, ToolContent,
};
use serde_json::{Value, json};

use crate::support::{EchoRoute, EchoTool, GateTool, HostFixture, PanicTool};

const MODULE: &str = "probe";
const WAIT: Duration = Duration::from_secs(10);

struct Calls;

impl Calls {
    fn open(fixture: &HostFixture) -> HubRegistrar {
        let registry = fixture.loader().ctx().registry();
        HubRegistrar::open(&registry, MODULE).unwrap_or_else(|error| panic!("open the hub: {error:?}"))
    }

    fn tool(name: &str, args: Value) -> CallRequest {
        CallRequest { module: MODULE.to_owned(), name: name.to_owned(), body: CallBody::Tool(args), deadline_ms: 5_000 }
    }

    fn route(path: &str, body: &str) -> CallRequest {
        let route = RouteRequest {
            method: RouteMethod::Post,
            path: path.to_owned(),
            query: String::new(),
            headers: Vec::new(),
            body: body.to_owned(),
            body_encoding: BodyEncoding::Utf8,
        };
        CallRequest {
            module: MODULE.to_owned(),
            name: path.to_owned(),
            body: CallBody::Route(route),
            deadline_ms: 5_000,
        }
    }

    fn text(reply: &CallReply) -> String {
        match reply {
            CallReply::Tool(tool) => match tool.content.first() {
                Some(ToolContent::Text { text }) => text.clone(),
                other => panic!("no text content: {other:?}"),
            },
            other => panic!("not a tool reply: {other:?}"),
        }
    }
}

#[test]
fn tool_round_trip() {
    let fixture = HostFixture::new();
    let registrar = Calls::open(&fixture);
    registrar.tool(Arc::new(EchoTool)).unwrap_or_else(|error| panic!("register: {error:?}"));
    let invoker = HubInvoker::new_shared();

    let reply = invoker.call(Calls::tool("probe_echo", json!({ "word": "hello" })));

    let CallReply::Tool(tool) = &reply else { panic!("not a tool reply: {reply:?}") };
    assert!(!tool.is_error);
    let echoed: Value = serde_json::from_str(&Calls::text(&reply)).unwrap_or_default();
    assert_eq!(echoed, json!({ "word": "hello" }));
    registrar.close();
}

#[test]
fn route_round_trip() {
    let fixture = HostFixture::new();
    let registrar = Calls::open(&fixture);
    registrar.route(Arc::new(EchoRoute)).unwrap_or_else(|error| panic!("register: {error:?}"));
    let invoker = HubInvoker::new_shared();

    let reply = invoker.call(Calls::route("/echo", r#"{"n":7}"#));

    let CallReply::Route(RouteReply { status, body, .. }) = reply else { panic!("not a route reply: {reply:?}") };
    assert_eq!(status, 200);
    let echoed: Value = serde_json::from_str(&body).unwrap_or_default();
    assert_eq!(echoed, json!({ "n": 7 }));
    registrar.close();
}

#[test]
fn panic_keeps_host_alive() {
    let fixture = HostFixture::new();
    let registrar = Calls::open(&fixture);
    registrar.tool(Arc::new(PanicTool)).unwrap_or_else(|error| panic!("register: {error:?}"));
    registrar.tool(Arc::new(EchoTool)).unwrap_or_else(|error| panic!("register: {error:?}"));
    let invoker = HubInvoker::new_shared();

    let bad = invoker.call(Calls::tool("probe_boom", json!({})));
    let good = invoker.call(Calls::tool("probe_echo", json!({ "ok": true })));

    assert!(matches!(bad, CallReply::Failed(CallFailure::Panicked)), "{bad:?}");
    assert!(matches!(&good, CallReply::Tool(tool) if !tool.is_error));
    registrar.close();
}

#[test]
fn close_during_call_keeps_handler_alive() {
    let fixture = HostFixture::new();
    let registrar = Calls::open(&fixture);
    let (started_tx, started_rx) = sync_channel(1);
    let (go_tx, go_rx) = sync_channel(1);
    let gate = Arc::new(GateTool::new(started_tx, go_rx));
    registrar.tool(gate.clone()).unwrap_or_else(|error| panic!("register: {error:?}"));
    let invoker = HubInvoker::new_shared();

    let caller = {
        let invoker = invoker.clone();
        thread::spawn(move || invoker.call(Calls::tool("probe_gate", json!({}))))
    };
    started_rx.recv_timeout(WAIT).unwrap_or_else(|error| panic!("the tool never started: {error:?}"));
    let closer = thread::spawn(move || registrar.close());
    closer.join().unwrap_or_else(|_| panic!("close panicked"));
    let during = Arc::strong_count(&gate);
    let version_during = invoker.catalog_version();
    go_tx.send(()).unwrap_or_else(|error| panic!("let go: {error:?}"));
    let reply = caller.join().unwrap_or_else(|_| panic!("the call thread panicked"));
    let after = Arc::strong_count(&gate);

    assert!(matches!(&reply, CallReply::Tool(tool) if !tool.is_error), "the call returned its reply: {reply:?}");
    assert_eq!(during, 2, "the test's clone and the running call still hold the handler after close");
    assert_eq!(after, 1, "only the test's clone holds the handler after the reply");
    assert!(version_during > 0);
    assert!(matches!(invoker.call(Calls::tool("probe_gate", json!({}))), CallReply::Failed(CallFailure::NotFound)));
}

#[test]
fn catalog_version_changes_on_close() {
    let fixture = HostFixture::new();
    let invoker = HubInvoker::new_shared();
    let before = invoker.catalog_version();
    let registrar = Calls::open(&fixture);
    registrar.tool(Arc::new(EchoTool)).unwrap_or_else(|error| panic!("register: {error:?}"));
    let registered = invoker.catalog_version();

    registrar.close();
    let closed = invoker.catalog_version();

    assert_ne!(before, registered);
    assert_ne!(registered, closed);
    assert!(invoker.catalog().mods.iter().all(|entry| entry.module != MODULE));
}
