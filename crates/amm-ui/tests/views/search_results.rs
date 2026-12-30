use amm_core::structs::registry::ModIndex;
use amm_ui::model::{PanelAction, PanelController, PanelModel, PanelPage, PanelTab, RebindTarget};
use egui::{Key, Modifiers};

use crate::support::{FourMods, MINIMAP_SETTINGS, PanelHarness, SERVERS};

// the panel on the General tab of a mod with the descriptor `settings`
fn on_mod(settings: &str) -> (PanelHarness, ModIndex) {
    let mods = FourMods::new(settings);
    let index = mods.minimap;
    let mut harness = PanelHarness::new(mods, "");
    harness.open(index, PanelTab::General);
    (harness, index)
}

#[test]
fn typed_letters_show_only_the_matching_rows_and_hide_the_tabs() {
    let (mut harness, _) = on_mod(MINIMAP_SETTINGS);

    harness.search("zoom");

    assert_eq!(harness.controller.search_text(), "zoom");
    for shown in ["Zoom", "Map", "Blocks per map pixel", "KEYBINDS", "Zoom in", "Zoom out"] {
        assert!(harness.text_rect(shown).is_some(), "no {shown} in {:?}", harness.texts());
    }
    for hidden in ["Scan radius", "Chunk grid", "Toggle minimap", "Capabilities"] {
        assert!(harness.text_rect(hidden).is_none(), "{hidden} in {:?}", harness.texts());
    }
}

#[test]
fn an_emptied_field_brings_back_the_tab_that_was_open() {
    let (mut harness, index) = on_mod(MINIMAP_SETTINGS);
    harness.open(index, PanelTab::Keybinds);
    harness.search("grid");
    assert!(harness.text_rect("Cycle shadow style").is_none(), "no search: {:?}", harness.texts());

    harness.key(Key::A, Modifiers::COMMAND);
    harness.key(Key::Backspace, Modifiers::NONE);
    harness.run();

    assert_eq!(harness.controller.search_text(), "");
    assert_eq!(harness.controller.tab(), PanelTab::Keybinds);
    assert!(harness.text_rect("Capabilities").is_some(), "no tabs in {:?}", harness.texts());
    assert!(harness.text_rect("Cycle shadow style").is_some(), "no key binds in {:?}", harness.texts());
}

#[test]
fn the_header_and_the_field_stay_in_place_when_text_is_typed() {
    let (mut harness, _) = on_mod(MINIMAP_SETTINGS);
    let header = harness.text_rect("v0.1.0");
    let field = harness.search_rect().unwrap_or_else(|| panic!("a search field is drawn"));
    assert!(harness.text_rect("Search settings and keybinds").is_some(), "no hint in {:?}", harness.texts());

    harness.search("zoom");

    assert_eq!(harness.search_rect(), Some(field));
    assert_eq!(harness.text_rect("v0.1.0"), header);
}

#[test]
fn a_value_changed_in_the_results_sends_the_edit_of_the_general_tab_and_the_row_stays() {
    let (mut harness, minimap) = on_mod(MINIMAP_SETTINGS);
    harness.search("zoom");
    assert!(harness.text_rect("Capabilities").is_none(), "no results: {:?}", harness.texts());
    let zoom = harness.text_rect("Zoom").unwrap_or_else(|| panic!("the Zoom row is painted"));
    let number = harness
        .texts()
        .into_iter()
        .filter(|(text, rect)| {
            text.parse::<f64>().is_ok() && rect.bottom() > zoom.top() && rect.top() < zoom.bottom() + 40.0
        })
        .max_by(|a, b| a.1.right().total_cmp(&b.1.right()))
        .unwrap_or_else(|| panic!("the zoom value is painted"));

    harness.click(number.1.center());
    harness.type_and_enter("2.5");

    let edit = PanelAction::Edit { mod_index: minimap, path: "map.zoom".to_owned(), value: hcl::Value::from(2.5) };
    assert!(harness.actions.contains(&edit), "no zoom edit in {:?}", harness.actions);
    assert_eq!(harness.text_rect("Zoom"), Some(zoom));
}

#[test]
fn a_key_bind_in_the_results_starts_a_capture() {
    let (mut harness, minimap) = on_mod(MINIMAP_SETTINGS);
    harness.search("zoom out");
    let row = harness.text_rect("Zoom out").unwrap_or_else(|| panic!("the bind is painted"));

    harness.click(row.center());

    assert_eq!(harness.controller.rebinding(), Some(RebindTarget::Mod { mod_index: minimap, action: 3 }));
    assert_eq!(harness.controller.search_text(), "zoom out");
}

#[test]
fn the_field_takes_no_focus_by_itself_and_ctrl_f_gives_it() {
    let (mut harness, _) = on_mod(MINIMAP_SETTINGS);

    harness.frame(vec![egui::Event::Text("zoom".to_owned())]);
    harness.run();
    assert_eq!(harness.controller.search_text(), "");

    harness.search("zoom");
    assert_eq!(harness.controller.search_text(), "zoom");
}

#[test]
fn another_mod_another_page_and_a_closed_panel_clear_the_text() {
    let mods = FourMods::new(MINIMAP_SETTINGS);
    let (minimap, freecam) = (mods.minimap, mods.freecam);
    let leaving = [
        PanelAction::Select(Some(freecam)),
        PanelAction::Select(None),
        PanelAction::SelectTab(PanelTab::Keybinds),
        PanelAction::Close,
    ];
    let mut harness = PanelHarness::new(mods, "");
    for action in leaving {
        harness.open(minimap, PanelTab::General);
        harness.search("zoom");
        assert_eq!(harness.controller.search_text(), "zoom");

        harness.controller.on_action(&action);

        assert_eq!(harness.controller.search_text(), "", "after {action:?}");
    }

    harness.open(minimap, PanelTab::General);
    harness.search("zoom");
    harness.controller.on_action(&PanelAction::Select(Some(minimap)));
    assert_eq!(harness.controller.search_text(), "zoom", "the same mod keeps the text");
    harness.controller.show_page(PanelPage::ManagerSettings);
    assert_eq!(harness.controller.search_text(), "");
}

#[test]
fn a_mod_that_is_gone_leaves_no_results() {
    let (mut harness, minimap) = on_mod(MINIMAP_SETTINGS);
    harness.search("zoom");
    assert!(harness.text_rect("Capabilities").is_none(), "no results: {:?}", harness.texts());

    harness.mods.manager.unregister(minimap);
    harness.run();

    assert_eq!(harness.controller.search_text(), "");
    assert!(harness.text_rect("Zoom").is_none(), "results in {:?}", harness.texts());
}

#[test]
fn a_text_that_matches_nothing_says_so_with_the_text() {
    let (mut harness, _) = on_mod(MINIMAP_SETTINGS);

    harness.search("qqqqzz");

    assert_eq!(harness.count("No settings match"), 1, "{:?}", harness.texts());
    // the field and the banner
    assert_eq!(harness.count("qqqqzz"), 2, "{:?}", harness.texts());
}

#[test]
fn a_frame_where_nothing_changed_does_not_work_the_results_out_again() {
    let (mut harness, _) = on_mod(MINIMAP_SETTINGS);
    harness.search("zoom");
    let model = PanelModel::new(&harness.mods.manager, "1.4.1", 0);

    assert!(!harness.controller.update_search(&model, || "KEYBINDS".to_owned()));
    harness.controller.search("grid".to_owned());
    assert!(harness.controller.update_search(&model, || "KEYBINDS".to_owned()));
}

#[test]
fn the_text_holds_at_most_its_limit_of_characters() {
    let mut controller = PanelController::new();

    controller.search("\u{e9}".repeat(PanelController::SEARCH_LIMIT + 10));

    assert_eq!(controller.search_text().chars().count(), 64);
}

#[test]
fn a_hidden_setting_shows_when_its_switch_changes_and_the_used_row_does_not_move() {
    let (mut harness, servers) = on_mod(SERVERS);
    harness.search("url");
    assert!(harness.text_rect("Capabilities").is_none(), "no results: {:?}", harness.texts());
    let row = harness.text_rect("Server list").unwrap_or_else(|| panic!("the switch stands in"));
    assert!(harness.text_rect("Server list URL").is_none(), "hidden field in {:?}", harness.texts());
    let choice = harness.text_rect("From a URL").unwrap_or_else(|| panic!("the choice is painted"));

    harness.click(choice.center());
    let value = hcl::Value::from("url");
    let edit = PanelAction::Edit { mod_index: servers, path: "source.mode".to_owned(), value: value.clone() };
    assert!(harness.actions.contains(&edit), "no edit in {:?}", harness.actions);
    harness
        .mods
        .manager
        .edit_draft(servers, "source.mode", value, 0)
        .unwrap_or_else(|error| panic!("the mode edits: {error}"));
    harness.run();

    assert!(harness.text_rect("Server list URL").is_some(), "no URL field in {:?}", harness.texts());
    assert_eq!(harness.text_rect("Server list"), Some(row));
}

#[test]
fn a_list_in_the_results_works_as_on_the_general_tab() {
    let (mut harness, servers) = on_mod(SERVERS);
    harness.search("add server tagline");
    let add = harness.text_rect("Add server").unwrap_or_else(|| panic!("the list is painted: {:?}", harness.texts()));

    harness.click(add.center());

    assert!(
        harness.actions.iter().any(
            |action| matches!(action, PanelAction::Edit { mod_index, path, .. } if *mod_index == servers && path == "servers")
        ),
        "no list edit in {:?}",
        harness.actions
    );
}

#[test]
fn the_x_in_the_field_clears_the_text_and_brings_back_the_tabs() {
    let (mut harness, _) = on_mod(MINIMAP_SETTINGS);
    harness.search("zoom");
    let field = harness.search_rect().unwrap_or_else(|| panic!("a search field is drawn"));

    harness.click(egui::pos2(field.right() - 20.0, field.center().y));
    harness.run();

    assert_eq!(harness.controller.search_text(), "");
    assert!(harness.text_rect("Capabilities").is_some(), "no tabs in {:?}", harness.texts());
}

#[test]
fn ctrl_f_takes_the_focus_from_another_field() {
    let (mut harness, _) = on_mod(MINIMAP_SETTINGS);
    let zoom = harness.text_rect("Zoom").unwrap_or_else(|| panic!("the Zoom row is painted"));
    let number = harness
        .texts()
        .into_iter()
        .filter(|(text, rect)| {
            text.parse::<f64>().is_ok() && rect.bottom() > zoom.top() && rect.top() < zoom.bottom() + 40.0
        })
        .max_by(|a, b| a.1.right().total_cmp(&b.1.right()))
        .unwrap_or_else(|| panic!("the zoom value is painted"));
    harness.click(number.1.center());

    harness.search("grid");

    assert_eq!(harness.controller.search_text(), "grid");
}

#[test]
fn a_switch_changed_by_the_game_reveals_the_hidden_setting() {
    let (mut harness, servers) = on_mod(SERVERS);
    harness.search("url");
    assert!(harness.text_rect("Server list URL").is_none(), "hidden field in {:?}", harness.texts());

    harness
        .mods
        .manager
        .set_setting(servers, "source.mode", "\"url\"", 0)
        .unwrap_or_else(|error| panic!("the game sets it: {error}"));
    harness.run();

    assert!(harness.text_rect("Server list URL").is_some(), "no URL field in {:?}", harness.texts());
}
