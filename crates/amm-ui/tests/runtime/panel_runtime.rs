use amm_core::structs::descriptor::{Capability, Chord};
use amm_core::structs::frame::{FrameInputData, MenuScreen, UiEvent, UiEventKind};
use amm_core::structs::mesh::MeshBuffers;
use amm_ui::model::{PanelAction, PanelModel, PanelPage, PanelTab, RebindTarget};
use amm_ui::runtime::PanelRuntime;
use amml_ui::font::FontSource;

use crate::support::{FourMods, IconFixture, MINIMAP, MINIMAP_SETTINGS, PanelHarness};

const VERTEX_BUDGET: usize = 262_144;
const FRAMES_PER_VIEW: u32 = 3;

fn input(time_secs: f64) -> FrameInputData<'static> {
    input_with(time_secs, &[])
}

fn input_with(time_secs: f64, events: &[UiEvent]) -> FrameInputData<'_> {
    FrameInputData {
        width: 1920,
        height: 1080,
        pixels_per_point: 1.0,
        time_secs,
        events,
        allowed_layers: FrameInputData::LAYER_OVERLAY,
        input_flags: FrameInputData::ALLOW_POINTER | FrameInputData::ALLOW_KEYBOARD | FrameInputData::ALLOW_NAV_KEYS,
    }
}

// Every page and tab the panel can show, as the actions that reach it.
fn views(mods: &FourMods) -> Vec<Vec<PanelAction>> {
    let mut views = Vec::new();
    for index in [mods.minimap, mods.freecam, mods.levels, mods.dejavu] {
        for tab in [PanelTab::General, PanelTab::Keybinds, PanelTab::Capabilities] {
            views.push(vec![PanelAction::Select(Some(index)), PanelAction::SelectTab(tab)]);
        }
    }
    views.push(vec![PanelAction::Select(None)]);
    views
}

fn render_every_view(minimap: &str) {
    let mut mods = FourMods::new(minimap);
    mods.manager
        .acquire(mods.dejavu, Capability::Camera, 0)
        .unwrap_or_else(|error| panic!("dejavu acquires the camera: {error}"));
    mods.manager
        .acquire(mods.freecam, Capability::Camera, 0)
        .unwrap_or_else(|error| panic!("freecam asks for the camera: {error}"));
    mods.manager
        .acquire(mods.minimap, Capability::Hud, 0)
        .unwrap_or_else(|error| panic!("minimap acquires the hud: {error}"));
    mods.manager.set_panel_open(true);
    let mut runtime = PanelRuntime::new(FontSource::Embedded, "", || None);
    let mut out = MeshBuffers::new();
    let mut frame = 0.0;
    let mut largest = 0;
    let views = views(&mods);
    let model = PanelModel::new(&mods.manager, "1.4.1", 100);
    let mut render = |runtime: &mut PanelRuntime, out: &mut MeshBuffers| {
        for _ in 0..FRAMES_PER_VIEW {
            frame += 1.0 / 60.0;
            runtime.run(&input(frame), &model, out);
            largest = largest.max(out.vertex_count());
            assert!(out.vertex_count() > 0, "the panel draws something");
        }
    };
    for actions in &views {
        for action in actions {
            runtime.controller_mut().on_action(action);
        }
        render(&mut runtime, &mut out);
    }
    for page in [PanelPage::ManagerSettings, PanelPage::Keybinds] {
        runtime.controller_mut().show_page(page);
        render(&mut runtime, &mut out);
    }
    runtime.controller_mut().on_action(&PanelAction::Close);
    render(&mut runtime, &mut out);
    assert!(largest < VERTEX_BUDGET, "the largest view has {largest} vertices");
}

#[test]
fn each_view_renders_four_mods_within_the_vertex_budget() {
    render_every_view(MINIMAP);
}

#[test]
fn each_view_renders_a_full_settings_schema_within_the_vertex_budget() {
    render_every_view(MINIMAP_SETTINGS);
}

#[test]
fn a_lost_texture_set_sends_the_full_font_atlas_again() {
    let mut mods = FourMods::new(MINIMAP);
    mods.manager.set_panel_open(true);
    let model = PanelModel::new(&mods.manager, "1.4.1", 0);
    let mut runtime = PanelRuntime::new(FontSource::BuiltIn, "", || None);
    let mut out = MeshBuffers::new();
    runtime.run(&input(0.0), &model, &mut out);
    runtime.run(&input(0.1), &model, &mut out);
    let before = out.deltas.iter().filter(|delta| delta.full).count();

    runtime.textures_lost();
    runtime.run(&input(0.2), &model, &mut out);

    assert_eq!(before, 0);
    assert!(out.deltas.iter().any(|delta| delta.full));
}

// The vertices of a frame that shows a denied toast. The toast's words are messages, so a pseudo-locale draws
// more glyphs than English. `prepare` runs on the runtime before the frame.
fn toast_vertices(locale: &str, prepare: impl FnOnce(&mut PanelRuntime)) -> usize {
    let mut mods = FourMods::new(MINIMAP);
    mods.manager
        .acquire(mods.dejavu, Capability::Camera, 0)
        .unwrap_or_else(|error| panic!("dejavu acquires the camera: {error}"));
    mods.manager
        .acquire(mods.freecam, Capability::Camera, 0)
        .unwrap_or_else(|error| panic!("freecam asks for the camera: {error}"));
    let model = PanelModel::new(&mods.manager, "1.4.1", 100);
    let mut runtime = PanelRuntime::new(FontSource::BuiltIn, locale, || None);
    let mut out = MeshBuffers::new();
    runtime.run(&input(0.0), &model, &mut out);
    prepare(&mut runtime);
    runtime.run(&input(0.1), &model, &mut out);
    out.vertex_count()
}

#[test]
fn rebuild_keeps_the_locale() {
    let english = toast_vertices("", |_| {});
    let pseudo = toast_vertices("en_XA", PanelRuntime::textures_lost);

    assert!(pseudo > english, "en_XA after a rebuild drew {pseudo} vertices, English {english}");
}

#[test]
fn set_locale_changes_the_panel() {
    let english = toast_vertices("", |_| {});
    let switched = toast_vertices("", |runtime| runtime.set_locale("en_XA"));
    let back = toast_vertices("en_XA", |runtime| runtime.set_locale(""));

    assert!(switched > english, "set_locale(en_XA) drew {switched} vertices, English {english}");
    assert_eq!(back, english);
}

fn key(vk: u32, down: bool, modifiers: u8) -> UiEvent {
    UiEvent { kind: UiEventKind::Key, x: 0.0, y: 0.0, key: vk, modifiers, down, ch: 0 }
}

#[test]
fn a_key_press_during_a_rebind_becomes_the_rebind_action() {
    let mut mods = FourMods::new(MINIMAP);
    mods.manager.set_panel_open(true);
    let model = PanelModel::new(&mods.manager, "1.4.1", 0);
    let mut runtime = PanelRuntime::new(FontSource::BuiltIn, "", || None);
    let mut out = MeshBuffers::new();
    runtime.controller_mut().begin_rebind(RebindTarget::Mod { mod_index: mods.freecam, action: 2 });
    let events = [key(0xA2, true, UiEvent::MOD_CTRL), key(0x4A, true, UiEvent::MOD_CTRL)];

    let actions = runtime.run(&input_with(0.0, &events), &model, &mut out).to_vec();

    let chord = Chord { key: 0x4A, ctrl: true, shift: false, alt: false, f3: false };
    assert_eq!(actions, vec![PanelAction::Rebind { mod_index: mods.freecam, action: 2, chord }]);
    assert_eq!(runtime.controller_mut().rebinding(), None);
}

#[test]
fn escape_with_a_pending_edit_closes_the_panel_at_once() {
    let mut mods = FourMods::new(MINIMAP_SETTINGS);
    mods.manager.edit_draft(mods.minimap, "map.zoom", hcl::Value::from(3.0), 0).expect("zoom is a schema field");
    mods.manager.set_panel_open(true);
    let model = PanelModel::new(&mods.manager, "1.4.1", 0);
    let mut runtime = PanelRuntime::new(FontSource::BuiltIn, "", || None);
    let mut out = MeshBuffers::new();

    let actions = runtime.run(&input_with(0.0, &[key(0x1B, true, 0)]), &model, &mut out).to_vec();

    assert_eq!(actions, vec![PanelAction::Close]);
}

fn pointer(kind: UiEventKind, (x, y): (f32, f32), down: bool) -> UiEvent {
    UiEvent { kind, x, y, key: 0, modifiers: 0, down, ch: 0 }
}

#[test]
fn the_menu_button_renders_within_the_vertex_budget_while_the_game_shows_its_cursor() {
    let mut mods = FourMods::new(MINIMAP);
    let mut runtime = PanelRuntime::new(FontSource::Embedded, "", || None);
    let mut out = MeshBuffers::new();
    runtime.run(&input(0.0), &PanelModel::new(&mods.manager, "1.4.1", 0), &mut out);
    let in_play = (out.vertex_count(), runtime.menu_button_rect());

    mods.manager.set_menu_screen(MenuScreen::Start);
    runtime.run(&input(0.1), &PanelModel::new(&mods.manager, "1.4.1", 0), &mut out);

    assert_eq!(in_play, (0, None));
    assert!(out.vertex_count() > 0, "the button draws something");
    assert!(out.vertex_count() < VERTEX_BUDGET);
    assert!(runtime.menu_button_rect().is_some());
}

#[test]
fn a_click_on_the_menu_button_asks_to_open_the_panel() {
    let mut mods = FourMods::new(MINIMAP);
    mods.manager.set_menu_screen(MenuScreen::Start);
    let model = PanelModel::new(&mods.manager, "1.4.1", 0);
    let mut runtime = PanelRuntime::new(FontSource::BuiltIn, "", || None);
    let mut out = MeshBuffers::new();
    runtime.run(&input(0.0), &model, &mut out);
    let [min_x, min_y, max_x, max_y] = runtime.menu_button_rect().expect("the button is placed");
    let at = ((min_x + max_x) / 2.0, (min_y + max_y) / 2.0);

    runtime.run(&input_with(0.1, &[pointer(UiEventKind::PointerMove, at, false)]), &model, &mut out);
    runtime.run(&input_with(0.2, &[pointer(UiEventKind::PointerButton, at, true)]), &model, &mut out);
    let actions = runtime.run(&input_with(0.3, &[pointer(UiEventKind::PointerButton, at, false)]), &model, &mut out);

    assert_eq!(actions.to_vec(), vec![PanelAction::Open]);
}

// At 1.5 pixels per point the placed rects are in pixels, so a click on them is given in pixels too.
fn scaled(time_secs: f64, events: &[UiEvent]) -> FrameInputData<'_> {
    FrameInputData { pixels_per_point: 1.5, ..input_with(time_secs, events) }
}

#[test]
fn a_click_on_the_placed_close_button_closes_the_panel() {
    let mut mods = FourMods::new(MINIMAP);
    let mut runtime = PanelRuntime::new(FontSource::BuiltIn, "", || None);
    let mut out = MeshBuffers::new();
    runtime.run(&input(0.0), &PanelModel::new(&mods.manager, "1.4.1", 0), &mut out);
    let closed = runtime.close_button_rect();
    mods.manager.set_panel_open(true);
    let model = PanelModel::new(&mods.manager, "1.4.1", 0);
    runtime.run(&scaled(0.1, &[]), &model, &mut out);
    let [min_x, min_y, max_x, max_y] = runtime.close_button_rect().expect("the close button is placed");
    let at = ((min_x + max_x) / 2.0, (min_y + max_y) / 2.0);

    runtime.run(&scaled(0.2, &[pointer(UiEventKind::PointerMove, at, false)]), &model, &mut out);
    runtime.run(&scaled(0.3, &[pointer(UiEventKind::PointerButton, at, true)]), &model, &mut out);
    let actions = runtime.run(&scaled(0.4, &[pointer(UiEventKind::PointerButton, at, false)]), &model, &mut out);

    assert_eq!(closed, None);
    assert!(max_x <= 1920.0 && max_y <= 1080.0 && min_x > 1920.0 / 2.0, "close at {min_x},{min_y},{max_x},{max_y}");
    assert_eq!(actions.to_vec(), vec![PanelAction::Close]);
}

const VK_CONTROL: u32 = 0xA2;
const VK_RETURN: u32 = 0x0D;
const VK_A: u32 = 0x41;
const VK_C: u32 = 0x43;
const VK_V: u32 = 0x56;

// The runtime on the minimap's General tab, with the zoom field at the returned point in pixels. The harness
// lays out the same panel on the same screen, so its rects are the runtime's.
fn minimap_zoom() -> (FourMods, PanelRuntime, (f32, f32)) {
    let mut probe = PanelHarness::new(FourMods::new(MINIMAP_SETTINGS), "");
    let minimap = probe.mods.minimap;
    probe.open(minimap, PanelTab::General);
    let zoom = probe.text_rect("Zoom").unwrap_or_else(|| panic!("the Zoom row is painted"));
    let number = probe
        .texts()
        .into_iter()
        .filter(|(text, rect)| {
            text.parse::<f64>().is_ok() && rect.bottom() > zoom.top() && rect.top() < zoom.bottom() + 40.0
        })
        .max_by(|a, b| a.1.right().total_cmp(&b.1.right()))
        .unwrap_or_else(|| panic!("the zoom value is painted"));
    let mut mods = FourMods::new(MINIMAP_SETTINGS);
    mods.manager.set_panel_open(true);
    let mut runtime = PanelRuntime::new(FontSource::Embedded, "", || None);
    runtime.controller_mut().on_action(&PanelAction::Select(Some(mods.minimap)));
    runtime.controller_mut().on_action(&PanelAction::SelectTab(PanelTab::General));
    (mods, runtime, (number.1.center().x, number.1.center().y))
}

// Runs the runtime through each event list, one pass per list, and returns every action it gave.
fn drive(runtime: &mut PanelRuntime, model: &PanelModel, passes: &[&[UiEvent]], clock: &mut f64) -> Vec<PanelAction> {
    let mut out = MeshBuffers::new();
    let mut actions = Vec::new();
    for events in passes {
        *clock += 1.0 / 60.0;
        actions.extend_from_slice(runtime.run(&input_with(*clock, events), model, &mut out));
    }
    actions
}

fn focus(runtime: &mut PanelRuntime, model: &PanelModel, at: (f32, f32), clock: &mut f64) {
    drive(runtime, model, &[&[], &[]], clock);
    let moved = [pointer(UiEventKind::PointerMove, at, false)];
    let press = [pointer(UiEventKind::PointerButton, at, true)];
    let release = [pointer(UiEventKind::PointerButton, at, false)];
    drive(runtime, model, &[&moved, &press, &release, &[]], clock);
}

fn ctrl(vk: u32) -> [UiEvent; 4] {
    [
        key(VK_CONTROL, true, UiEvent::MOD_CTRL),
        key(vk, true, UiEvent::MOD_CTRL),
        key(vk, false, UiEvent::MOD_CTRL),
        key(VK_CONTROL, false, 0),
    ]
}

#[test]
fn ctrl_v_in_a_focused_field_asks_for_the_clipboard_and_the_text_reaches_the_field() {
    let (mods, mut runtime, zoom) = minimap_zoom();
    let model = PanelModel::new(&mods.manager, "1.4.1", 0);
    let mut clock = 0.0;
    focus(&mut runtime, &model, zoom, &mut clock);

    drive(&mut runtime, &model, &[&ctrl(VK_A), &ctrl(VK_V)], &mut clock);
    let asked = runtime.take_paste_request();
    runtime.paste("2.5".to_owned());
    let enter = [key(VK_RETURN, true, 0), key(VK_RETURN, false, 0)];
    let actions = drive(&mut runtime, &model, &[&[], &enter, &[]], &mut clock);

    assert!(asked, "Ctrl+V in a focused field asks for the clipboard");
    assert!(!runtime.take_paste_request(), "the request is given once");
    let edit = PanelAction::Edit { mod_index: mods.minimap, path: "map.zoom".to_owned(), value: hcl::Value::from(2.5) };
    assert!(actions.contains(&edit), "no zoom edit in {actions:?}");
}

#[test]
fn ctrl_v_with_no_focused_field_asks_for_nothing() {
    let (mods, mut runtime, _) = minimap_zoom();
    let model = PanelModel::new(&mods.manager, "1.4.1", 0);
    let mut clock = 0.0;

    drive(&mut runtime, &model, &[&[], &ctrl(VK_V)], &mut clock);

    assert!(!runtime.take_paste_request());
}

#[test]
fn ctrl_c_in_a_focused_field_gives_the_selected_text_to_copy() {
    let (mods, mut runtime, zoom) = minimap_zoom();
    let model = PanelModel::new(&mods.manager, "1.4.1", 0);
    let mut clock = 0.0;
    focus(&mut runtime, &model, zoom, &mut clock);
    let typed = [UiEvent { kind: UiEventKind::Char, x: 0.0, y: 0.0, key: 0, modifiers: 0, down: true, ch: '7' as u32 }];

    drive(&mut runtime, &model, &[&ctrl(VK_A), &typed, &ctrl(VK_A), &ctrl(VK_C)], &mut clock);

    assert_eq!(runtime.take_copied().as_deref(), Some("7"));
    assert_eq!(runtime.take_copied(), None, "a copy is given once");
}

#[test]
fn textures_lost_reuploads_icons() {
    let mut mods = FourMods::new(MINIMAP);
    mods.manager
        .set_icon(mods.freecam, Some(IconFixture::solid(8, 8, [255, 0, 0, 255])))
        .expect("freecam is registered");
    mods.manager.set_panel_open(true);
    let model = PanelModel::new(&mods.manager, "1.4.1", 0);
    let mut runtime = PanelRuntime::new(FontSource::BuiltIn, "", || None);
    let mut out = MeshBuffers::new();
    runtime.run(&input(0.0), &model, &mut out);
    let uploads = |out: &MeshBuffers| out.deltas.iter().filter(|delta| (delta.width, delta.height) == (8, 8)).count();
    let first = uploads(&out);
    runtime.run(&input(0.1), &model, &mut out);
    let steady = uploads(&out);

    runtime.textures_lost();
    runtime.run(&input(0.2), &model, &mut out);

    assert_eq!(first, 1, "the first pass uploads the icon");
    assert_eq!(steady, 0);
    assert_eq!(uploads(&out), 1, "the icon is uploaded again");
}

fn typed(ch: char) -> UiEvent {
    UiEvent { kind: UiEventKind::Char, x: 0.0, y: 0.0, key: 0, modifiers: 0, down: false, ch: u32::from(ch) }
}

// a runtime on the minimap's page, with Ctrl+F pressed and `text` typed; the panel key has Ctrl in it
fn searching(mods: &FourMods, text: &str) -> PanelRuntime {
    let model = PanelModel::new(&mods.manager, "1.4.1", 0);
    let mut runtime = PanelRuntime::new(FontSource::BuiltIn, "", || None);
    runtime.controller_mut().on_action(&PanelAction::Select(Some(mods.minimap)));
    let mut out = MeshBuffers::new();
    runtime.run(&input(0.0), &model, &mut out);
    let ctrl = UiEvent::MOD_CTRL;
    let open = [key(0xA2, true, ctrl), key(0x46, true, ctrl), key(0x46, false, ctrl), key(0xA2, false, 0)];
    runtime.run(&input_with(0.1, &open), &model, &mut out);
    let chars: Vec<UiEvent> = text.chars().map(typed).collect();
    runtime.run(&input_with(0.2, &chars), &model, &mut out);
    runtime
}

fn open_panel() -> FourMods {
    let mut mods = FourMods::new(MINIMAP_SETTINGS);
    mods.manager.set_panel_open(true);
    mods
}

#[test]
fn ctrl_f_puts_the_typed_letters_in_the_search_field() {
    let mods = open_panel();

    let mut runtime = searching(&mods, "zoom");

    assert_eq!(runtime.controller_mut().search_text(), "zoom");
    assert!(runtime.search_field_rect().is_some());
}

#[test]
fn escape_with_text_clears_it_and_the_next_escape_closes() {
    let mods = open_panel();
    let mut runtime = searching(&mods, "zoom");
    let model = PanelModel::new(&mods.manager, "1.4.1", 0);
    let mut out = MeshBuffers::new();
    let escape = [key(0x1B, true, 0), key(0x1B, false, 0)];

    let first = runtime.run(&input_with(0.3, &escape), &model, &mut out).to_vec();
    assert_eq!(first, vec![]);
    assert_eq!(runtime.controller_mut().search_text(), "");

    let second = runtime.run(&input_with(0.4, &escape), &model, &mut out).to_vec();
    assert_eq!(second, vec![PanelAction::Close]);
}

#[test]
fn escape_during_a_capture_cancels_only_the_capture() {
    let mods = open_panel();
    let mut runtime = searching(&mods, "zoom");
    let model = PanelModel::new(&mods.manager, "1.4.1", 0);
    let mut out = MeshBuffers::new();
    runtime.controller_mut().begin_rebind(RebindTarget::Mod { mod_index: mods.minimap, action: 2 });

    let actions = runtime.run(&input_with(0.3, &[key(0x1B, true, 0)]), &model, &mut out).to_vec();

    assert_eq!(actions, vec![]);
    assert_eq!(runtime.controller_mut().rebinding(), None);
    assert_eq!(runtime.controller_mut().search_text(), "zoom");
}

#[test]
fn a_panel_opened_again_has_no_field_with_the_focus() {
    let mut mods = open_panel();
    let mut runtime = searching(&mods, "zoom");
    let mut out = MeshBuffers::new();
    // the toggle key closes through the controller, and the host draws nothing while the panel is closed
    runtime.controller_mut().on_action(&PanelAction::Close);
    mods.manager.set_panel_open(false);
    runtime.controller_mut().reset();
    mods.manager.set_panel_open(true);
    let model = PanelModel::new(&mods.manager, "1.4.1", 0);
    runtime.run(&input(0.3), &model, &mut out);

    runtime.run(&input_with(0.4, &[typed('q')]), &model, &mut out);

    assert_eq!(runtime.controller_mut().search_text(), "");
}
