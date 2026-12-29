use amm_abi::types::{AmmControlState, AmmStatus};
use amm_client::control::{ControlId, ControlKind, ControlSpec, ControlState};
use amm_client::test_support::{FakeConnection, FakeControlsTable, FakeTable};
use amm_core::errors::LinkError;
use amm_core::traits::AbiSized;

fn connected() -> FakeConnection {
    let connection = FakeTable::link_without_frame();
    let ctx = FakeTable::ctx_of(&connection.game, FakeTable::DESCRIPTOR);
    if let Err(error) = FakeControlsTable::provide(&ctx) {
        panic!("provide failed: {error}");
    }
    connection
}

fn spec() -> ControlSpec {
    ControlSpec::new("record", "Record", ControlKind::Toggle)
}

fn text(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

// SVG text of `bytes` bytes
fn svg(bytes: usize) -> &'static str {
    text(format!("<svg{}", " ".repeat(bytes - 4)))
}

fn refused(status: AmmStatus) -> LinkError {
    LinkError::Status(status as i32)
}

#[test]
fn a_control_with_each_field_at_its_limit_is_accepted() {
    let connection = connected();
    let at_limit = ControlSpec {
        id: "abcdefghijklmnopqrstuvwxyz_01234",
        label: text("é".repeat(40)),
        icon: Some(svg(8 * 1024)),
        icon_on: Some(svg(8 * 1024)),
        accent: Some("#09afAF"),
        ..spec()
    };

    let published = connection.link.publish_control(&at_limit);
    let shortest = connection.link.publish_control(&ControlSpec { id: "a", label: "b", ..spec() });

    assert_eq!(published, Ok(Some(ControlId(0))));
    assert_eq!(shortest, Ok(Some(ControlId(1))));
}

#[test]
fn a_control_with_a_field_past_its_limit_is_refused() {
    let connection = connected();
    let bad = [
        ControlSpec { id: "", ..spec() },
        ControlSpec { id: "abcdefghijklmnopqrstuvwxyz_012345", ..spec() },
        ControlSpec { id: "Record", ..spec() },
        ControlSpec { id: "re-cord", ..spec() },
        ControlSpec { label: "", ..spec() },
        ControlSpec { label: text("é".repeat(41)), ..spec() },
        ControlSpec { icon: Some(svg(8 * 1024 + 1)), ..spec() },
        ControlSpec { icon: Some("<?xml?><svg/>"), ..spec() },
        ControlSpec { icon: Some("<svg><SCRIPT/></svg>"), ..spec() },
        ControlSpec { icon_on: Some("<svg><a href=\"x\"/></svg>"), ..spec() },
        ControlSpec { icon_on: Some(svg(8 * 1024 + 1)), ..spec() },
        ControlSpec { accent: Some("#12345"), ..spec() },
        ControlSpec { accent: Some("#1234567"), ..spec() },
        ControlSpec { accent: Some("1234567"), ..spec() },
        ControlSpec { accent: Some("#12345g"), ..spec() },
    ];

    for (case, spec) in bad.iter().enumerate() {
        let published = connection.link.publish_control(spec);
        assert_eq!(published, Err(refused(AmmStatus::InvalidArgument)), "case {case}");
    }

    assert_eq!(FakeControlsTable::id_of("record"), None);
}

#[test]
fn a_mod_has_at_most_32_controls_and_an_id_published_again_is_not_one_more() {
    let connection = connected();
    let publish = |number: usize| {
        let id = text(format!("control_{number}"));
        connection.link.publish_control(&ControlSpec { id, ..spec() })
    };
    for number in 0..32 {
        assert_eq!(publish(number), Ok(Some(ControlId(number as u16))));
    }

    assert_eq!(publish(32), Err(refused(AmmStatus::QueueFull)));
    assert_eq!(publish(7), Ok(Some(ControlId(7))));
}

#[test]
fn a_state_text_of_17_characters_is_refused() {
    let connection = connected();
    assert_eq!(connection.link.publish_control(&spec()), Ok(Some(ControlId(0))));
    let handle = FakeTable::with(|state| state.handle);
    let Some(set_control_state) = FakeControlsTable::TABLE.set_control_state else { panic!("no slot") };
    // A link cuts a longer text, so the table is called as a C++ mod calls it
    let set = |text: &str| {
        let mut state = AmmControlState::blank();
        (state.text, state.text_len) = (text.as_ptr(), text.len());
        // SAFETY: the state and its text live for the call
        unsafe { set_control_state(handle, 0, &state) }
    };

    assert_eq!(set(&"é".repeat(16)), AmmStatus::Ok);
    assert_eq!(set(&"é".repeat(17)), AmmStatus::InvalidArgument);
}

#[test]
fn a_state_for_a_number_the_mod_has_no_control_for_is_refused() {
    let connection = connected();
    assert_eq!(connection.link.publish_control(&spec()), Ok(Some(ControlId(0))));

    assert_eq!(connection.link.set_control_state(ControlId(0), &ControlState::new()), Ok(()));
    assert_eq!(
        connection.link.set_control_state(ControlId(1), &ControlState::new()),
        Err(refused(AmmStatus::InvalidArgument))
    );
}
