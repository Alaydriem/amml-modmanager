use amm_core::services::settings::{ChordText, SettingsSearch};
use amm_core::structs::descriptor::{
    ApplyMode, Capability, Chord, Descriptor, EnumOption, EnumStyle, FieldKind, KeyScope, KeybindDecl, ListItemField,
    SettingField, SettingsSection, ShowWhen,
};
use amm_core::structs::settings::{SearchGroup, SearchResults};

fn field(path: &str, label: &str, help: &str) -> SettingField {
    SettingField {
        path: path.into(),
        label: label.into(),
        help: help.into(),
        kind: FieldKind::Bool,
        default: hcl::Value::from(false),
        apply: ApplyMode::Live,
        show_when: None,
    }
}

fn section(title: &str, fields: Vec<SettingField>) -> SettingsSection {
    SettingsSection { id: title.into(), title: title.into(), fields }
}

fn chord(text: &str) -> Chord {
    ChordText::parse(text).unwrap_or_else(|| panic!("not a chord: {text}"))
}

fn keybind(label: &str, keys: &str) -> KeybindDecl {
    KeybindDecl {
        action: label.into(),
        label: label.into(),
        default_chord: chord(keys),
        capability: Capability::Hud,
        scope: KeyScope::Global,
        config_path: format!("keys.{label}"),
    }
}

fn descriptor(settings: Vec<SettingsSection>, keybinds: Vec<KeybindDecl>) -> Descriptor {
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
        keybinds,
        input_passthrough: Vec::new(),
        settings,
    }
}

// the title the panel gives the group of key binds
const TITLE: &str = "KEYBINDS";

fn search(descriptor: &Descriptor, text: &str) -> SearchResults {
    SettingsSearch::find(descriptor, |bind| bind.default_chord, |_| true, TITLE, text)
        .unwrap_or_else(|| panic!("no search for {text}"))
}

// the labels of the results, group by group, in their order
fn labels(descriptor: &Descriptor, results: &SearchResults) -> Vec<String> {
    let mut labels = Vec::new();
    for group in &results.groups {
        match group {
            SearchGroup::Settings { section, fields } => {
                let section = &descriptor.settings[*section];
                labels.extend(fields.iter().map(|at| format!("{}/{}", section.title, section.fields[*at].label)));
            }
            SearchGroup::Keybinds { actions } => {
                labels.extend(actions.iter().map(|at| format!("key/{}", descriptor.keybinds[*at].label)));
            }
        }
    }
    labels
}

fn found(descriptor: &Descriptor, text: &str) -> Vec<String> {
    labels(descriptor, &search(descriptor, text))
}

fn one_section(fields: Vec<SettingField>) -> Descriptor {
    descriptor(vec![section("Page", fields)], Vec::new())
}

#[test]
fn a_name_comes_before_a_help_text_and_its_section_comes_first() {
    let mod_ = descriptor(
        vec![
            section("World", vec![field("world.detail", "Detail", "Changes the size of a tile")]),
            section("Minimap", vec![field("mini.style", "Style", "Sets the size"), field("mini.size", "Size", "")]),
        ],
        Vec::new(),
    );

    assert_eq!(found(&mod_, "size"), ["Minimap/Size", "Minimap/Style", "World/Detail"]);
}

#[test]
fn a_whole_word_comes_before_a_start_and_a_start_before_an_inside() {
    let mod_ = one_section(vec![field("a", "Resize", ""), field("b", "Sizer", ""), field("c", "Size", "")]);

    assert_eq!(found(&mod_, "size"), ["Page/Size", "Page/Sizer", "Page/Resize"]);
}

#[test]
fn every_word_must_be_in_the_same_setting() {
    let mod_ = descriptor(
        vec![
            section("Minimap", vec![field("a", "Size", ""), field("b", "Shape", "")]),
            section("World", vec![field("c", "Size", ""), field("d", "Grid", "The size of the map grid")]),
        ],
        Vec::new(),
    );

    assert_eq!(found(&mod_, "map size"), ["Minimap/Size", "World/Grid"]);
}

#[test]
fn case_and_accents_do_not_matter() {
    let mod_ = one_section(vec![field("a", "Zoom", ""), field("b", "R\u{e9}glage", ""), field("c", "Cafe", "")]);

    assert_eq!(found(&mod_, "ZOOM"), ["Page/Zoom"]);
    assert_eq!(found(&mod_, "reglage"), ["Page/R\u{e9}glage"]);
    assert_eq!(found(&mod_, "caf\u{c9}"), ["Page/Cafe"]);
}

#[test]
fn a_short_word_is_found_only_at_the_start_of_a_word() {
    let mod_ = one_section(vec![field("a", "Rotate", "")]);

    assert_eq!(found(&mod_, "at"), Vec::<String>::new());
    assert_eq!(found(&mod_, "ro"), ["Page/Rotate"]);
    assert_eq!(found(&mod_, "tat"), ["Page/Rotate"]);
}

#[test]
fn one_typing_error_is_allowed_in_a_word_of_four_letters() {
    let mod_ = one_section(vec![field("a", "Margin", ""), field("b", "Shape", "")]);

    for typed in ["margni", "margn", "marrgin", "mergin", "amrgin"] {
        assert_eq!(found(&mod_, typed), ["Page/Margin"], "{typed}");
    }
    assert_eq!(found(&mod_, "mergen"), Vec::<String>::new());
}

#[test]
fn a_typing_error_is_not_looked_for_while_something_matches_exactly() {
    let mod_ = one_section(vec![field("a", "Margin", ""), field("b", "Border", "Not the margni")]);

    assert_eq!(found(&mod_, "margni"), ["Page/Border"]);
}

#[test]
fn a_word_of_less_than_four_letters_is_never_a_typing_error() {
    let mod_ = one_section(vec![field("a", "At", ""), field("b", "Map", "")]);

    assert_eq!(found(&mod_, "ar"), Vec::<String>::new());
    assert_eq!(found(&mod_, "mop"), Vec::<String>::new());
}

#[test]
fn in_one_place_an_error_in_a_whole_word_comes_before_one_in_the_start_of_a_word() {
    let mod_ = one_section(vec![field("a", "Watchers", ""), field("b", "Water", "")]);

    assert_eq!(found(&mod_, "watr"), ["Page/Water", "Page/Watchers"]);
}

#[test]
fn a_config_name_finds_its_setting() {
    let mod_ = one_section(vec![field("mini_map.size_ratio", "Scale", ""), field("world.size", "Extent", "")]);

    assert_eq!(found(&mod_, "size_ratio"), ["Page/Scale"]);
    assert_eq!(found(&mod_, "mini_map.size"), ["Page/Scale"]);
    assert_eq!(found(&mod_, "ratio"), ["Page/Scale"]);
}

#[test]
fn choices_and_the_fields_of_a_list_entry_are_searched() {
    let mut shape = field("shape", "Outline", "");
    shape.kind = FieldKind::Enum {
        options: vec![EnumOption { value: hcl::Value::from("r"), label: "Round".into() }],
        style: EnumStyle::Segmented,
    };
    let mut markers = field("markers", "Markers", "");
    markers.kind = FieldKind::List {
        add: "Add".into(),
        item: vec![ListItemField {
            name: "radius".into(),
            label: "Radius".into(),
            kind: FieldKind::Bool,
            default: hcl::Value::from(false),
            hint: None,
            row: None,
        }],
        summary: None,
    };
    let mod_ = one_section(vec![shape, markers]);

    assert_eq!(found(&mod_, "round"), ["Page/Outline"]);
    assert_eq!(found(&mod_, "radius"), ["Page/Markers"]);
}

#[test]
fn a_key_bind_is_found_by_its_name_and_its_present_keys() {
    let mod_ = descriptor(
        vec![section("Page", vec![field("a", "Grid", "")])],
        vec![keybind("Zoom in", "F3+H"), keybind("Zoom out", "J")],
    );

    assert_eq!(found(&mod_, "zoom"), ["key/Zoom in", "key/Zoom out"]);
    assert_eq!(found(&mod_, "f3"), ["key/Zoom in"]);
    assert_eq!(found(&mod_, "f3+h"), ["key/Zoom in"]);

    let rebound = chord("Ctrl+K");
    let Some(results) = SettingsSearch::find(&mod_, |_| rebound, |_| true, TITLE, "ctrl") else {
        panic!("no search for ctrl");
    };
    assert_eq!(labels(&mod_, &results), ["key/Zoom in", "key/Zoom out"]);
}

#[test]
fn key_binds_take_their_place_by_their_points() {
    let mod_ =
        descriptor(vec![section("Page", vec![field("a", "Grid", "Hidden on zoom")])], vec![keybind("Zoom in", "H")]);

    assert_eq!(found(&mod_, "zoom"), ["key/Zoom in", "Page/Grid"]);
}

#[test]
fn a_chord_setting_is_not_a_result() {
    let mut chord = field("keys.zoom", "Zoom key", "");
    chord.kind = FieldKind::Chord;
    let mod_ = one_section(vec![chord]);

    assert_eq!(found(&mod_, "zoom"), Vec::<String>::new());
}

#[test]
fn equal_points_keep_the_order_of_the_page() {
    let mod_ = descriptor(
        vec![
            section("First", vec![field("a", "Grid lines", ""), field("b", "Grid colour", "")]),
            section("Second", vec![field("c", "Grid width", "")]),
        ],
        vec![keybind("Grid key", "G")],
    );

    assert_eq!(found(&mod_, "grid"), ["First/Grid lines", "First/Grid colour", "Second/Grid width", "key/Grid key"]);
}

#[test]
fn blank_text_is_not_a_search() {
    let mod_ = one_section(vec![field("a", "Grid", "")]);

    for text in ["", "   ", "\t \n"] {
        assert_eq!(SettingsSearch::find(&mod_, |bind| bind.default_chord, |_| true, TITLE, text), None);
    }
}

#[test]
fn a_hidden_setting_is_replaced_by_the_setting_that_turns_it_on_once() {
    let rule = |on: &str| Some(ShowWhen { field: on.into(), equals: hcl::Value::from(true) });
    let mut width = field("grid.width", "Line width", "");
    width.show_when = rule("grid.on");
    let mut colour = field("grid.colour", "Line colour", "");
    colour.show_when = rule("grid.width");
    let mod_ = descriptor(
        vec![section("Grid", vec![field("grid.on", "Show line", "")]), section("Lines", vec![width, colour])],
        Vec::new(),
    );
    let visible = |setting: &SettingField| setting.show_when.is_none();

    for text in ["width", "colour", "line"] {
        let Some(results) = SettingsSearch::find(&mod_, |bind| bind.default_chord, visible, TITLE, text) else {
            panic!("no search for {text}");
        };

        assert_eq!(labels(&mod_, &results), ["Grid/Show line"], "{text}");
    }
}

#[test]
fn odd_text_gives_results_or_nothing() {
    let mod_ = one_section(vec![field("a", "Grid (lines)", "")]);
    let long = "a".repeat(64);

    for text in [long.as_str(), "\u{1f5fa}\u{fe0f}\u{1f600}", "()+._-", "\u{301}\u{301}x"] {
        assert_eq!(found(&mod_, text), Vec::<String>::new(), "{text}");
    }
    assert_eq!(found(&mod_, "   grid      lines   "), ["Page/Grid (lines)"]);
    assert_eq!(found(&mod_, "lines"), ["Page/Grid (lines)"]);
}

#[test]
fn with_a_typing_error_a_name_still_comes_before_a_help_text() {
    let mod_ = one_section(vec![field("a", "Scale", "Size of a waypoint"), field("b", "Waypoints", "")]);

    assert_eq!(found(&mod_, "waypiont"), ["Page/Waypoints", "Page/Scale"]);
}

#[test]
fn a_name_the_typed_words_cover_comes_first() {
    let mod_ = descriptor(
        vec![
            section("General", vec![field("a", "Map text size", "")]),
            section("Corner map", vec![field("b", "Marker scale", "Size of markers"), field("c", "Size", "")]),
            section("World map", vec![field("d", "Waypoint names", "")]),
            section("Waypoints", vec![field("e", "Waypoints", "")]),
        ],
        Vec::new(),
    );

    let by_size = ["Corner map/Size", "Corner map/Marker scale", "General/Map text size"];
    assert_eq!(found(&mod_, "size"), by_size);
    assert_eq!(found(&mod_, "map size"), by_size);
    assert_eq!(found(&mod_, "waypoint"), ["Waypoints/Waypoints", "World map/Waypoint names"]);
}

#[test]
fn a_name_is_covered_only_when_each_of_its_words_is_typed() {
    let mod_ = descriptor(
        vec![section("Page", vec![field("a", "Zoom step", ""), field("b", "Zoom (chunks)", "")])],
        vec![keybind("Zoom", "H")],
    );

    assert_eq!(found(&mod_, "zoom"), ["key/Zoom", "Page/Zoom step", "Page/Zoom (chunks)"]);
    assert_eq!(found(&mod_, "chu zoom"), ["Page/Zoom (chunks)"]);
}

#[test]
fn between_covered_names_the_points_decide() {
    let mod_ = descriptor(
        vec![
            section("First", vec![field("a", "Gridded", "")]),
            section("Second", vec![field("b", "Grid", "")]),
            section("Third", vec![field("c", "Grid lines", "")]),
        ],
        Vec::new(),
    );

    assert_eq!(found(&mod_, "grid"), ["Second/Grid", "First/Gridded", "Third/Grid lines"]);
}

#[test]
fn an_extra_letter_in_the_start_of_a_longer_word_is_forgiven() {
    let mod_ = descriptor(
        vec![section("Page", vec![field("a", "Margin", "")]), section("Waypoints", vec![field("b", "Name scale", "")])],
        Vec::new(),
    );

    for typed in ["marrg", "marrgi"] {
        assert_eq!(found(&mod_, typed), ["Page/Margin"], "{typed}");
    }
    assert_eq!(found(&mod_, "waypooint"), ["Waypoints/Name scale"]);
}

#[test]
fn a_plural_s_counts_as_the_whole_word_and_a_section_title_breaks_the_tie() {
    let mod_ = descriptor(
        vec![
            section("Corner map", vec![field("a", "Turn with the player", ""), field("b", "Player arrow", "")]),
            section("Players", vec![field("c", "Show players", ""), field("d", "Head size", "")]),
        ],
        Vec::new(),
    );

    let order =
        ["Players/Show players", "Players/Head size", "Corner map/Turn with the player", "Corner map/Player arrow"];
    for typed in ["player", "players"] {
        let results = found(&mod_, typed);
        assert_eq!(results.first().map(String::as_str), Some(order[0]), "{typed}: {results:?}");
        assert_eq!(results.len(), order.len(), "{typed}: {results:?}");
    }
}

#[test]
fn a_plural_name_is_covered_by_the_singular_and_the_other_way() {
    let mod_ = one_section(vec![field("a", "Other", "Two markers"), field("b", "Marker", "")]);
    let other = one_section(vec![field("a", "Other", "A marker"), field("b", "Markers", "")]);

    assert_eq!(found(&mod_, "markers"), ["Page/Marker", "Page/Other"]);
    assert_eq!(found(&other, "marker"), ["Page/Markers", "Page/Other"]);
}

#[test]
fn a_stand_in_for_a_hidden_setting_has_the_points_of_a_help_text() {
    let mut hidden = field("grid.width", "Width", "");
    hidden.show_when = Some(ShowWhen { field: "grid.on".into(), equals: hcl::Value::from(true) });
    let mod_ = descriptor(
        vec![
            section("First", vec![field("grid.on", "Show lines", ""), hidden]),
            section("Second", vec![field("b", "Border", "Its width")]),
            section("Third", vec![field("c", "Line width", "")]),
        ],
        Vec::new(),
    );
    let visible = |setting: &SettingField| setting.show_when.is_none();

    let results = SettingsSearch::find(&mod_, |bind| bind.default_chord, visible, TITLE, "width")
        .unwrap_or_else(|| panic!("no search"));

    assert_eq!(labels(&mod_, &results), ["Third/Line width", "First/Show lines", "Second/Border"]);
}

#[test]
fn the_title_of_the_key_bind_group_lists_the_key_binds() {
    let mod_ = descriptor(
        vec![section("Page", vec![field("a", "Grid", "")])],
        vec![keybind("Zoom in", "H"), keybind("Zoom out", "J")],
    );

    for typed in ["keybinds", "keybind", "KEYB"] {
        assert_eq!(found(&mod_, typed), ["key/Zoom in", "key/Zoom out"], "{typed}");
    }
}

#[test]
fn a_typing_error_is_also_forgiven_against_a_word_without_its_plural_s() {
    let mod_ = descriptor(
        vec![
            section("World map", vec![field("a", "Waypoint names", "")]),
            section("Waypoints", vec![field("b", "Waypoints", "")]),
        ],
        Vec::new(),
    );

    assert_eq!(found(&mod_, "waypooint"), ["Waypoints/Waypoints", "World map/Waypoint names"]);
}
