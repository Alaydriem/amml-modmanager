use std::ptr;

use amm_abi::types::{AmmControlKind, AmmControlSpec, AmmControlState, AmmControlsTable, AmmStatus};
use amm_core::traits::AbiSized;
use amml_api::testing::FakeGame;
use amml_hub_protocol::ControlKind;

use crate::support::{ControlTable, Descriptors, ManagerProvider, TestClient, TestHost, TestMesh};

fn client(host: &TestHost, id: &str) -> TestClient {
    TestClient::register(host, &Descriptors::overlay(id), TestMesh::triangle())
}

#[test]
fn the_controls_table_is_provided_with_the_others() {
    let fake = FakeGame::new();

    fake.enable::<ManagerProvider>().expect("enable provides the tables");

    let provided = fake.ctx().registry().require::<AmmControlsTable>();
    assert!(provided.is_some_and(|table| ptr::eq(table, ControlTable::table())));
}

#[test]
fn a_published_control_reaches_the_manager_with_its_texts_and_state() {
    let host = TestHost::new();
    let mod_one = client(&host, "rec");
    let svg = "<svg/>";
    let accent = "#FF8266";
    let spec = AmmControlSpec {
        icon_on: svg.as_ptr(),
        icon_on_len: svg.len(),
        accent: accent.as_ptr(),
        accent_len: accent.len(),
        ..ControlTable::spec("record", "Record", AmmControlKind::Toggle)
    };

    let (published, number) = ControlTable::publish_spec(mod_one.handle(), &spec);
    let set = ControlTable::set(mod_one.handle(), number, true, "12:41", true);

    assert_eq!((published, set), (AmmStatus::Ok, AmmStatus::Ok));
    host.with_runtime(|runtime| {
        let groups = runtime.manager().control_groups();
        let control = &groups[0].controls[0];
        assert_eq!(
            (control.id.as_str(), control.label.as_str(), control.kind),
            ("record", "Record", ControlKind::Toggle)
        );
        assert_eq!((control.icon.as_deref(), control.icon_on.as_deref()), (None, Some(svg)));
        assert_eq!(control.accent.as_deref(), Some(accent));
        let state = &runtime.manager().control_states()[0];
        assert_eq!((state.on, state.text.as_deref(), state.available), (true, Some("12:41"), true));
    });
}

#[test]
fn a_bad_call_is_refused_and_changes_nothing() {
    let host = TestHost::new();
    let mod_one = client(&host, "bad");
    let handle = mod_one.handle();
    let good = || ControlTable::spec("record", "Record", AmmControlKind::Toggle);
    let publish = ControlTable::table().publish_control.unwrap_or_else(|| panic!("publish_control"));
    let set = ControlTable::table().set_control_state.unwrap_or_else(|| panic!("set_control_state"));

    let unknown_kind = ControlTable::publish_spec(handle, &AmmControlSpec { kind: 4, ..good() }).0;
    let small = AmmControlSpec { size: AmmControlSpec::blank().size - 8, ..good() };
    let short = ControlTable::publish_spec(handle, &small).0;
    let null_label = AmmControlSpec { label: ptr::null(), ..good() };
    let null_text = ControlTable::publish_spec(handle, &null_label).0;
    let mut id = 0;
    let spec = good();
    // SAFETY: a null pointer is refused before any read or write
    let (null_spec, null_out) =
        unsafe { (publish(handle, ptr::null(), &mut id), publish(handle, &spec, ptr::null_mut())) };
    // SAFETY: a null state is refused before any read
    let null_state = unsafe { set(handle, 0, ptr::null()) };
    let no_control = ControlTable::set(handle, 0, true, "", true);

    assert_eq!(unknown_kind, AmmStatus::InvalidArgument);
    assert_eq!(short, AmmStatus::InvalidArgument);
    assert_eq!(null_text, AmmStatus::NullPointer);
    assert_eq!(
        (null_spec, null_out, null_state),
        (AmmStatus::NullPointer, AmmStatus::NullPointer, AmmStatus::NullPointer)
    );
    assert_eq!(no_control, AmmStatus::InvalidArgument);
    host.with_runtime(|runtime| assert!(runtime.manager().control_groups().is_empty()));
}

#[test]
fn the_controls_table_answers_disabled_after_the_tables_close() {
    let host = TestHost::new();
    let mod_one = client(&host, "late-control");
    let number = ControlTable::publish(mod_one.handle(), "record", AmmControlKind::Toggle);

    host.disable_tables();

    let spec = ControlTable::spec("other", "Other", AmmControlKind::Button);
    assert_eq!(ControlTable::publish_spec(mod_one.handle(), &spec).0, AmmStatus::Disabled);
    assert_eq!(ControlTable::set(mod_one.handle(), number, true, "", true), AmmStatus::Disabled);
}

#[test]
fn a_length_past_any_bound_is_refused_before_a_read_and_a_null_state_text_too() {
    let host = TestHost::new();
    let mod_one = client(&host, "long");
    let handle = mod_one.handle();
    let endless =
        AmmControlSpec { label_len: usize::MAX, ..ControlTable::spec("record", "Record", AmmControlKind::Toggle) };
    let refused = ControlTable::publish_spec(handle, &endless).0;
    let number = ControlTable::publish(handle, "record", AmmControlKind::Toggle);
    let set = ControlTable::table().set_control_state.unwrap_or_else(|| panic!("set_control_state"));
    let state = AmmControlState { text_len: 3, ..AmmControlState::blank() };
    // SAFETY: the state lives for the call, and its null text is refused before any read
    let null_text = unsafe { set(handle, number, &state) };

    assert_eq!(refused, AmmStatus::InvalidArgument);
    assert_eq!(null_text, AmmStatus::NullPointer);
}

#[test]
fn a_struct_of_a_later_minor_version_is_read_up_to_what_the_manager_knows() {
    #[repr(C)]
    struct LaterSpec {
        spec: AmmControlSpec,
        later: u64,
    }

    let host = TestHost::new();
    let mod_one = client(&host, "later");
    let mut later = LaterSpec { spec: ControlTable::spec("record", "Record", AmmControlKind::Toggle), later: 7 };
    later.spec.size = size_of::<LaterSpec>() as u32;
    let publish = ControlTable::table().publish_control.unwrap_or_else(|| panic!("publish_control"));
    let mut id = u16::MAX;

    // SAFETY: the larger struct holds the bytes its size declares, and it, its texts and the id live for the call
    let status = unsafe { publish(mod_one.handle(), std::ptr::from_ref(&later).cast(), &mut id) };

    assert_eq!((status, id, later.later), (AmmStatus::Ok, 0, 7));
}
