use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicIsize, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;

use amm_abi::types::{AmmHubOwner, AmmHubReply, AmmHubTable, AmmStatus};
use amm_ffi::services::HubInvoker;
use amml_hub_protocol::{BodyEncoding, CallBody, CallFailure, CallReply, CallRequest, RouteMethod, RouteRequest};

use crate::support::TestHost;

const TOOL: &str = r#"{"name":"ping","description":"d","input_schema":{},"default_timeout_ms":1000,"max_timeout_ms":2000,"timeout_field":null}"#;
const ROUTE: &str = r#"{"method":"GET","path":"/ping","tag":"t","operation_id":"ping","summary":"s","timeout_ms":1000,"request_schema":null,"response_schema":null}"#;
const TOOL_OK: &str = r#"{"content":[{"type":"text","text":"pong"}],"isError":false}"#;
const ROUTE_OK: &str = r#"{"status":200,"content_type":"text/plain","body":"pong","body_encoding":"utf8"}"#;

// the frees happen through a plain function pointer, so they are counted in a static; each test is its own process
static FREES: AtomicUsize = AtomicUsize::new(0);
static FREED_LEN: AtomicUsize = AtomicUsize::new(0);

/// What one registered handler does and what it saw.
struct Probe {
    retains: AtomicUsize,
    releases: AtomicUsize,
    calls: AtomicUsize,
    // references held on the data; starts at 1 for the test's own, so the registration's makes 2
    refs: AtomicIsize,
    // retains that ran when no registration or call reference was held
    late_retains: AtomicUsize,
    // an owner the retain tries to close, as a handler that calls back into the table would
    close_in_retain: AtomicU64,
    close_statuses: Mutex<Vec<AmmStatus>>,
    // bytes the handler returns
    reply: Vec<u8>,
    // the status the handler returns
    status: AmmStatus,
    // the request bytes of the last call
    seen: Mutex<Vec<u8>>,
    // set by a handler that must wait: it tells `started` it runs, then waits for `proceed`
    started: Option<Sender<()>>,
    proceed: Option<Mutex<Receiver<()>>>,
}

impl Probe {
    fn replying(reply: &str) -> Probe {
        Self::with_bytes(reply.as_bytes().to_vec(), AmmStatus::Ok)
    }

    fn with_bytes(reply: Vec<u8>, status: AmmStatus) -> Probe {
        Probe {
            retains: AtomicUsize::new(0),
            releases: AtomicUsize::new(0),
            calls: AtomicUsize::new(0),
            refs: AtomicIsize::new(1),
            late_retains: AtomicUsize::new(0),
            close_in_retain: AtomicU64::new(0),
            close_statuses: Mutex::new(Vec::new()),
            reply,
            status,
            seen: Mutex::new(Vec::new()),
            started: None,
            proceed: None,
        }
    }

    fn data(&self) -> *const c_void {
        ptr::from_ref(self).cast()
    }

    fn retains(&self) -> usize {
        self.retains.load(Ordering::SeqCst)
    }

    fn releases(&self) -> usize {
        self.releases.load(Ordering::SeqCst)
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

unsafe extern "C" fn handler(
    data: *const c_void,
    request: *const u8,
    request_len: usize,
    reply: *mut AmmHubReply,
) -> AmmStatus {
    // SAFETY: the tests pass a pointer to a `Probe` that outlives the host
    let probe = unsafe { &*data.cast::<Probe>() };
    probe.calls.fetch_add(1, Ordering::SeqCst);
    // SAFETY: the hub gives request_len readable bytes at request
    let request = unsafe { std::slice::from_raw_parts(request, request_len) };
    *probe.seen.lock().unwrap_or_else(|error| error.into_inner()) = request.to_vec();
    if let Some(started) = &probe.started {
        let _ = started.send(());
    }
    if let Some(proceed) = &probe.proceed {
        let _ = proceed.lock().unwrap_or_else(|error| error.into_inner()).recv();
    }
    let owned = probe.reply.clone().into_boxed_slice();
    let len = owned.len();
    let data = Box::into_raw(owned).cast::<u8>();
    // SAFETY: the hub gives a writable reply
    unsafe { *reply = AmmHubReply { data, len, free: Some(free) } };
    probe.status
}

unsafe extern "C" fn free(data: *mut u8, len: usize) {
    FREES.fetch_add(1, Ordering::SeqCst);
    FREED_LEN.store(len, Ordering::SeqCst);
    // SAFETY: `handler` made this pointer and length from a boxed slice, and the hub frees it once
    drop(unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(data, len)) });
}

unsafe extern "C" fn retain(data: *const c_void) {
    // SAFETY: the tests pass a pointer to a `Probe` that outlives the host
    let probe = unsafe { &*data.cast::<Probe>() };
    let earlier = probe.retains.fetch_add(1, Ordering::SeqCst);
    // the first retain is the registration's; later ones are calls, which need the registration's reference held
    if probe.refs.fetch_add(1, Ordering::SeqCst) < 2 && earlier > 0 {
        probe.late_retains.fetch_add(1, Ordering::SeqCst);
    }
    let owner = probe.close_in_retain.load(Ordering::SeqCst);
    if owner != 0 {
        let close = TestHost::hub_table().close.unwrap_or_else(|| panic!("close"));
        // SAFETY: close takes a plain value
        let status = unsafe { close(AmmHubOwner(owner)) };
        probe.close_statuses.lock().unwrap_or_else(|error| error.into_inner()).push(status);
    }
}

unsafe extern "C" fn release(data: *const c_void) {
    // SAFETY: the tests pass a pointer to a `Probe` that outlives the host
    let probe = unsafe { &*data.cast::<Probe>() };
    probe.releases.fetch_add(1, Ordering::SeqCst);
    probe.refs.fetch_sub(1, Ordering::SeqCst);
}

fn open(table: &AmmHubTable, module: &str) -> AmmHubOwner {
    let open = table.open.unwrap_or_else(|| panic!("open"));
    let mut owner = AmmHubOwner(0);
    // SAFETY: the module text and the owner live for the call
    let status = unsafe { open(module.as_ptr(), module.len(), &mut owner) };
    assert_eq!(status, AmmStatus::Ok);
    owner
}

fn register_tool(table: &AmmHubTable, owner: AmmHubOwner, probe: &Probe) {
    let register = table.register_tool.unwrap_or_else(|| panic!("register_tool"));
    // SAFETY: the spec lives for the call; the probe outlives the host
    let status = unsafe { register(owner, TOOL.as_ptr(), TOOL.len(), handler, probe.data(), retain, release) };
    assert_eq!(status, AmmStatus::Ok);
}

fn register_route(table: &AmmHubTable, owner: AmmHubOwner, probe: &Probe) {
    let register = table.register_route.unwrap_or_else(|| panic!("register_route"));
    // SAFETY: the spec lives for the call; the probe outlives the host
    let status = unsafe { register(owner, ROUTE.as_ptr(), ROUTE.len(), handler, probe.data(), retain, release) };
    assert_eq!(status, AmmStatus::Ok);
}

fn close(table: &AmmHubTable, owner: AmmHubOwner) {
    let close = table.close.unwrap_or_else(|| panic!("close"));
    // SAFETY: close takes a plain value
    assert_eq!(unsafe { close(owner) }, AmmStatus::Ok);
}

fn tool_call(name: &str) -> CallRequest {
    CallRequest {
        module: "alpha".into(),
        name: name.into(),
        body: CallBody::Tool(serde_json::json!({"x": 1})),
        deadline_ms: 1000,
    }
}

fn route_call() -> CallRequest {
    CallRequest {
        module: "alpha".into(),
        name: "/ping".into(),
        body: CallBody::Route(RouteRequest {
            method: RouteMethod::Get,
            path: "/ping".into(),
            query: String::new(),
            headers: Vec::new(),
            body: String::new(),
            body_encoding: BodyEncoding::Utf8,
        }),
        deadline_ms: 1000,
    }
}

#[test]
fn reply_is_copied_and_freed_once() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let probe = Probe::replying(TOOL_OK);
    register_tool(table, open(table, "alpha"), &probe);

    let tool = HubInvoker::new_shared().call(tool_call("alpha_ping"));

    assert!(matches!(tool, CallReply::Tool(reply) if !reply.is_error && reply.content.len() == 1));
    assert_eq!(FREES.load(Ordering::SeqCst), 1);
    assert_eq!(FREED_LEN.load(Ordering::SeqCst), TOOL_OK.len());
    assert_eq!(probe.calls(), 1);
    assert_eq!(String::from_utf8_lossy(&probe.seen.lock().unwrap_or_else(|e| e.into_inner())), r#"{"x":1}"#);
}

#[test]
fn route_call_sends_the_route_request_and_parses_the_route_reply() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let probe = Probe::replying(ROUTE_OK);
    register_route(table, open(table, "alpha"), &probe);

    let reply = HubInvoker::new_shared().call(route_call());

    assert!(matches!(reply, CallReply::Route(route) if route.status == 200 && route.body == "pong"));
    let seen = probe.seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let sent: RouteRequest = serde_json::from_slice(&seen).unwrap_or_else(|error| panic!("request json: {error}"));
    assert_eq!(sent.path, "/ping");
    assert_eq!(FREES.load(Ordering::SeqCst), 1);
}

#[test]
fn retain_and_release_pair_per_call() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let probe = Probe::replying(TOOL_OK);
    register_tool(table, open(table, "alpha"), &probe);
    assert_eq!((probe.retains(), probe.releases()), (1, 0));
    let invoker = HubInvoker::new_shared();

    invoker.call(tool_call("alpha_ping"));
    invoker.call(tool_call("alpha_ping"));

    assert_eq!(probe.calls(), 2);
    assert_eq!((probe.retains(), probe.releases()), (3, 2));
    assert_eq!(FREES.load(Ordering::SeqCst), 2);
}

#[test]
fn reply_over_limit_is_refused() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let probe = Probe::with_bytes(vec![b' '; 48 * 1024 * 1024 + 1], AmmStatus::Ok);
    register_tool(table, open(table, "alpha"), &probe);

    let reply = HubInvoker::new_shared().call(tool_call("alpha_ping"));

    assert_eq!(reply, CallReply::Failed(CallFailure::TooLarge));
    assert_eq!(FREES.load(Ordering::SeqCst), 1);
    assert_eq!((probe.retains(), probe.releases()), (2, 1));
}

#[test]
fn unparsable_reply_is_a_mod_fault_and_still_freed() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let probe = Probe::replying("not json");
    register_tool(table, open(table, "alpha"), &probe);

    let reply = HubInvoker::new_shared().call(tool_call("alpha_ping"));

    assert_eq!(reply, CallReply::Failed(CallFailure::Panicked));
    assert_eq!(FREES.load(Ordering::SeqCst), 1);
    assert_eq!((probe.retains(), probe.releases()), (2, 1));
}

#[test]
fn an_empty_reply_after_an_ok_status_is_a_mod_fault() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let probe = Probe::with_bytes(Vec::new(), AmmStatus::Ok);
    register_tool(table, open(table, "alpha"), &probe);

    let reply = HubInvoker::new_shared().call(tool_call("alpha_ping"));

    assert_eq!(reply, CallReply::Failed(CallFailure::Panicked));
}

#[test]
fn panic_status_and_other_statuses_are_mod_faults() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let panicking = Probe::with_bytes(Vec::new(), AmmStatus::Panic);
    let failing = Probe::with_bytes(Vec::new(), AmmStatus::InvalidArgument);
    let owner = open(table, "alpha");
    register_tool(table, owner, &panicking);
    register_route(table, owner, &failing);
    let invoker = HubInvoker::new_shared();

    let tool = invoker.call(tool_call("alpha_ping"));
    let route = invoker.call(route_call());

    assert_eq!(tool, CallReply::Failed(CallFailure::Panicked));
    assert_eq!(route, CallReply::Failed(CallFailure::Panicked));
    assert_eq!((panicking.retains(), panicking.releases()), (2, 1));
    assert_eq!((failing.retains(), failing.releases()), (2, 1));
}

#[test]
fn unknown_tool_is_not_found() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let probe = Probe::replying(TOOL_OK);
    register_tool(table, open(table, "alpha"), &probe);
    let invoker = HubInvoker::new_shared();

    let missing = invoker.call(tool_call("alpha_other"));
    let wrong_module = invoker.call(CallRequest { module: "beta".into(), ..tool_call("alpha_ping") });
    let wrong_kind = invoker.call(route_call());

    assert_eq!(missing, CallReply::Failed(CallFailure::NotFound));
    assert_eq!(wrong_module, CallReply::Failed(CallFailure::NotFound));
    assert_eq!(wrong_kind, CallReply::Failed(CallFailure::NotFound));
    assert_eq!((probe.calls(), probe.retains(), probe.releases()), (0, 1, 0));
    assert_eq!(FREES.load(Ordering::SeqCst), 0);
}

#[test]
fn calls_past_in_flight_bound_are_busy() {
    let _host = TestHost::with_config("budgets {\n  hub_calls_in_flight = 1\n}\n");
    let table = TestHost::hub_table();
    let (started_tx, started_rx) = channel();
    let (proceed_tx, proceed_rx) = channel();
    let mut probe = Probe::replying(TOOL_OK);
    probe.started = Some(started_tx);
    probe.proceed = Some(Mutex::new(proceed_rx));
    let probe = Arc::new(probe);
    register_tool(table, open(table, "alpha"), &probe);
    let invoker = HubInvoker::new_shared();

    let first = {
        let invoker = Arc::clone(&invoker);
        thread::spawn(move || invoker.call(tool_call("alpha_ping")))
    };
    started_rx.recv().unwrap_or_else(|error| panic!("first call did not start: {error}"));
    let second = invoker.call(tool_call("alpha_ping"));
    // one token ends the first call, one the third
    proceed_tx.send(()).unwrap_or_else(|error| panic!("proceed: {error}"));
    proceed_tx.send(()).unwrap_or_else(|error| panic!("proceed: {error}"));
    let first = first.join().unwrap_or_else(|_| panic!("first call thread"));
    let third = invoker.call(tool_call("alpha_ping"));

    assert_eq!(second, CallReply::Failed(CallFailure::Busy));
    assert!(matches!(first, CallReply::Tool(_)));
    assert!(matches!(third, CallReply::Tool(_)));
    assert_eq!(probe.calls(), 2);
    assert_eq!((probe.retains(), probe.releases()), (3, 2));
}

#[test]
fn call_after_close_is_closed_or_not_found() {
    let host = TestHost::new();
    let table = TestHost::hub_table();
    let probe = Probe::replying(TOOL_OK);
    let owner = open(table, "alpha");
    register_tool(table, owner, &probe);
    let invoker = HubInvoker::new_shared();

    close(table, owner);
    let after_owner_close = invoker.call(tool_call("alpha_ping"));
    let other = Probe::replying(TOOL_OK);
    register_tool(table, open(table, "alpha"), &other);
    host.disable_tables();
    let after_tables_close = invoker.call(tool_call("alpha_ping"));

    assert_eq!(after_owner_close, CallReply::Failed(CallFailure::NotFound));
    assert_eq!(after_tables_close, CallReply::Failed(CallFailure::Closed));
    assert_eq!((probe.calls(), other.calls()), (0, 0));
}

#[test]
fn call_without_a_host_is_closed() {
    let reply = HubInvoker::new_shared().call(tool_call("alpha_ping"));

    assert_eq!(reply, CallReply::Failed(CallFailure::Closed));
}

#[test]
fn catalog_and_version_follow_the_registrations() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let probe = Probe::replying(TOOL_OK);
    let invoker = HubInvoker::new_shared();
    let before = invoker.catalog_version();

    let owner = open(table, "alpha");
    register_tool(table, owner, &probe);
    register_route(table, owner, &probe);
    let catalog = invoker.catalog();
    let after = invoker.catalog_version();
    close(table, owner);

    assert_eq!(catalog.mods.len(), 1);
    assert_eq!(catalog.mods[0].tools[0].name, "alpha_ping");
    assert_eq!(catalog.mods[0].routes.len(), 1);
    assert!(after > before);
    assert!(invoker.catalog_version() > after);
    assert!(invoker.catalog().mods.is_empty());
}

#[test]
fn host_stop_waits_for_a_running_call_then_releases_what_is_left() {
    let host = TestHost::new();
    let table = TestHost::hub_table();
    let (started_tx, started_rx) = channel();
    let (proceed_tx, proceed_rx) = channel();
    let mut probe = Probe::replying(TOOL_OK);
    probe.started = Some(started_tx);
    probe.proceed = Some(Mutex::new(proceed_rx));
    let probe = Arc::new(probe);
    register_tool(table, open(table, "alpha"), &probe);
    let invoker = HubInvoker::new_shared();
    let running = {
        let invoker = Arc::clone(&invoker);
        thread::spawn(move || invoker.call(tool_call("alpha_ping")))
    };
    started_rx.recv().unwrap_or_else(|error| panic!("call did not start: {error}"));
    let release_later = thread::spawn(move || {
        thread::sleep(std::time::Duration::from_millis(200));
        proceed_tx.send(())
    });

    host.destroy();
    let finished = running.join().unwrap_or_else(|_| panic!("call thread"));
    let _ = release_later.join();

    assert!(matches!(finished, CallReply::Tool(_)));
    assert_eq!((probe.retains(), probe.releases()), (2, 2));
}

#[test]
fn the_call_takes_its_reference_while_the_host_lock_is_held() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let probe = Probe::replying(TOOL_OK);
    let owner = open(table, "alpha");
    register_tool(table, owner, &probe);
    probe.close_in_retain.store(owner.0, Ordering::SeqCst);

    let reply = HubInvoker::new_shared().call(tool_call("alpha_ping"));
    probe.close_in_retain.store(0, Ordering::SeqCst);
    close(table, owner);

    assert!(matches!(reply, CallReply::Tool(_)));
    let statuses = probe.close_statuses.lock().unwrap_or_else(|error| error.into_inner()).clone();
    assert_eq!(statuses, vec![AmmStatus::NotPermitted]);
    assert_eq!((probe.retains(), probe.releases()), (2, 2));
}

#[test]
fn a_close_racing_calls_never_leaves_a_call_without_a_reference() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let invoker = HubInvoker::new_shared();
    let mut late = 0;
    for _ in 0..100 {
        let probe = Arc::new(Probe::replying(TOOL_OK));
        let owner = open(table, "alpha");
        register_tool(table, owner, &probe);
        let caller = {
            let invoker = Arc::clone(&invoker);
            thread::spawn(move || {
                for _ in 0..5 {
                    invoker.call(tool_call("alpha_ping"));
                }
            })
        };
        close(table, owner);
        let _ = caller.join();
        late += probe.late_retains.load(Ordering::SeqCst);
        assert_eq!(probe.retains(), probe.releases());
    }

    assert_eq!(late, 0);
}
