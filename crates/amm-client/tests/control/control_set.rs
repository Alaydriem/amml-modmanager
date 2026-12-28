use amm_abi::types::AmmStatus;
use amm_client::control::{ControlKind, ControlSet, ControlSpec, ControlState, ControlText};
use amm_client::test_support::{ControlUpdate, FakeConnection, FakeControlsTable, FakeTable};
use amm_core::structs::event::ModEvent;

use crate::support::AllocationCount;

static SPECS: [ControlSpec; 3] = [
    ControlSpec::new("record", "Record", ControlKind::Toggle),
    ControlSpec {
        icon: Some("<svg/>"),
        icon_on: Some("<svg id=\"up\"/>"),
        accent: Some("#FF8266"),
        ..ControlSpec::new("layer", "Layer", ControlKind::Stepper)
    },
    ControlSpec::new("shot", "Screenshot", ControlKind::Button),
];

// A connected link whose manager has the controls table
fn with_controls() -> FakeConnection {
    let connection = FakeTable::link_without_frame();
    let ctx = FakeTable::ctx_of(&connection.game, FakeTable::DESCRIPTOR);
    if let Err(error) = FakeControlsTable::provide(&ctx) {
        panic!("provide failed: {error}");
    }
    connection
}

fn published_ids() -> Vec<String> {
    FakeControlsTable::published().into_iter().map(|control| control.id).collect()
}

fn warnings(connection: &FakeConnection, text: &str) -> usize {
    connection.game.logs().iter().filter(|line| line.contains(text)).count()
}

#[test]
fn the_first_sync_publishes_each_control_and_sends_each_state() {
    let connection = with_controls();
    let mut set = ControlSet::new(&SPECS);
    let mut states = [ControlState::new(); 3];
    states[1] = ControlState { on: true, text: ControlText::new(format_args!("{}:{:02}", 12, 4)), available: false };

    set.sync(&connection.link, &states);

    let layer = FakeControlsTable::published().swap_remove(1);
    assert_eq!(published_ids(), ["record", "layer", "shot"]);
    assert_eq!(layer.label, "Layer");
    assert_eq!(layer.icon, "<svg/>");
    assert_eq!(layer.icon_on, "<svg id=\"up\"/>");
    assert_eq!(layer.accent, "#FF8266");
    let sent = FakeControlsTable::states();
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[1], ControlUpdate { id: 1, on: true, available: false, text: "12:04".to_owned() });
}

#[test]
fn an_unchanged_state_makes_no_call() {
    let connection = with_controls();
    let mut set = ControlSet::new(&SPECS);
    let mut states = [ControlState::new(); 3];
    set.sync(&connection.link, &states);
    let calls = FakeTable::calls();

    set.sync(&connection.link, &states);
    set.sync(&connection.link, &states);
    assert_eq!(FakeTable::calls(), calls);

    states[2].on = true;
    set.sync(&connection.link, &states);

    let sent = FakeControlsTable::states();
    assert_eq!(sent.len(), 4);
    assert_eq!(sent[3].id, 2);
    assert_eq!(FakeTable::calls().len(), calls.len() + 1);
}

#[test]
fn a_tick_with_nothing_changed_does_not_allocate() {
    let connection = with_controls();
    let mut set = ControlSet::new(&SPECS);
    let mut states = [ControlState::new(); 3];
    states[1].text = ControlText::new(format_args!("{}:{:02}", 12, 4));
    set.sync(&connection.link, &states);

    let before = AllocationCount::of_thread();
    for seconds in [4; 10] {
        states[1].text = ControlText::new(format_args!("{}:{seconds:02}", 12));
        set.sync(&connection.link, &states);
    }

    assert_eq!(AllocationCount::of_thread(), before);
}

#[test]
fn a_link_that_connects_late_publishes_then() {
    let game = FakeTable::game();
    let ctx = FakeTable::ctx_of(&game, FakeTable::DESCRIPTOR);
    let Ok(link) = amm_client::link::ManagerLink::start_without_frame(&ctx, FakeTable::DESCRIPTOR) else {
        panic!("start failed")
    };
    let mut set = ControlSet::new(&SPECS);
    set.sync(&link, &[ControlState::new(); 3]);
    assert!(FakeTable::calls().is_empty());

    assert_eq!(FakeTable::provide(&ctx), Ok(()));
    assert_eq!(FakeControlsTable::provide(&ctx), Ok(()));
    FakeTable::ready(&game);
    set.sync(&link, &[ControlState::new(); 3]);

    assert_eq!(published_ids(), ["record", "layer", "shot"]);
    drop(link);
}

#[test]
fn a_reconnect_publishes_again() {
    let first = with_controls();
    let mut set = ControlSet::new(&SPECS);
    let states = [ControlState::new(); 3];
    set.sync(&first.link, &states);

    FakeTable::gone(&first.game);
    set.sync(&first.link, &states);
    assert_eq!(FakeControlsTable::published().len(), 3, "no call to a manager that is gone");
    drop(first);
    let second = with_controls();
    set.sync(&second.link, &states);

    assert_eq!(FakeControlsTable::published().len(), 6);
    assert_eq!(FakeControlsTable::states().len(), 6);
}

#[test]
fn an_older_manager_is_no_error() {
    let connection = FakeTable::link_without_frame();
    let mut set = ControlSet::new(&SPECS);
    let mut states = [ControlState::new(); 3];

    for _ in 0..3 {
        states[0].on = !states[0].on;
        set.sync(&connection.link, &states);
    }

    assert_eq!(connection.link.publish_control(&SPECS[0]), Ok(None));
    assert!(FakeControlsTable::published().is_empty());
    assert!(FakeControlsTable::states().is_empty());
    assert_eq!(warnings(&connection, "no controls table"), 1);
}

#[test]
fn a_refused_control_is_logged_once_and_the_others_go_on() {
    let connection = with_controls();
    FakeControlsTable::refuse("layer");
    let mut set = ControlSet::new(&SPECS);
    let mut states = [ControlState::new(); 3];

    set.sync(&connection.link, &states);
    states[1].on = true;
    states[2].on = true;
    set.sync(&connection.link, &states);

    assert_eq!(published_ids(), ["record", "layer", "shot"]);
    let sent: Vec<u16> = FakeControlsTable::states().into_iter().map(|state| state.id).collect();
    assert_eq!(sent, [0, 1, 1]);
    assert_eq!(warnings(&connection, "refused a control"), 1);
}

#[test]
fn a_refused_state_is_logged_once_and_not_sent_again_until_it_changes() {
    let connection = with_controls();
    FakeTable::with(|state| state.control_state_status = AmmStatus::Disabled);
    let mut set = ControlSet::new(&SPECS);
    let mut states = [ControlState::new(); 3];

    set.sync(&connection.link, &states);
    set.sync(&connection.link, &states);
    assert_eq!(FakeControlsTable::states().len(), 3);
    states[0].on = true;
    set.sync(&connection.link, &states);

    assert_eq!(FakeControlsTable::states().len(), 4);
    assert_eq!(warnings(&connection, "refused the state"), 3, "once for each control");
}

#[test]
fn a_press_gives_the_index_of_its_control() {
    let mut connection = with_controls();
    FakeControlsTable::refuse("record");
    let mut set = ControlSet::new(&SPECS);
    set.sync(&connection.link, &[ControlState::new(); 3]);
    let Some(layer) = FakeControlsTable::id_of("layer") else { panic!("layer has no number") };

    FakeControlsTable::press(layer, -1);

    let events: Vec<ModEvent> = connection.link.events().collect();
    assert_eq!(events, [ModEvent::Control { control: layer.0, step: -1 }]);
    assert_eq!(set.action(layer), Some(1));
    assert_eq!(set.action(amm_client::control::ControlId(9)), None);
}

#[test]
fn one_id_twice_is_logged_once() {
    static TWICE: [ControlSpec; 3] = [
        ControlSpec::new("record", "Record", ControlKind::Toggle),
        ControlSpec::new("record", "Record again", ControlKind::Toggle),
        ControlSpec::new("shot", "Screenshot", ControlKind::Button),
    ];
    let connection = with_controls();
    let mut set = ControlSet::new(&TWICE);

    set.sync(&connection.link, &[ControlState::new(); 3]);
    set.sync(&connection.link, &[ControlState::new(); 3]);

    assert_eq!(warnings(&connection, "two controls have one id"), 1);
}

#[test]
fn a_publish_that_is_not_permitted_is_tried_again() {
    let connection = with_controls();
    FakeTable::with(|state| state.control_publish_status = AmmStatus::NotPermitted);
    let mut set = ControlSet::new(&SPECS);
    let states = [ControlState::new(); 3];
    set.sync(&connection.link, &states);
    let logged = connection.game.logs().len();
    set.sync(&connection.link, &states);
    set.sync(&connection.link, &states);
    assert_eq!(connection.game.logs().len(), logged, "no line for each tick");
    assert!(FakeControlsTable::states().is_empty());

    FakeTable::with(|state| state.control_publish_status = AmmStatus::Ok);
    set.sync(&connection.link, &states);

    assert_eq!(FakeControlsTable::states().len(), 3);
    assert!(set.action(amm_client::control::ControlId(0)).is_some());
}

#[test]
fn a_state_that_is_not_permitted_is_sent_again() {
    let connection = with_controls();
    FakeTable::with(|state| state.control_state_status = AmmStatus::NotPermitted);
    let mut set = ControlSet::new(&SPECS);
    let states = [ControlState::new(); 3];
    set.sync(&connection.link, &states);
    let logged = connection.game.logs().len();
    set.sync(&connection.link, &states);
    assert_eq!(connection.game.logs().len(), logged, "no line for each tick");
    assert_eq!(FakeControlsTable::states().len(), 6);

    FakeTable::with(|state| state.control_state_status = AmmStatus::Ok);
    set.sync(&connection.link, &states);
    set.sync(&connection.link, &states);

    assert_eq!(FakeControlsTable::states().len(), 9);
}
