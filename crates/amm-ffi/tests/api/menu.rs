use amm_abi::types::{AmmEventKind, AmmMenuBadgeTone, AmmMenuStyle, AmmStatus};
use amm_core::services::menu::MenuEntries;
use amm_core::structs::frame::MenuScreen;
use amm_core::structs::menu::MenuBadgeTone;
use amm_core::traits::AbiSized;

use crate::support::{Descriptors, TestClient, TestHost, TestMesh};

fn register_entry(client: &TestClient, label: &str, mark: &str, screens: u8) -> Result<u16, AmmStatus> {
    let register = TestHost::core_table().register_menu_entry.unwrap_or_else(|| panic!("register_menu_entry"));
    let mut id = 0u16;
    // SAFETY: the label, the mark and the out id live for the call
    let status =
        unsafe { register(client.handle(), label.as_ptr(), label.len(), mark.as_ptr(), mark.len(), screens, &mut id) };
    if status == AmmStatus::Ok { Ok(id) } else { Err(status) }
}

#[test]
fn register_menu_entry_gives_ids_from_one() {
    let host = TestHost::new();
    let client = TestClient::register(&host, &Descriptors::overlay("menu-ids"), TestMesh::triangle());

    let first = register_entry(&client, "Dejavu", "DV", 1);
    let second = register_entry(&client, "Capture", "CP", 2);

    assert_eq!(first, Ok(1));
    assert_eq!(second, Ok(2));
}

#[test]
fn register_menu_entry_refuses_bad_text_and_a_null_out_pointer() {
    let host = TestHost::new();
    let client = TestClient::register(&host, &Descriptors::overlay("menu-bad"), TestMesh::triangle());
    let register = TestHost::core_table().register_menu_entry.unwrap_or_else(|| panic!("register_menu_entry"));

    let long_mark = register_entry(&client, "Dejavu", "DEJA", 1);
    let no_screen = register_entry(&client, "Dejavu", "DV", 0);
    // SAFETY: the label and the mark live for the call; the out pointer is null on purpose
    let null_out =
        unsafe { register(client.handle(), "Dejavu".as_ptr(), 6, "DV".as_ptr(), 2, 1, std::ptr::null_mut()) };

    assert_eq!(long_mark, Err(AmmStatus::InvalidArgument));
    assert_eq!(no_screen, Err(AmmStatus::InvalidArgument));
    assert_eq!(null_out, AmmStatus::NullPointer);
}

#[test]
fn old_client_never_sees_menu_entry_events() {
    let host = TestHost::new();
    let client = TestClient::register(&host, &Descriptors::overlay("menu-old"), TestMesh::triangle());
    let _ = client.poll();

    for now in 0..3 {
        host.frame_with(now, 1);
    }

    assert!(client.poll().iter().all(|event| event.kind != AmmEventKind::MenuEntryClicked));
}

// A style whose texts are `detail` and `badge`; the strings must outlive the style
fn style(detail: &str, badge: &str, tone: u32) -> AmmMenuStyle {
    let mut style = AmmMenuStyle::blank();
    style.badge_tone = tone;
    style.detail = detail.as_ptr();
    style.detail_len = detail.len();
    style.badge = badge.as_ptr();
    style.badge_len = badge.len();
    style
}

fn update(client: &TestClient, id: u16, style: *const AmmMenuStyle) -> AmmStatus {
    let update = TestHost::menu_table().update_menu_entry.unwrap_or_else(|| panic!("update_menu_entry"));
    // SAFETY: the style is null on purpose or lives, with its texts, for the call
    unsafe { update(client.handle(), id, style) }
}

// (detail, badge text, badge tone) of the first entry the manager holds
fn look(host: &TestHost) -> (String, Option<(String, MenuBadgeTone)>) {
    let mut look = (String::new(), None);
    host.with_runtime(|runtime| {
        let entry = runtime.manager().menu_entries().for_screen(MenuScreen::Start).next();
        if let Some(entry) = entry {
            look = (entry.detail.clone(), entry.badge.as_ref().map(|badge| (badge.text.clone(), badge.tone)));
        }
    });
    look
}

fn entry_client(host: &TestHost, name: &str) -> TestClient {
    let client = TestClient::register(host, &Descriptors::overlay(name), TestMesh::triangle());
    assert_eq!(register_entry(&client, "Dejavu", "DV", 1), Ok(1));
    client
}

#[test]
fn update_menu_entry_sets_the_detail_and_the_badge_of_the_entry() {
    let host = TestHost::new();
    let client = entry_client(&host, "menu-update");
    let (detail, badge) = ("6 replays", "Recording");
    let style = style(detail, badge, AmmMenuBadgeTone::Danger as u32);

    let status = update(&client, 1, &style);

    assert_eq!(status, AmmStatus::Ok);
    assert_eq!(look(&host), ("6 replays".to_owned(), Some(("Recording".to_owned(), MenuBadgeTone::Danger))));
}

#[test]
fn update_menu_entry_with_no_text_clears_the_look() {
    let host = TestHost::new();
    let client = entry_client(&host, "menu-clear");
    let set = style("6 replays", "Recording", AmmMenuBadgeTone::Danger as u32);
    assert_eq!(update(&client, 1, &set), AmmStatus::Ok);
    let mut blank = AmmMenuStyle::blank();
    blank.badge_tone = AmmMenuBadgeTone::Danger as u32;

    let status = update(&client, 1, &blank);

    assert_eq!(status, AmmStatus::Ok);
    assert_eq!(look(&host), (String::new(), None));
}

#[test]
fn update_menu_entry_refuses_bad_input_and_keeps_the_look() {
    let host = TestHost::new();
    let client = entry_client(&host, "menu-refuse");
    let good = style("6 replays", "Recording", AmmMenuBadgeTone::Danger as u32);
    assert_eq!(update(&client, 1, &good), AmmStatus::Ok);
    let long = "x".repeat(MenuEntries::DETAIL_MAX + 1);
    let mut small = good;
    small.size = AmmMenuStyle::BASE_SIZE as u32 - 8;
    let bad_utf8 = [0xFFu8, 0xFE];
    let mut not_text = AmmMenuStyle::blank();
    not_text.detail = bad_utf8.as_ptr();
    not_text.detail_len = bad_utf8.len();

    let null = update(&client, 1, std::ptr::null());
    let too_small = update(&client, 1, &small);
    let bad_tone = update(&client, 1, &style("", "Recording", 99));
    let too_long = update(&client, 1, &style(&long, "", 0));
    let unknown = update(&client, 7, &good);
    let utf8 = update(&client, 1, &not_text);

    assert_eq!(
        [null, too_small, bad_tone, too_long, unknown, utf8],
        [
            AmmStatus::NullPointer,
            AmmStatus::InvalidArgument,
            AmmStatus::InvalidArgument,
            AmmStatus::InvalidArgument,
            AmmStatus::InvalidArgument,
            AmmStatus::InvalidArgument,
        ]
    );
    assert_eq!(look(&host), ("6 replays".to_owned(), Some(("Recording".to_owned(), MenuBadgeTone::Danger))));
}

#[test]
fn update_menu_entry_ignores_the_tone_when_there_is_no_badge() {
    let host = TestHost::new();
    let client = entry_client(&host, "menu-tone-ignored");

    let status = update(&client, 1, &style("6 replays", "", 99));

    assert_eq!(status, AmmStatus::Ok);
    assert_eq!(look(&host), ("6 replays".to_owned(), None));
}

/// A mod built for a later minor sends a longer style: the manager reads the fields it knows and ignores the rest.
#[test]
fn update_menu_entry_reads_the_prefix_of_a_longer_style() {
    #[repr(C)]
    struct Newer {
        style: AmmMenuStyle,
        later_field: u64,
    }
    let host = TestHost::new();
    let client = entry_client(&host, "menu-newer");
    let mut newer = Newer { style: style("6 replays", "", 0), later_field: u64::MAX };
    newer.style.size = size_of::<Newer>() as u32;

    let status = update(&client, 1, &newer.style);

    assert_eq!(status, AmmStatus::Ok);
    assert_eq!(look(&host).0, "6 replays");
}

#[test]
fn update_menu_entry_after_disable_gives_disabled() {
    let host = TestHost::new();
    let client = entry_client(&host, "menu-late");
    host.disable_tables();

    let status = update(&client, 1, &style("6 replays", "", 0));

    assert_eq!(status, AmmStatus::Disabled);
}
