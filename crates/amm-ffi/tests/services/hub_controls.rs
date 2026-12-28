use std::path::Path;

use amm_abi::types::{AmmControlKind, AmmEventKind, AmmHandle, AmmStatus};
use amm_core::services::IconDecoder;
use amm_core::services::hub::HubCatalogImages;
use amm_core::structs::registry::ModIndex;
use amm_ffi::services::{HubInvoker, LogBridge};
use amml_hub_protocol::{CallBody, CallFailure, CallReply, CallRequest, ControlPress};

use crate::support::{ControlTable, Descriptors, PngFixture, TestClient, TestHost, TestMesh};

fn client(host: &TestHost, id: &str) -> TestClient {
    TestClient::register(host, &Descriptors::overlay(id), TestMesh::triangle())
}

fn press(mod_id: &str, control: &str, step: i8) -> CallRequest {
    CallRequest {
        module: String::new(),
        name: String::new(),
        body: CallBody::Control(ControlPress { mod_id: mod_id.to_owned(), control: control.to_owned(), step }),
        deadline_ms: 1000,
    }
}

fn set_icon(client: &TestClient, bytes: &[u8]) {
    let set_icon = TestHost::core_table().set_icon.unwrap_or_else(|| panic!("set_icon"));
    // SAFETY: the slice holds its length in readable bytes for the call
    assert_eq!(unsafe { set_icon(client.handle(), bytes.as_ptr(), bytes.len()) }, AmmStatus::Ok);
}

#[test]
fn a_control_press_from_the_hub_queues_the_event_and_replies_done() {
    let host = TestHost::new();
    let mod_one = client(&host, "rec");
    ControlTable::publish(mod_one.handle(), "layer", AmmControlKind::Stepper);
    let number = ControlTable::publish(mod_one.handle(), "record", AmmControlKind::Toggle);
    mod_one.poll();

    let reply = HubInvoker::new_shared().call(press("@test/rec", "record", 0));

    assert_eq!(reply, CallReply::Done);
    let events: Vec<_> = mod_one.poll().iter().map(|event| (event.kind, event.code)).collect();
    assert_eq!(events, vec![(AmmEventKind::Control, u32::from(number))]);
}

#[test]
fn a_refused_press_says_why_and_queues_nothing() {
    let host = TestHost::new();
    let mod_one = client(&host, "rec");
    let number = ControlTable::publish(mod_one.handle(), "record", AmmControlKind::Toggle);
    assert_eq!(ControlTable::set(mod_one.handle(), number, false, "", false), AmmStatus::Ok);
    mod_one.poll();
    let invoker = HubInvoker::new_shared();

    let unavailable = invoker.call(press("@test/rec", "record", 0));
    let missing = invoker.call(press("@test/rec", "missing", 0));

    let text = match unavailable {
        CallReply::Failed(CallFailure::Bad(text)) => text,
        other => panic!("not refused with a text: {other:?}"),
    };
    assert!(text.contains("not available"), "{text}");
    assert_eq!(missing, CallReply::Failed(CallFailure::NotFound));
    assert!(mod_one.poll().is_empty());
}

#[test]
fn a_press_after_the_tables_close_or_without_a_host_is_closed() {
    let no_host = HubInvoker::new_shared().call(press("@test/rec", "record", 0));
    let host = TestHost::new();
    let mod_one = client(&host, "rec");
    ControlTable::publish(mod_one.handle(), "record", AmmControlKind::Toggle);
    host.disable_tables();

    let closed = HubInvoker::new_shared().call(press("@test/rec", "record", 0));

    assert_eq!(no_host, CallReply::Failed(CallFailure::Closed));
    assert_eq!(closed, CallReply::Failed(CallFailure::Closed));
}

#[test]
fn the_catalog_version_moves_on_publish_enable_disable_and_icon() {
    let host = TestHost::new();
    let invoker = HubInvoker::new_shared();
    let mut last = invoker.catalog_version();
    let mut moved = || {
        let now = invoker.catalog_version();
        let moved = now != last;
        last = now;
        moved
    };

    let mod_one = client(&host, "rec");
    assert!(moved(), "register");
    let number = ControlTable::publish(mod_one.handle(), "record", AmmControlKind::Toggle);
    assert!(moved(), "publish");
    ControlTable::publish(mod_one.handle(), "record", AmmControlKind::Toggle);
    assert!(!moved(), "the same publish again");
    assert_eq!(ControlTable::set(mod_one.handle(), number, true, "1", true), AmmStatus::Ok);
    assert!(!moved(), "a state is not part of the catalog");

    let index = ModIndex(mod_one.handle().slot as u8);
    host.with_runtime(|runtime| runtime.manager_mut().set_enabled(index, false));
    assert!(moved(), "disable");
    assert!(invoker.catalog().controls.is_empty());
    host.with_runtime(|runtime| runtime.manager_mut().set_enabled(index, true));
    assert!(moved(), "enable");

    let png = PngFixture::rgba(8, 8);
    set_icon(&mod_one, &png);
    assert!(moved(), "icon");
    set_icon(&mod_one, &png);
    assert!(!moved(), "the same icon again");
    let catalog = invoker.catalog();
    assert_eq!(catalog.controls.len(), 1);
    assert_eq!(catalog.controls[0].mod_id, "@test/rec");
    assert!(catalog.controls[0].icon_png.as_deref().is_some_and(|text| text.starts_with("iVBORw0KGgo")));
    set_icon(&mod_one, &[]);
    assert!(moved(), "icon cleared");

    assert_eq!(TestClient::unregister_handle(mod_one.handle()), AmmStatus::Ok);
    assert!(moved(), "unregister");
}

#[test]
fn the_state_version_moves_only_on_a_real_change() {
    let host = TestHost::new();
    let invoker = HubInvoker::new_shared();
    let mod_one = client(&host, "rec");
    let number = ControlTable::publish(mod_one.handle(), "record", AmmControlKind::Toggle);
    let before = invoker.control_version();

    assert_eq!(ControlTable::set(mod_one.handle(), number, false, "", true), AmmStatus::Ok);
    assert_eq!(invoker.control_version(), before, "the state it has");
    assert_eq!(ControlTable::set(mod_one.handle(), number, true, "12:41", true), AmmStatus::Ok);
    let changed = invoker.control_version();
    assert!(changed > before);
    assert_eq!(ControlTable::set(mod_one.handle(), number, true, "12:41", true), AmmStatus::Ok);
    assert_eq!(invoker.control_version(), changed);

    let states = invoker.control_states();
    assert_eq!((states[0].on, states[0].text.as_deref()), (true, Some("12:41")));
    // inside a host call the lock is taken, so only a read without it can give the version
    host.with_runtime(|_| assert_eq!(HubInvoker::new_shared().control_version(), changed));
}

#[test]
fn the_state_version_moves_when_a_lease_changes_what_a_button_can_do() {
    let host = TestHost::new();
    let invoker = HubInvoker::new_shared();
    let bind = "keybind \"cave\" {\n  label = \"Cave\"\n  default = \"M\"\n  capability = \"Hud\"\n  scope = \"Global\"\n  config_path = \"keys.cave\"\n}\nsection \"keys\" {\n  title = \"Keys\"\n  field \"keys.cave\" {\n    label = \"Cave\"\n    kind = \"chord\"\n    default = \"M\"\n    apply = \"Live\"\n  }\n}\n";
    let descriptor = Descriptors::with_claims("maps", &[("Hud", "Exclusive")], bind);
    let _maps = TestClient::register(&host, &descriptor, TestMesh::triangle());
    let other = TestClient::register(
        &host,
        &Descriptors::with_claims("other", &[("Hud", "Exclusive")], ""),
        TestMesh::triangle(),
    );
    let free = invoker.control_version();

    other.acquire(amm_abi::types::AmmCapability::Hud);
    let taken = invoker.control_version();
    let blocked = invoker.control_states();
    other.release_raw(amm_abi::types::AmmCapability::Hud as u8);

    assert!(taken > free);
    assert!(!blocked[0].available);
    assert!(invoker.control_version() > taken);
    assert!(invoker.control_states()[0].available);
}

#[test]
fn icons_past_one_mebibyte_are_left_out_and_the_controls_stay() {
    let host = TestHost::new();
    let svg = format!("<svg>{}</svg>", "a".repeat(8 * 1024 - 11));
    let clients: Vec<TestClient> = (0..5).map(|n| client(&host, &format!("big{n}"))).collect();
    for mod_one in &clients {
        set_icon(mod_one, &PngFixture::rgba(64, 64));
        for n in 0..32 {
            let id = format!("c{n}");
            let spec = amm_abi::types::AmmControlSpec {
                icon: svg.as_ptr(),
                icon_len: svg.len(),
                ..ControlTable::spec(&id, &id, AmmControlKind::Button)
            };
            assert_eq!(ControlTable::publish_spec(mod_one.handle(), &spec).0, AmmStatus::Ok);
        }
    }

    let groups = HubInvoker::new_shared().catalog().controls;

    assert_eq!(groups.len(), 5);
    assert!(groups.iter().all(|group| group.controls.len() == 32));
    let svgs: usize = groups
        .iter()
        .flat_map(|group| &group.controls)
        .filter_map(|control| control.icon.as_ref())
        .map(String::len)
        .sum();
    let pngs: usize = groups.iter().filter_map(|group| group.icon_png.as_ref()).map(String::len).sum();
    assert_eq!(svgs, 128 * svg.len(), "as many SVGs as fit");
    assert!(svgs + pngs <= HubCatalogImages::MAX_BYTES);
    assert_eq!(pngs, 0, "no room is left for a PNG");
}

const CAVE: &str = "keybind \"cave\" {\n  label = \"Cave\"\n  default = \"M\"\n  capability = \"Hud\"\n  scope = \"Global\"\n  config_path = \"keys.cave\"\n}\nsection \"keys\" {\n  title = \"Keys\"\n  field \"keys.cave\" {\n    label = \"Cave\"\n    kind = \"chord\"\n    default = \"M\"\n    apply = \"Live\"\n  }\n}\n";

// A mod with one automatic button, registered in `config_dir`.
fn button_mod(config_dir: &Path, id: &str, extra: &str) -> AmmHandle {
    let descriptor = Descriptors::with_claims(id, &[("Hud", "Shared")], extra);
    TestClient::register_handle(&descriptor, config_dir).unwrap_or_else(|status| panic!("register: {status:?}"))
}

fn packaged(config_dir: &Path, bytes: &[u8]) {
    let folder = config_dir.parent().unwrap_or_else(|| panic!("mod folder"));
    std::fs::create_dir_all(folder).unwrap_or_else(|error| panic!("mod folder: {error}"));
    std::fs::write(folder.join("icon.png"), bytes).unwrap_or_else(|error| panic!("icon file: {error}"));
}

fn catalog_icon() -> Option<String> {
    HubInvoker::new_shared().catalog().controls.first().and_then(|group| group.icon_png.clone())
}

// The manager log, complete once the host is destroyed.
fn manager_log(host: &TestHost) -> String {
    host.destroy();
    let dir = host.game_dir().join("logs").join("amm").join("@amml").join(LogBridge::MANAGER_NAME);
    let entries = std::fs::read_dir(dir).unwrap_or_else(|error| panic!("log folder: {error}"));
    entries.flatten().map(|entry| std::fs::read_to_string(entry.path()).unwrap_or_default()).collect()
}

#[test]
fn the_packaged_icon_of_a_mod_goes_to_the_hub_and_not_to_the_panel() {
    let host = TestHost::new();
    let dir = host.next_mod_dir();
    packaged(&dir, &PngFixture::rgba(8, 8));

    let handle = button_mod(&dir, "maps", CAVE);

    assert!(catalog_icon().is_some_and(|text| text.starts_with("iVBORw0KGgo")));
    let index = ModIndex(handle.slot as u8);
    host.with_runtime(|runtime| assert!(runtime.manager().icon(index).is_none()));
}

#[test]
fn an_icon_the_mod_sets_wins_over_the_packaged_one() {
    let host = TestHost::new();
    let dir = host.next_mod_dir();
    packaged(&dir, &PngFixture::rgba(8, 8));
    let mod_one = TestClient::attach(button_mod(&dir, "maps", CAVE), dir.clone(), TestMesh::triangle());
    let from_file = catalog_icon();

    set_icon(&mod_one, &PngFixture::rgba(16, 16));
    let own = catalog_icon();
    set_icon(&mod_one, &[]);

    assert!(from_file.is_some() && own.is_some());
    assert_ne!(own, from_file);
    assert_eq!(catalog_icon(), from_file, "cleared");
}

#[test]
fn the_packaged_icon_is_read_only_when_the_mod_registers() {
    let host = TestHost::new();
    let dir = host.next_mod_dir();
    button_mod(&dir, "maps", CAVE);

    packaged(&dir, &PngFixture::rgba(8, 8));
    host.frame(0);
    host.frame(5000);

    assert_eq!(catalog_icon(), None);
}

#[test]
fn a_config_folder_that_is_not_in_the_mod_folder_reads_no_icon() {
    let host = TestHost::new();
    let dir = host.mods_root().join("@test").join("elsewhere-data");
    packaged(&dir, &PngFixture::rgba(8, 8));

    button_mod(&dir, "maps", CAVE);

    assert_eq!(catalog_icon(), None);
}

#[test]
fn a_packaged_icon_that_is_missing_too_large_or_not_a_png_is_left_out() {
    let host = TestHost::new();
    let large = host.next_mod_dir();
    let mut bytes = PngFixture::rgba(8, 8);
    bytes.resize(IconDecoder::MAX_BYTES + 1, 0);
    packaged(&large, &bytes);
    let text = host.next_mod_dir();
    packaged(&text, b"not a picture");

    button_mod(&host.next_mod_dir(), "none", "");
    button_mod(&large, "large", CAVE);
    button_mod(&text, "text", "");

    assert_eq!(catalog_icon(), None);
    let log = manager_log(&host);
    assert_eq!(log.matches("packaged mod icon left out").count(), 2, "{log}");
}

#[test]
fn a_global_keybind_that_cannot_be_a_control_id_is_warned_about_once() {
    let host = TestHost::new();
    let binds = CAVE.replace("cave", "Cave-View");

    button_mod(&host.next_mod_dir(), "maps", &binds);
    button_mod(&host.next_mod_dir(), "fine", CAVE);
    host.frame(0);
    host.frame(5000);
    let catalogs = (HubInvoker::new_shared().catalog(), HubInvoker::new_shared().catalog());

    assert_eq!(catalogs.0.controls.len(), 1);
    let log = manager_log(&host);
    assert_eq!(log.matches("keybind gets no control button").count(), 1, "{log}");
    assert!(log.contains("Cave-View"), "{log}");
}
