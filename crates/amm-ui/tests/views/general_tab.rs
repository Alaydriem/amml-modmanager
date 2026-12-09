use amm_core::structs::frame::FrameInputData;
use amm_core::structs::mesh::MeshBuffers;
use amm_ui::model::{PanelAction, PanelModel, PanelTab};
use amm_ui::runtime::PanelRuntime;
use amm_ui::views::PanelLayout;
use amml_ui::font::FontSource;
use egui::{Pos2, Rect, vec2};

use crate::support::{DEMO, FourMods, MINIMAP_SETTINGS, PanelHarness, SERVERS};

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const DEMO_HELP: &str = "Also registers alaydriem-demo-b, which claims the camera exclusively, to show a suspension, a denial and a key clash";

fn input(time_secs: f64) -> FrameInputData<'static> {
    FrameInputData {
        width: WIDTH,
        height: HEIGHT,
        pixels_per_point: 1.0,
        time_secs,
        events: &[],
        allowed_layers: FrameInputData::LAYER_OVERLAY,
        input_flags: FrameInputData::ALLOW_POINTER | FrameInputData::ALLOW_KEYBOARD | FrameInputData::ALLOW_NAV_KEYS,
    }
}

// The right edge of the pane's content: text drawn past it crosses the panel edge.
fn content_right() -> f32 {
    PanelLayout::pane(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH as f32, HEIGHT as f32))).right()
}

// The right-most glyph vertex: glyphs sample the font atlas, fills sample the white pixel at uv (0, 0).
fn rightmost_glyph(out: &MeshBuffers) -> f32 {
    out.vertices.iter().filter(|vertex| vertex.uv != [0.0, 0.0]).map(|vertex| vertex.pos[0]).fold(0.0, f32::max)
}

// the panel on the minimap's General tab, with its full settings schema
fn minimap_general(mods: FourMods) -> PanelHarness {
    let minimap = mods.minimap;
    let mut harness = PanelHarness::new(mods, "");
    harness.controller.on_action(&PanelAction::Select(Some(minimap)));
    harness.controller.on_action(&PanelAction::SelectTab(PanelTab::General));
    harness.run();
    harness
}

#[test]
fn no_glyph_past_content_edge() {
    let long_help = format!("{DEMO_HELP}, and then some more words so it runs well past any card width at this size");
    let descriptor = DEMO.replace(DEMO_HELP, &long_help);
    let mut mods = FourMods::new(&descriptor);
    mods.manager.set_panel_open(true);
    let model = PanelModel::new(&mods.manager, "1.4.1", 0);
    let mut runtime = PanelRuntime::new(FontSource::BuiltIn, "", || None);
    runtime.controller_mut().on_action(&PanelAction::Select(Some(mods.minimap)));
    runtime.controller_mut().on_action(&PanelAction::SelectTab(PanelTab::General));
    let mut out = MeshBuffers::new();

    for frame in 0..3 {
        runtime.run(&input(f64::from(frame) / 60.0), &model, &mut out);
    }

    let right = rightmost_glyph(&out);
    assert!(right <= content_right(), "a glyph ends at {right}, past the content edge {}", content_right());
}

#[test]
fn typed_value_saves_a_draft() {
    let mods = FourMods::new(MINIMAP_SETTINGS);
    let minimap = mods.minimap;
    let mut harness = minimap_general(mods);
    let zoom = harness.text_rect("Zoom").unwrap_or_else(|| panic!("the Zoom row is painted"));
    // the zoom's number is the right-most number on the row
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
}

#[test]
fn changed_in_game_note_shows_the_value() {
    let mut mods = FourMods::new(MINIMAP_SETTINGS);
    let minimap = mods.minimap;
    mods.manager
        .edit_draft(minimap, "map.zoom", hcl::Value::from(2.0), 0)
        .unwrap_or_else(|error| panic!("the zoom edits: {error}"));
    mods.manager.set_setting(minimap, "map.zoom", "3.0", 0).unwrap_or_else(|error| panic!("the game sets it: {error}"));

    let harness = minimap_general(mods);

    assert!(harness.text_rect("Changed in game to 3.00x").is_some(), "no note in {:?}", harness.texts());
}

fn record(name: &str, port: i64) -> hcl::Value {
    let mut map = hcl::Map::new();
    map.insert("name".to_owned(), hcl::Value::from(name));
    map.insert("port".to_owned(), hcl::Value::from(port));
    for key in ["host", "tagline", "description", "background", "logo", "card"] {
        map.insert(key.to_owned(), hcl::Value::from(""));
    }
    hcl::Value::Object(map)
}

// the panel on the General tab of a mod with two server records
fn servers_general() -> (PanelHarness, amm_core::structs::registry::ModIndex) {
    let mut mods = FourMods::new(SERVERS);
    let servers = mods.minimap;
    let two = hcl::Value::Array(vec![record("First", 19132), record("Second", 25565)]);
    mods.manager.edit_draft(servers, "servers", two, 0).unwrap_or_else(|error| panic!("the list edits: {error}"));
    let mut harness = PanelHarness::new(mods, "");
    harness.controller.on_action(&PanelAction::Select(Some(servers)));
    harness.controller.on_action(&PanelAction::SelectTab(PanelTab::General));
    harness.run();
    (harness, servers)
}

#[test]
fn a_list_setting_shows_collapsed_records_and_opens_one_on_a_click() {
    let (mut harness, _) = servers_general();

    assert_eq!(harness.count("Add server"), 1);
    assert_eq!(harness.count("First"), 1);
    assert_eq!(harness.count("Second"), 1);
    assert_eq!(harness.count("Remove"), 0, "an editor is open in {:?}", harness.texts());
    let first = harness.text_rect("First").unwrap_or_else(|| panic!("the first record is painted"));

    harness.click(first.center());

    for word in ["Remove", "Name", "Address", "Port", "Tagline", "Description", "Images", "Replace"] {
        let expected = usize::from(word != "Replace");
        assert_eq!(harness.count(word), expected, "{word} in {:?}", harness.texts());
    }
    // the three image items are empty tiles
    assert_eq!(harness.count("Choose image"), 3);
    let second = harness.text_rect("Second").unwrap_or_else(|| panic!("the second record is painted"));

    harness.click(second.center());

    assert_eq!(harness.count("Remove"), 1, "one editor open in {:?}", harness.texts());
}

// scrolls the General tab's pane to its end, where the footer of a long open record is
fn scrolled_to_end(harness: &mut PanelHarness) {
    let over_pane = egui::pos2(1100.0, 600.0);
    harness.frame(vec![egui::Event::PointerMoved(over_pane)]);
    harness.frame(vec![egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -3000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    }]);
    for _ in 0..30 {
        harness.frame(Vec::new());
    }
}

#[test]
fn removing_a_record_edits_the_whole_list() {
    let (mut harness, servers) = servers_general();
    let second = harness.text_rect("Second").unwrap_or_else(|| panic!("the second record is painted"));
    harness.click(second.center());
    scrolled_to_end(&mut harness);
    let remove = harness.text_rect("Remove").unwrap_or_else(|| panic!("a Remove button is painted"));

    harness.click(remove.center());

    let left = hcl::Value::Array(vec![record("First", 19132)]);
    let edit = PanelAction::Edit { mod_index: servers, path: "servers".to_owned(), value: left };
    assert!(harness.actions.contains(&edit), "no list edit in {:?}", harness.actions);
}

#[test]
fn choosing_an_image_asks_the_host_for_a_pick_of_that_record_and_key() {
    let (mut harness, servers) = servers_general();
    let first = harness.text_rect("First").unwrap_or_else(|| panic!("the first record is painted"));
    harness.click(first.center());
    scrolled_to_end(&mut harness);
    let choose = harness.text_rect("Choose image").unwrap_or_else(|| panic!("a Choose image button is painted"));

    harness.click(choose.center());

    assert!(
        harness
            .pick_requests
            .iter()
            .any(|target| target.mod_index == servers && target.record == Some((0, "background".to_owned()))),
        "no pick in {:?}",
        harness.pick_requests
    );
}

#[test]
fn deleting_an_image_sets_its_key_to_no_image() {
    let dir = std::env::temp_dir().join("amm-ui-tests").join("minimap").join("images");
    std::fs::create_dir_all(&dir).unwrap_or_else(|error| panic!("the images folder: {error}"));
    image::RgbaImage::from_pixel(32, 18, image::Rgba([90, 60, 200, 255]))
        .save(dir.join("tile.png"))
        .unwrap_or_else(|error| panic!("the picture saves: {error}"));
    let mut mods = FourMods::new(SERVERS);
    let servers = mods.minimap;
    let mut with_picture = record("First", 19132);
    if let hcl::Value::Object(map) = &mut with_picture {
        map.insert("background".to_owned(), hcl::Value::from("tile.png"));
    }
    let list = hcl::Value::Array(vec![with_picture.clone()]);
    mods.manager.edit_draft(servers, "servers", list, 0).unwrap_or_else(|error| panic!("the list edits: {error}"));
    let mut harness = PanelHarness::new(mods, "");
    harness.open(servers, PanelTab::General);
    let first = harness.text_rect("First").unwrap_or_else(|| panic!("the record is painted"));
    harness.click(first.center());
    scrolled_to_end(&mut harness);
    let replace = harness.text_rect("Replace").unwrap_or_else(|| panic!("a Replace pill is painted"));

    // the delete pill sits right of the Replace pill, a pill gap and half the pill away
    harness.click(egui::pos2(replace.right() + 10.0 + 6.0 + 12.0, replace.center().y));

    let mut cleared = with_picture;
    if let hcl::Value::Object(map) = &mut cleared {
        map.insert("background".to_owned(), hcl::Value::from(""));
    }
    let edit =
        PanelAction::Edit { mod_index: servers, path: "servers".to_owned(), value: hcl::Value::Array(vec![cleared]) };
    assert!(harness.actions.contains(&edit), "no list edit in {:?}", harness.actions);
}

// the panel on the General tab of the servers fixture with its source mode set to `mode`
fn servers_with_mode(mode: &str) -> PanelHarness {
    let mut mods = FourMods::new(SERVERS);
    let servers = mods.minimap;
    mods.manager
        .edit_draft(servers, "source.mode", hcl::Value::from(mode), 0)
        .unwrap_or_else(|error| panic!("the mode edits: {error}"));
    let mut harness = PanelHarness::new(mods, "");
    harness.open(servers, PanelTab::General);
    harness
}

#[test]
fn a_show_when_field_hides_for_other_values() {
    let harness = servers_with_mode("list");

    assert!(harness.text_rect("Server list").is_some(), "no mode row in {:?}", harness.texts());
    assert!(harness.text_rect("Server list URL").is_none(), "the URL field shows in {:?}", harness.texts());
}

#[test]
fn a_show_when_field_shows_for_its_value() {
    let harness = servers_with_mode("url");

    assert!(harness.text_rect("Server list URL").is_some(), "no URL field in {:?}", harness.texts());
}

#[test]
fn a_show_when_section_keeps_the_apply_chip_the_changed_marker_and_the_game_note() {
    let descriptor = SERVERS.replacen("apply   = \"Live\"", "apply   = \"WorldReload\"", 1);
    let mut mods = FourMods::new(&descriptor);
    let servers = mods.minimap;
    mods.manager
        .edit_draft(servers, "source.mode", hcl::Value::from("url"), 0)
        .unwrap_or_else(|error| panic!("the mode edits: {error}"));
    mods.manager
        .set_setting(servers, "source.mode", "\"list\"", 0)
        .unwrap_or_else(|error| panic!("the game sets it: {error}"));
    let mut harness = PanelHarness::new(mods, "");
    harness.open(servers, PanelTab::General);

    assert!(harness.text_rect("Applies after world reload").is_some(), "no chip in {:?}", harness.texts());
    assert!(
        harness.texts().iter().any(|(text, _)| text.starts_with("Changed in game")),
        "no note in {:?}",
        harness.texts()
    );
}
