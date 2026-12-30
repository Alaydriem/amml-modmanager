use amm_core::services::settings::SearchReveal;
use amm_core::structs::descriptor::{ApplyMode, Descriptor, FieldKind, SettingField, SettingsSection, ShowWhen};
use amm_core::structs::settings::{SearchGroup, SearchResults};

fn field(path: &str, switch: Option<&str>) -> SettingField {
    SettingField {
        path: path.into(),
        label: path.into(),
        help: String::new(),
        kind: FieldKind::Bool,
        default: hcl::Value::from(false),
        apply: ApplyMode::Live,
        show_when: switch.map(|on| ShowWhen { field: on.into(), equals: hcl::Value::from(true) }),
    }
}

// section 0: a switch, a setting it turns on, another setting; section 1: a setting, then one the switch turns on
fn descriptor() -> Descriptor {
    let section = |id: &str, fields| SettingsSection { id: id.into(), title: id.into(), fields };
    Descriptor {
        namespace: "test".into(),
        name: "m".into(),
        display_name: "M".into(),
        version: "1".into(),
        author: "a".into(),
        config_path: "config.hcl".into(),
        texture_budget_mb: None,
        texture_budget_count: None,
        claims: Vec::new(),
        keybinds: Vec::new(),
        input_passthrough: Vec::new(),
        settings: vec![
            section("a", vec![field("switch", None), field("near", Some("switch")), field("other", None)]),
            section("b", vec![field("plain", None), field("far", Some("switch"))]),
        ],
    }
}

fn settings(section: usize, fields: &[usize]) -> SearchGroup {
    SearchGroup::Settings { section, fields: fields.to_vec() }
}

fn revealed(kept: Vec<SearchGroup>, found: Vec<SearchGroup>) -> Vec<SearchGroup> {
    let mut kept = SearchResults { groups: kept };
    SearchReveal::add(&descriptor(), &mut kept, SearchResults { groups: found });
    kept.groups
}

#[test]
fn a_new_setting_goes_right_after_its_switch() {
    let groups = revealed(vec![settings(0, &[0, 2])], vec![settings(0, &[1, 0, 2])]);

    assert_eq!(groups, [settings(0, &[0, 1, 2])]);
}

#[test]
fn a_new_setting_of_another_section_gets_a_card_after_the_switch_card() {
    let keys = SearchGroup::Keybinds { actions: vec![0] };

    let groups = revealed(vec![settings(0, &[0]), keys.clone()], vec![settings(1, &[1])]);

    assert_eq!(groups, [settings(0, &[0]), settings(1, &[1]), keys]);
}

#[test]
fn nothing_is_taken_away_and_a_setting_with_no_switch_in_view_goes_to_the_end() {
    let groups = revealed(vec![settings(1, &[0])], vec![settings(0, &[2])]);

    assert_eq!(groups, [settings(1, &[0]), settings(0, &[2])]);
}
