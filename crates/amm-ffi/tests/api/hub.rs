use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};

use amm_abi::types::{AmmHubOwner, AmmHubReply, AmmHubTable, AmmStatus};
use amml_api::testing::FakeGame;

use crate::support::{ManagerProvider, TestHost};

const TOOL: &str = r#"{"name":"ping","description":"d","input_schema":{},"default_timeout_ms":1000,"max_timeout_ms":2000,"timeout_field":null}"#;
const ROUTE: &str = r#"{"method":"GET","path":"/ping","tag":"t","operation_id":"ping","summary":"s","timeout_ms":1000,"request_schema":null,"response_schema":null}"#;

struct Counts {
    retains: AtomicUsize,
    releases: AtomicUsize,
}

impl Counts {
    fn new() -> Counts {
        Counts { retains: AtomicUsize::new(0), releases: AtomicUsize::new(0) }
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
}

unsafe extern "C" fn handler(_: *const c_void, _: *const u8, _: usize, _: *mut AmmHubReply) -> AmmStatus {
    AmmStatus::Ok
}

unsafe extern "C" fn retain(data: *const c_void) {
    // SAFETY: the tests pass a pointer to a `Counts` that outlives the host
    let counts = unsafe { &*data.cast::<Counts>() };
    counts.retains.fetch_add(1, Ordering::SeqCst);
}

unsafe extern "C" fn release(data: *const c_void) {
    // SAFETY: the tests pass a pointer to a `Counts` that outlives the host
    let counts = unsafe { &*data.cast::<Counts>() };
    counts.releases.fetch_add(1, Ordering::SeqCst);
}

fn open(table: &AmmHubTable, module: &str) -> (AmmStatus, AmmHubOwner) {
    let open = table.open.unwrap_or_else(|| panic!("open"));
    let mut owner = AmmHubOwner(0);
    // SAFETY: the module text and the owner live for the call
    let status = unsafe { open(module.as_ptr(), module.len(), &mut owner) };
    (status, owner)
}

fn register_tool(table: &AmmHubTable, owner: AmmHubOwner, spec: &str, counts: &Counts) -> AmmStatus {
    let register = table.register_tool.unwrap_or_else(|| panic!("register_tool"));
    // SAFETY: the spec lives for the call; the counts outlive the host
    unsafe { register(owner, spec.as_ptr(), spec.len(), handler, counts.data(), retain, release) }
}

fn register_route(table: &AmmHubTable, owner: AmmHubOwner, spec: &str, counts: &Counts) -> AmmStatus {
    let register = table.register_route.unwrap_or_else(|| panic!("register_route"));
    // SAFETY: the spec lives for the call; the counts outlive the host
    unsafe { register(owner, spec.as_ptr(), spec.len(), handler, counts.data(), retain, release) }
}

fn close(table: &AmmHubTable, owner: AmmHubOwner) -> AmmStatus {
    let close = table.close.unwrap_or_else(|| panic!("close"));
    // SAFETY: close takes a plain value
    unsafe { close(owner) }
}

#[test]
fn open_then_register_tool_is_ok() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let counts = Counts::new();

    let (opened, owner) = open(table, "alpha");
    let tool = register_tool(table, owner, TOOL, &counts);
    let route = register_route(table, owner, ROUTE, &counts);

    assert_eq!((opened, tool, route), (AmmStatus::Ok, AmmStatus::Ok, AmmStatus::Ok));
    assert_eq!(counts.retains(), 2);
}

#[test]
fn register_with_bad_json_is_invalid_argument() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let counts = Counts::new();
    let (_, owner) = open(table, "alpha");

    let garbage = register_tool(table, owner, "{not json", &counts);
    let bad_name = register_tool(table, owner, &TOOL.replace("ping", "has space"), &counts);
    let (bad_module, _) = open(table, "has space");

    assert_eq!(garbage, AmmStatus::InvalidArgument);
    assert_eq!(bad_name, AmmStatus::InvalidArgument);
    assert_eq!(bad_module, AmmStatus::InvalidArgument);
    assert_eq!(counts.retains(), 0);
}

#[test]
fn register_duplicate_is_refused() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let counts = Counts::new();
    let (_, owner) = open(table, "alpha");
    assert_eq!(register_tool(table, owner, TOOL, &counts), AmmStatus::Ok);

    let again = register_tool(table, owner, TOOL, &counts);
    let (taken, _) = open(table, "alpha");

    assert_eq!(again, AmmStatus::DuplicateId);
    assert_eq!(taken, AmmStatus::DuplicateId);
    assert_eq!(counts.retains(), 1);
}

#[test]
fn registrations_past_the_per_module_bound_are_full() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let counts = Counts::new();
    let (_, owner) = open(table, "alpha");
    let mut last = AmmStatus::Ok;

    for n in 0..65 {
        last = register_tool(table, owner, &TOOL.replace("ping", &format!("tool{n}")), &counts);
    }

    assert_eq!(last, AmmStatus::QueueFull);
    assert_eq!(counts.retains(), 64);
}

#[test]
fn close_calls_release_once_per_registration() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let counts = Counts::new();
    let (_, owner) = open(table, "alpha");
    assert_eq!(register_tool(table, owner, TOOL, &counts), AmmStatus::Ok);
    assert_eq!(register_route(table, owner, ROUTE, &counts), AmmStatus::Ok);

    let closed = close(table, owner);
    let closed_again = close(table, owner);
    let late = register_tool(table, owner, &TOOL.replace("ping", "other"), &counts);
    let (reopened, _) = open(table, "alpha");

    assert_eq!(closed, AmmStatus::Ok);
    assert_eq!(closed_again, AmmStatus::Ok);
    assert_eq!(late, AmmStatus::UnknownHandle);
    assert_eq!(reopened, AmmStatus::Ok);
    assert_eq!(counts.releases(), 2);
}

#[test]
fn calls_after_tables_closed_are_disabled() {
    let host = TestHost::new();
    let table = TestHost::hub_table();
    let counts = Counts::new();
    let (_, owner) = open(table, "alpha");
    assert_eq!(register_tool(table, owner, TOOL, &counts), AmmStatus::Ok);

    host.disable_tables();

    assert_eq!(open(table, "beta").0, AmmStatus::Disabled);
    assert_eq!(register_tool(table, owner, &TOOL.replace("ping", "other"), &counts), AmmStatus::Disabled);
    assert_eq!(register_route(table, owner, ROUTE, &counts), AmmStatus::Disabled);
    assert_eq!(close(table, owner), AmmStatus::Disabled);
    assert_eq!(counts.retains(), 1);
}

#[test]
fn null_spec_pointer_is_an_error_not_a_crash() {
    let _host = TestHost::new();
    let table = TestHost::hub_table();
    let counts = Counts::new();
    let (_, owner) = open(table, "alpha");
    let register = table.register_tool.unwrap_or_else(|| panic!("register_tool"));
    let open_fn = table.open.unwrap_or_else(|| panic!("open"));

    // SAFETY: a null spec with a length is allowed and refused
    let null_spec = unsafe { register(owner, ptr::null(), 10, handler, counts.data(), retain, release) };
    // SAFETY: a null module with a length is allowed and refused
    let null_module = unsafe { open_fn(ptr::null(), 5, &mut AmmHubOwner(0)) };
    // SAFETY: a null out pointer is allowed and refused; the module text lives for the call
    let null_out = unsafe { open_fn("beta".as_ptr(), 4, ptr::null_mut()) };

    assert_eq!(null_spec, AmmStatus::NullPointer);
    assert_eq!(null_module, AmmStatus::NullPointer);
    assert_eq!(null_out, AmmStatus::NullPointer);
    assert_eq!(counts.retains(), 0);
}

#[test]
fn hub_table_is_provided_with_the_others() {
    let fake = FakeGame::new();

    fake.enable::<ManagerProvider>().expect("enable provides the tables");

    let provided = fake.ctx().registry().require::<AmmHubTable>();
    assert!(provided.is_some_and(|table| ptr::eq(table, TestHost::hub_table())));
}
