use amm_core::errors::ManagerError;
use amm_core::services::menu::MenuEntries;
use amm_core::structs::frame::MenuScreen;
use amm_core::structs::menu::{MenuBadge, MenuBadgeTone, MenuEntryId, MenuScreens};
use amm_core::structs::registry::ModIndex;

const DEJAVU: ModIndex = ModIndex(0);
const MINIMAP: ModIndex = ModIndex(1);

#[test]
fn ids_count_from_one_for_each_mod() {
    let mut entries = MenuEntries::new();

    let first = entries.add(DEJAVU, "Dejavu", "DV", MenuScreens::START);
    let second = entries.add(DEJAVU, "Capture", "CP", MenuScreens::PAUSE);
    let other = entries.add(MINIMAP, "Map", "MM", MenuScreens::START);

    assert_eq!(first.ok(), Some(MenuEntryId(1)));
    assert_eq!(second.ok(), Some(MenuEntryId(2)));
    assert_eq!(other.ok(), Some(MenuEntryId(1)));
}

#[test]
fn entries_for_pause_hide_start_only_entries() {
    let mut entries = MenuEntries::new();
    let _ = entries.add(DEJAVU, "Dejavu", "DV", MenuScreens::START);
    let _ = entries.add(MINIMAP, "Map", "MM", MenuScreens::BOTH);

    let start: Vec<&str> = entries.for_screen(MenuScreen::Start).map(|entry| entry.label.as_str()).collect();
    let pause: Vec<&str> = entries.for_screen(MenuScreen::Pause).map(|entry| entry.label.as_str()).collect();
    let none = entries.for_screen(MenuScreen::None).count();

    assert_eq!(start, ["Dejavu", "Map"]);
    assert_eq!(pause, ["Map"]);
    assert_eq!(none, 0);
}

#[test]
fn forget_drops_only_that_mods_entries() {
    let mut entries = MenuEntries::new();
    let _ = entries.add(DEJAVU, "Dejavu", "DV", MenuScreens::START);
    let _ = entries.add(MINIMAP, "Map", "MM", MenuScreens::START);

    entries.forget(DEJAVU);

    let left: Vec<&str> = entries.for_screen(MenuScreen::Start).map(|entry| entry.label.as_str()).collect();
    assert_eq!(left, ["Map"]);
    assert!(!entries.contains(DEJAVU, MenuEntryId(1)));
    assert!(entries.contains(MINIMAP, MenuEntryId(1)));
}

#[test]
fn fifth_entry_for_one_mod_is_refused() {
    let mut entries = MenuEntries::new();
    for _ in 0..MenuEntries::PER_MOD {
        assert!(entries.add(DEJAVU, "Entry", "E", MenuScreens::START).is_ok());
    }

    let fifth = entries.add(DEJAVU, "Entry", "E", MenuScreens::START);

    assert!(matches!(fifth, Err(ManagerError::MenuEntryLimit)));
}

#[test]
fn ninth_entry_in_total_is_refused() {
    let mut entries = MenuEntries::new();
    for slot in 0..2u8 {
        for _ in 0..MenuEntries::PER_MOD {
            assert!(entries.add(ModIndex(slot), "Entry", "E", MenuScreens::START).is_ok());
        }
    }

    let ninth = entries.add(ModIndex(2), "Entry", "E", MenuScreens::START);

    assert_eq!(MenuEntries::TOTAL, 8);
    assert!(matches!(ninth, Err(ManagerError::MenuEntryLimit)));
}

#[test]
fn long_label_long_mark_and_no_screen_are_refused() {
    let mut entries = MenuEntries::new();

    let label = entries.add(DEJAVU, &"x".repeat(MenuEntries::LABEL_MAX + 1), "DV", MenuScreens::START);
    let mark = entries.add(DEJAVU, "Dejavu", "DEJA", MenuScreens::START);
    let empty = entries.add(DEJAVU, "", "DV", MenuScreens::START);
    let screens = entries.add(DEJAVU, "Dejavu", "DV", MenuScreens::from_bits(0));

    for refused in [label, mark, empty, screens] {
        assert!(matches!(refused, Err(ManagerError::MenuEntry)));
    }
}

fn recording() -> Option<MenuBadge> {
    Some(MenuBadge { text: "Recording".to_owned(), tone: MenuBadgeTone::Danger })
}

fn look_of(entries: &MenuEntries, screen: MenuScreen) -> (String, Option<MenuBadge>) {
    let entry = entries.for_screen(screen).next().unwrap_or_else(|| panic!("an entry on {screen:?}"));
    (entry.detail.clone(), entry.badge.clone())
}

#[test]
fn a_new_entry_has_no_detail_and_no_badge() {
    let mut entries = MenuEntries::new();
    let _ = entries.add(DEJAVU, "Dejavu", "DV", MenuScreens::START);

    assert_eq!(look_of(&entries, MenuScreen::Start), (String::new(), None));
}

#[test]
fn update_stores_the_detail_and_the_badge_and_an_empty_update_clears_them() {
    let mut entries = MenuEntries::new();
    let id = entries.add(DEJAVU, "Dejavu", "DV", MenuScreens::START).unwrap_or_else(|error| panic!("{error}"));

    let set = entries.update(DEJAVU, id, "6 replays", recording());
    let after_set = look_of(&entries, MenuScreen::Start);
    let cleared = entries.update(DEJAVU, id, "", None);
    let after_clear = look_of(&entries, MenuScreen::Start);

    assert_eq!((set, cleared), (Ok(()), Ok(())));
    assert_eq!(after_set, ("6 replays".to_owned(), recording()));
    assert_eq!(after_clear, (String::new(), None));
}

#[test]
fn update_refuses_text_past_its_bound_and_keeps_the_look_it_had() {
    let mut entries = MenuEntries::new();
    let id = entries.add(DEJAVU, "Dejavu", "DV", MenuScreens::START).unwrap_or_else(|error| panic!("{error}"));
    let _ = entries.update(DEJAVU, id, "6 replays", recording());
    let long_badge = Some(MenuBadge { text: "x".repeat(MenuEntries::BADGE_MAX + 1), tone: MenuBadgeTone::Danger });
    let empty_badge = Some(MenuBadge { text: String::new(), tone: MenuBadgeTone::Danger });

    let long_detail = entries.update(DEJAVU, id, &"x".repeat(MenuEntries::DETAIL_MAX + 1), None);
    let long = entries.update(DEJAVU, id, "", long_badge);
    let empty = entries.update(DEJAVU, id, "", empty_badge);

    for refused in [long_detail, long, empty] {
        assert_eq!(refused, Err(ManagerError::MenuEntryStyle));
    }
    assert_eq!(look_of(&entries, MenuScreen::Start), ("6 replays".to_owned(), recording()));
}

#[test]
fn text_at_its_bound_is_taken() {
    let mut entries = MenuEntries::new();
    let id = entries.add(DEJAVU, "Dejavu", "DV", MenuScreens::START).unwrap_or_else(|error| panic!("{error}"));
    let badge = Some(MenuBadge { text: "é".repeat(MenuEntries::BADGE_MAX), tone: MenuBadgeTone::Accent });

    let result = entries.update(DEJAVU, id, &"é".repeat(MenuEntries::DETAIL_MAX), badge);

    assert_eq!(result, Ok(()));
}

#[test]
fn update_reaches_only_an_entry_the_mod_owns() {
    let mut entries = MenuEntries::new();
    let id = entries.add(DEJAVU, "Dejavu", "DV", MenuScreens::START).unwrap_or_else(|error| panic!("{error}"));

    let other_mod = entries.update(MINIMAP, id, "6 replays", None);
    let other_id = entries.update(DEJAVU, MenuEntryId(id.0 + 1), "6 replays", None);

    assert_eq!(other_mod, Err(ManagerError::MenuEntryUnknown));
    assert_eq!(other_id, Err(ManagerError::MenuEntryUnknown));
    assert_eq!(look_of(&entries, MenuScreen::Start), (String::new(), None));
}
