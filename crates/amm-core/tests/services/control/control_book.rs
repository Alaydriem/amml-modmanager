use std::path::Path;

use amm_core::config::ManagerConfig;
use amm_core::errors::ManagerError;
use amm_core::services::manager::ManagerService;
use amm_core::structs::control::ControlValue;
use amm_core::structs::descriptor::Capability;
use amm_core::structs::event::{KeybindPhase, ModEvent};
use amm_core::structs::registry::ModIndex;
use amml_hub_protocol::{ControlKind, ControlPress, ControlSpec};

const ID: &str = "@test/demo";

fn keybind(action: &str, label: &str, capability: &str, scope: &str) -> String {
    format!(
        "keybind \"{action}\" {{\n  label = \"{label}\"\n  default = \"M\"\n  capability = \"{capability}\"\n  scope = \"{scope}\"\n  config_path = \"keys.{action}\"\n}}\n\
         section \"keys_{action}\" {{\n  title = \"Keys\"\n  field \"keys.{action}\" {{\n    label = \"{label}\"\n    kind = \"chord\"\n    default = \"M\"\n    apply = \"Live\"\n  }}\n}}\n"
    )
}

fn descriptor(name: &str, extra: &str) -> String {
    format!(
        "namespace = \"test\"\nname = \"{name}\"\ndisplay_name = \"Demo\"\nversion = \"0.1.0\"\nauthor = \"A\"\nconfig_path = \"config.hcl\"\n\
         claim \"Hud\" {{\n  mode = \"Exclusive\"\n  reason = \"r\"\n}}\n{extra}"
    )
}

fn manager_with(config: ManagerConfig, extra: &str) -> (ManagerService, ModIndex) {
    let mut manager = ManagerService::new(config, None);
    let index = register(&mut manager, "demo", extra);
    (manager, index)
}

fn manager(extra: &str) -> (ManagerService, ModIndex) {
    manager_with(ManagerConfig::default(), extra)
}

fn register(manager: &mut ManagerService, name: &str, extra: &str) -> ModIndex {
    manager
        .register(&descriptor(name, extra), None, Path::new(name))
        .unwrap_or_else(|error| panic!("does not register: {error}"))
        .0
}

fn spec(id: &str, label: &str, kind: ControlKind) -> ControlSpec {
    ControlSpec {
        id: id.to_owned(),
        label: label.to_owned(),
        kind,
        icon: None,
        icon_on: None,
        accent: None,
        target: None,
    }
}

fn press(control: &str, step: i8) -> ControlPress {
    ControlPress { mod_id: ID.to_owned(), control: control.to_owned(), step }
}

fn events(manager: &mut ManagerService, index: ModIndex) -> Vec<ModEvent> {
    let mut out = [ModEvent::Enabled; 64];
    let count = manager.poll_events(index, &mut out);
    out[..count].to_vec()
}

fn labels(manager: &ManagerService) -> Vec<(String, String)> {
    manager
        .control_groups()
        .iter()
        .flat_map(|group| group.controls.iter().map(|control| (control.id.clone(), control.label.clone())))
        .collect()
}

#[test]
fn a_global_keybind_is_a_button_and_a_while_held_one_is_not() {
    let extra = keybind("zoom", "Zoom in", "Hud", "Global") + &keybind("fly", "Fly", "Hud", "WhileHeld");
    let (manager, _) = manager(&extra);
    let groups = manager.control_groups();
    assert_eq!(groups.len(), 1);
    assert_eq!((groups[0].mod_id.as_str(), groups[0].name.as_str()), (ID, "Demo"));
    assert_eq!(labels(&manager), [("zoom".to_owned(), "Zoom in".to_owned())]);
    assert_eq!(groups[0].controls[0].kind, ControlKind::Button);
}

#[test]
fn a_keybind_that_cannot_be_a_control_id_has_no_button() {
    let (manager, _) = manager(&keybind("Zoom-In", "Zoom in", "Hud", "Global"));
    assert!(manager.control_groups().is_empty());
}

#[test]
fn a_published_control_replaces_the_button_of_the_same_id() {
    let extra = keybind("zoom", "Zoom in", "Hud", "Global") + &keybind("cave", "Cave", "Hud", "Global");
    let (mut manager, index) = manager(&extra);
    let first = manager.publish_control(index, spec("zoom", "Zoom", ControlKind::Stepper));
    assert_eq!(labels(&manager), [("zoom".to_owned(), "Zoom".to_owned()), ("cave".to_owned(), "Cave".to_owned())]);
    let again = manager.publish_control(index, spec("zoom", "Zoom level", ControlKind::Stepper));
    assert_eq!(first, again);
    assert_eq!(labels(&manager)[0], ("zoom".to_owned(), "Zoom level".to_owned()));
}

#[test]
fn a_keybind_press_gives_pressed_then_released() {
    let extra = keybind("cave", "Cave", "Hud", "Global") + &keybind("zoom", "Zoom in", "Hud", "Global");
    let (mut manager, index) = manager(&extra);
    assert_eq!(manager.press_control(&press("zoom", 0)), Ok(()));
    assert_eq!(
        events(&mut manager, index),
        [
            ModEvent::Keybind { action: 1, phase: KeybindPhase::Pressed },
            ModEvent::Keybind { action: 1, phase: KeybindPhase::Released },
        ]
    );
}

#[test]
fn a_published_press_gives_one_control_event() {
    let (mut manager, index) = manager(&keybind("cave", "Cave", "Hud", "Global"));
    let first = manager.publish_control(index, spec("record", "Record", ControlKind::Toggle));
    let layer = manager.publish_control(index, spec("layer", "Layer", ControlKind::Stepper));
    assert_eq!((first, layer), (Ok(0), Ok(1)));
    assert_eq!(manager.press_control(&press("layer", -1)), Ok(()));
    assert_eq!(events(&mut manager, index), [ModEvent::Control { control: 1, step: -1 }]);
}

#[test]
fn a_step_that_does_not_fit_the_kind_is_refused() {
    let (mut manager, index) = manager(&keybind("cave", "Cave", "Hud", "Global"));
    assert!(manager.publish_control(index, spec("layer", "Layer", ControlKind::Stepper)).is_ok());
    assert!(manager.publish_control(index, spec("record", "Record", ControlKind::Toggle)).is_ok());
    for (control, step) in [("layer", 0), ("layer", 2), ("record", 1), ("cave", -1)] {
        assert_eq!(manager.press_control(&press(control, step)), Err(ManagerError::ControlStep), "{control} {step}");
    }
    assert!(events(&mut manager, index).is_empty());
}

#[test]
fn a_press_is_refused_when_disabled_blocked_or_unavailable() {
    let extra = keybind("cave", "Cave", "Hud", "Global");
    let (mut manager, index) = manager(&extra);
    let record = manager.publish_control(index, spec("record", "Record", ControlKind::Toggle)).unwrap_or(9);
    let off = ControlValue { on: false, text: None, available: false };
    assert_eq!(manager.set_control_state(index, record, off), Ok(true));
    assert_eq!(manager.press_control(&press("record", 0)), Err(ManagerError::ControlUnavailable));

    let other = register(&mut manager, "other", "");
    assert!(manager.acquire(other, Capability::Hud, 0).is_ok());
    events(&mut manager, index);
    assert_eq!(manager.press_control(&press("cave", 0)), Err(ManagerError::ControlUnavailable));
    assert!(events(&mut manager, index).is_empty());
    let cave = manager.control_states().into_iter().find(|state| state.control == "cave");
    assert_eq!(cave.map(|state| state.available), Some(false));

    manager.release(other, Capability::Hud);
    events(&mut manager, index);
    manager.set_enabled(index, false);
    events(&mut manager, index);
    assert_eq!(manager.press_control(&press("cave", 0)), Err(ManagerError::ControlUnavailable));
    assert!(events(&mut manager, index).is_empty());
    assert!(manager.control_groups().is_empty() && manager.control_states().is_empty());
}

#[test]
fn a_press_of_a_control_nobody_has_is_unknown() {
    let (mut manager, _) = manager(&keybind("cave", "Cave", "Hud", "Global"));
    assert_eq!(manager.press_control(&press("missing", 0)), Err(ManagerError::ControlUnknown));
    let elsewhere = ControlPress { mod_id: "@test/none".to_owned(), control: "cave".to_owned(), step: 0 };
    assert_eq!(manager.press_control(&elsewhere), Err(ManagerError::ControlUnknown));
}

#[test]
fn only_a_real_change_of_state_counts() {
    let (mut manager, index) = manager("");
    let record = manager.publish_control(index, spec("record", "Record", ControlKind::Toggle)).unwrap_or(9);
    let on = ControlValue { on: true, text: Some("12:41"), available: true };
    assert_eq!(manager.set_control_state(index, record, on), Ok(true));
    assert_eq!(manager.set_control_state(index, record, on), Ok(false));
    let state = &manager.control_states()[0];
    assert_eq!((state.on, state.text.as_deref()), (true, Some("12:41")));
    assert_eq!(manager.set_control_state(index, 5, on), Err(ManagerError::ControlUnknown));
}

#[test]
fn an_unregistered_mod_takes_its_controls_with_it() {
    let (mut manager, index) = manager("");
    assert!(manager.publish_control(index, spec("record", "Record", ControlKind::Toggle)).is_ok());
    manager.unregister(index);
    let again = register(&mut manager, "demo", "");
    assert_eq!(again, index);
    assert!(manager.control_groups().is_empty());
}

#[test]
fn the_33rd_control_is_refused() {
    let (mut manager, index) = manager("");
    for number in 0..32 {
        assert!(manager.publish_control(index, spec(&format!("c{number}"), "C", ControlKind::Button)).is_ok());
    }
    let refused = manager.publish_control(index, spec("c32", "C", ControlKind::Button));
    assert_eq!(refused, Err(ManagerError::ControlLimit));
    // a published id can still be published again
    assert_eq!(manager.publish_control(index, spec("c0", "D", ControlKind::Button)), Ok(0));
    assert_eq!(labels(&manager).len(), 32);
}

#[test]
fn the_limit_of_controls_follows_the_budget_and_stops_at_64() {
    let mut config = ManagerConfig::default();
    config.budgets.controls_per_mod = 500;
    assert_eq!(config.budgets.clamped().0.controls_per_mod, 64);
    config.budgets.controls_per_mod = 1;
    let (mut manager, index) = manager_with(config, "");
    assert!(manager.publish_control(index, spec("a", "A", ControlKind::Button)).is_ok());
    assert_eq!(manager.publish_control(index, spec("b", "B", ControlKind::Button)), Err(ManagerError::ControlLimit));
}

fn refused(spec: ControlSpec) -> Option<ManagerError> {
    let (mut manager, index) = manager("");
    manager.publish_control(index, spec).err()
}

#[test]
fn an_id_is_1_to_32_of_a_z_0_9_underscore() {
    assert_eq!(refused(spec(&"a".repeat(32), "A", ControlKind::Button)), None);
    for id in ["", "A", "a-b", "a:b", &"a".repeat(33)] {
        assert_eq!(refused(spec(id, "A", ControlKind::Button)), Some(ManagerError::ControlSpec("id")), "{id}");
    }
}

#[test]
fn a_label_is_1_to_40_characters() {
    assert_eq!(refused(spec("a", &"é".repeat(40), ControlKind::Button)), None);
    for label in ["", &"a".repeat(41)] {
        assert_eq!(refused(spec("a", label, ControlKind::Button)), Some(ManagerError::ControlSpec("label")));
    }
}

#[test]
fn a_state_text_is_at_most_16_characters() {
    let (mut manager, index) = manager("");
    let record = manager.publish_control(index, spec("record", "Record", ControlKind::Toggle)).unwrap_or(9);
    let fits = "é".repeat(16);
    let long = "a".repeat(17);
    let value = |text| ControlValue { on: false, text: Some(text), available: true };
    assert_eq!(manager.set_control_state(index, record, value(&fits)), Ok(true));
    assert_eq!(manager.set_control_state(index, record, value(&long)), Err(ManagerError::ControlState));
    assert_eq!(manager.control_states()[0].text.as_deref(), Some(fits.as_str()));
}

#[test]
fn an_accent_is_six_hex_digits_after_a_hash() {
    let with =
        |accent: &str| refused(ControlSpec { accent: Some(accent.to_owned()), ..spec("a", "A", ControlKind::Button) });
    assert_eq!(with("#FF8266"), None);
    for accent in ["FF8266", "#FFF", "#GG8266", "#FF82661", "#é8266"] {
        assert_eq!(with(accent), Some(ManagerError::ControlSpec("accent")), "{accent}");
    }
}

#[test]
fn each_icon_is_checked() {
    let bad = Some("<svg><script/></svg>".to_owned());
    let button = || spec("a", "A", ControlKind::Button);
    assert_eq!(refused(ControlSpec { icon: bad.clone(), ..button() }), Some(ManagerError::ControlSpec("icon")));
    assert_eq!(refused(ControlSpec { icon_on: bad, ..button() }), Some(ManagerError::ControlSpec("icon_on")));
}

#[test]
fn a_lease_of_another_mod_does_not_block_a_published_control() {
    let (mut manager, index) = manager(&keybind("cave", "Cave", "Hud", "Global"));
    assert!(manager.publish_control(index, spec("cave", "Cave", ControlKind::Toggle)).is_ok());
    let other = register(&mut manager, "other", "");
    assert!(manager.acquire(other, Capability::Hud, 0).is_ok());
    events(&mut manager, index);

    assert!(manager.control_states()[0].available);
    assert_eq!(manager.press_control(&press("cave", 0)), Ok(()));
    assert_eq!(events(&mut manager, index), [ModEvent::Control { control: 0, step: 0 }]);
}

#[test]
fn the_exclusive_input_holder_blocks_a_button() {
    let (mut manager, index) = manager(&keybind("cave", "Cave", "Hud", "Global"));
    let other = register(&mut manager, "other", "claim \"Input\" {\n  mode = \"Exclusive\"\n  reason = \"r\"\n}\n");
    manager.set_input_lease(other, true);
    events(&mut manager, index);

    assert!(!manager.control_states()[0].available);
    assert_eq!(manager.press_control(&press("cave", 0)), Err(ManagerError::ControlUnavailable));
    assert!(events(&mut manager, index).is_empty());
}

#[test]
fn a_button_works_again_after_the_lease_is_released() {
    let (mut manager, index) = manager(&keybind("cave", "Cave", "Hud", "Global"));
    let other = register(&mut manager, "other", "");
    assert!(manager.acquire(other, Capability::Hud, 0).is_ok());
    assert!(!manager.control_states()[0].available);
    manager.release(other, Capability::Hud);
    events(&mut manager, index);

    assert!(manager.control_states()[0].available);
    assert_eq!(manager.press_control(&press("cave", 0)), Ok(()));
}

#[test]
fn a_full_queue_drops_the_control_event() {
    let mut config = ManagerConfig::default();
    config.budgets.event_queue = 2;
    let (mut manager, index) = manager_with(config, "");
    assert!(manager.publish_control(index, spec("record", "Record", ControlKind::Toggle)).is_ok());
    events(&mut manager, index);

    for _ in 0..2 {
        assert_eq!(manager.press_control(&press("record", 0)), Ok(()));
    }
    assert!(manager.press_control(&press("record", 0)).is_err(), "a press that is dropped is not accepted");

    assert_eq!(events(&mut manager, index), [ModEvent::Control { control: 0, step: 0 }; 2]);
}

#[test]
fn a_button_press_needs_room_for_both_its_events() {
    let mut config = ManagerConfig::default();
    config.budgets.event_queue = 3;
    let (mut manager, index) = manager_with(config, &keybind("cave", "Cave", "Hud", "Global"));
    events(&mut manager, index);
    assert_eq!(manager.press_control(&press("cave", 0)), Ok(()));

    assert!(manager.press_control(&press("cave", 0)).is_err());

    assert_eq!(
        events(&mut manager, index),
        [
            ModEvent::Keybind { action: 0, phase: KeybindPhase::Pressed },
            ModEvent::Keybind { action: 0, phase: KeybindPhase::Released },
        ]
    );
}

#[test]
fn published_controls_come_before_the_buttons_in_the_order_of_publication() {
    let extra = keybind("cave", "Cave", "Hud", "Global")
        + &keybind("zoom", "Zoom in", "Hud", "Global")
        + &keybind("map", "Map", "Hud", "Global");
    let (mut manager, index) = manager(&extra);
    for id in ["record", "zoom", "layer"] {
        assert!(manager.publish_control(index, spec(id, id, ControlKind::Toggle)).is_ok());
    }

    let in_groups: Vec<String> = labels(&manager).into_iter().map(|(id, _)| id).collect();
    let in_states: Vec<String> = manager.control_states().into_iter().map(|state| state.control).collect();

    assert_eq!(in_groups, ["record", "zoom", "layer", "cave", "map"]);
    assert_eq!(in_states, in_groups);
}

#[test]
fn an_icon_file_past_one_mebibyte_of_text_is_not_kept() {
    // base64 makes 4 bytes of each 3, so this is the longest file whose text is 1 MiB
    let longest = 3 * 256 * 1024;
    let (mut manager, index) = manager(&keybind("cave", "Cave", "Hud", "Global"));
    let versions = manager.control_versions();
    let before = versions.catalog();

    assert!(manager.set_icon_file(index, Some(&vec![0; longest + 1])).is_ok());
    assert_eq!(versions.catalog(), before, "nothing is kept");
    assert_eq!(manager.control_groups()[0].icon_png, None);

    assert!(manager.set_icon_file(index, Some(&vec![0; longest])).is_ok());
    assert!(versions.catalog() > before);
    assert_eq!(manager.control_groups()[0].icon_png.as_ref().map(String::len), Some(1024 * 1024));
}

#[test]
fn a_group_name_is_cut_to_64_whole_characters() {
    let mut manager = ManagerService::new(ManagerConfig::default(), None);
    let text = descriptor("demo", &keybind("cave", "Cave", "Hud", "Global"))
        .replace("display_name = \"Demo\"", &format!("display_name = \"{}\"", "é".repeat(70)));
    manager.register(&text, None, Path::new("demo")).unwrap_or_else(|error| panic!("does not register: {error}"));

    assert_eq!(manager.control_groups()[0].name, "é".repeat(64));
}
