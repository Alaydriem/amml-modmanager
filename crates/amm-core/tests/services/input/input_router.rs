use amm_core::config::ResolutionBook;
use amm_core::services::descriptor::DescriptorChecker;
use amm_core::services::event::EventHub;
use amm_core::services::input::{ChordMatcher, InputRouter};
use amm_core::services::lease::LeaseArbiter;
use amm_core::services::registry::ModRegistry;
use amm_core::structs::descriptor::{Capability, Chord, Claim, ClaimMode, Descriptor, KeyScope, KeybindDecl};
use amm_core::structs::event::KeybindPhase;
use amm_core::structs::input::{InputEvent, Modifiers, RouteContext, RouteDecision};
use amm_core::structs::registry::{ModIndex, ModMask};
use amm_core::structs::toast::ToastKind;

const FREECAM: &str = include_str!("../../../fixtures/four_mods/freecam.hcl");
const DEJAVU: &str = include_str!("../../../fixtures/four_mods/dejavu.hcl");
const MINIMAP: &str = include_str!("../../../fixtures/four_mods/minimap.hcl");
const HEADLESS: &str = include_str!("../../../fixtures/four_mods/headless.hcl");

const NO_MODS: Modifiers = Modifiers { ctrl: false, shift: false, alt: false };
const CTRL: Modifiers = Modifiers { ctrl: true, shift: false, alt: false };
const CTRL_SHIFT: Modifiers = Modifiers { ctrl: true, shift: true, alt: false };
const TOGGLE_CHORD: Chord = Chord { key: 0x4D, ctrl: true, shift: true, alt: false, f3: false };

const VK_CONTROL: u32 = 0x11;
const VK_F3: u32 = 0x72;
const KEY_E: u32 = 0x45;
const KEY_G: u32 = 0x47;
const KEY_L: u32 = 0x4C;
const KEY_M: u32 = 0x4D;
const KEY_P: u32 = 0x50;
const KEY_W: u32 = 0x57;
const KEY_Z: u32 = 0x5A;
const VK_DELETE: u32 = 0x2E;

struct Rig {
    registry: ModRegistry,
    book: ResolutionBook,
    hub: EventHub,
    arbiter: LeaseArbiter,
    matcher: ChordMatcher,
    router: InputRouter,
    panel_open: bool,
    keyboard_owner: Option<ModIndex>,
    pointer_owner: Option<ModIndex>,
    over_game_viewport: bool,
}

impl Rig {
    fn new(descriptors: Vec<Descriptor>) -> (Rig, Vec<ModIndex>) {
        let mut registry = ModRegistry::new(16);
        let ids: Vec<ModIndex> =
            descriptors.into_iter().filter_map(|descriptor| registry.register(descriptor, true).ok()).collect();
        let book = ResolutionBook::new();
        let mut arbiter = LeaseArbiter::new();
        arbiter.refresh_blocked(&registry, &book);
        let mut chords = Vec::new();
        for registered in registry.iter() {
            for (position, keybind) in registered.descriptor.keybinds.iter().enumerate() {
                chords.push((registered.index, position as u16, keybind.default_chord));
            }
        }
        let mut matcher = ChordMatcher::new(256);
        matcher.rebuild(&chords);
        let rig = Rig {
            registry,
            book,
            hub: EventHub::new(16, 256),
            arbiter,
            matcher,
            router: InputRouter::new(16),
            panel_open: false,
            keyboard_owner: None,
            pointer_owner: None,
            over_game_viewport: false,
        };
        (rig, ids)
    }

    fn acquire(&mut self, who: ModIndex, capability: Capability) {
        self.arbiter.acquire(&self.registry, &self.book, who, capability, &mut self.hub);
    }

    fn action(&self, who: ModIndex, name: &str) -> u16 {
        let keybinds =
            self.registry.get(who).map(|registered| registered.descriptor.keybinds.as_slice()).unwrap_or(&[]);
        let position = keybinds.iter().position(|keybind| keybind.action == name);
        position.unwrap_or_else(|| panic!("no keybind {name}")) as u16
    }

    // Replaces the matcher with exactly these binds, so a test can bind any key to any declared action.
    fn rebind(&mut self, binds: &[(ModIndex, &str, Chord)]) {
        let chords: Vec<(ModIndex, u16, Chord)> =
            binds.iter().map(|(who, name, chord)| (*who, self.action(*who, name), *chord)).collect();
        self.matcher.rebuild(&chords);
    }

    fn route(&mut self, event: InputEvent) -> RouteDecision {
        let ctx = RouteContext {
            panel_open: self.panel_open,
            toggle_chord: TOGGLE_CHORD,
            pointer_owner: self.pointer_owner,
            keyboard_owner: self.keyboard_owner,
            over_menu_button: false,
            over_game_viewport: self.over_game_viewport,
            input_holder: self.arbiter.exclusive_holder(Capability::Input),
            registry: &self.registry,
            arbiter: &self.arbiter,
            book: &self.book,
        };
        self.router.route(&event, &ctx, &self.matcher)
    }
}

fn parse(text: &str) -> Descriptor {
    DescriptorChecker::new(128, 256).parse(text).unwrap_or_else(|error| panic!("fixture does not parse: {error}"))
}

fn four_mods() -> (Rig, ModIndex, ModIndex, ModIndex) {
    let (rig, ids) = Rig::new(vec![parse(FREECAM), parse(DEJAVU), parse(MINIMAP)]);
    (rig, ids[0], ids[1], ids[2])
}

fn input_mod(id: &str, mode: ClaimMode, pass_pointer_motion: bool, block_player_turn: bool) -> Descriptor {
    Descriptor {
        namespace: "test".into(),
        name: id.into(),
        display_name: "Editor".into(),
        version: "0.1.0".into(),
        author: "test".into(),
        config_path: "config.hcl".into(),
        texture_budget_mb: None,
        texture_budget_count: None,
        claims: vec![Claim {
            capability: Capability::Input,
            mode,
            reason: "test".into(),
            hide_vanilla_hud: false,
            block_player_turn,
            pass_pointer_motion,
            full_block: false,
        }],
        keybinds: Vec::new(),
        input_passthrough: Vec::new(),
        settings: Vec::new(),
    }
}

fn key(vk: u32, down: bool, mods: Modifiers) -> InputEvent {
    InputEvent::Key { vk, down, repeat: false, mods }
}

fn repeat(vk: u32, mods: Modifiers) -> InputEvent {
    InputEvent::Key { vk, down: true, repeat: true, mods }
}

fn mask(ids: &[ModIndex]) -> ModMask {
    let mut mask = ModMask::default();
    for id in ids {
        mask.insert(*id);
    }
    mask
}

#[test]
fn panel_open_takes_every_event_and_consumes_it() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.acquire(freecam, Capability::Input);
    rig.panel_open = true;
    let events = [
        key(KEY_W, true, NO_MODS),
        key(KEY_G, true, NO_MODS),
        key(KEY_P, true, CTRL),
        InputEvent::PointerMove { x: 4.0, y: 5.0 },
        InputEvent::PointerButton { button: 0, down: true, x: 4.0, y: 5.0 },
        InputEvent::PointerDelta { dx: 1.0, dy: 1.0 },
        InputEvent::Wheel { delta: 1.0 },
        InputEvent::Char(u32::from('a')),
    ];

    for event in events {
        let decision = rig.route(event);

        assert!(decision.to_panel, "{event:?}");
        assert!(decision.consume_from_game, "{event:?}");
        assert!(!decision.toggle_panel, "{event:?}");
        assert_eq!(decision.keybind, None, "{event:?}");
        assert!(decision.raw_targets.is_empty(), "{event:?}");
        assert_eq!(decision.blocked, None, "{event:?}");
    }
}

#[test]
fn toggle_chord_toggles_the_panel_even_when_a_mod_holds_input() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.acquire(freecam, Capability::Input);

    let opened = rig.route(key(KEY_M, true, CTRL_SHIFT));

    assert!(opened.toggle_panel);
    assert!(opened.consume_from_game);
    assert!(opened.raw_targets.is_empty());
    assert_eq!(opened.keybind, None);

    rig.route(key(KEY_M, false, CTRL_SHIFT));
    rig.panel_open = true;
    let closed = rig.route(key(KEY_M, true, CTRL_SHIFT));

    assert!(closed.toggle_panel);
    assert!(closed.consume_from_game);
}

#[test]
fn global_toggle_bind_reaches_its_mod_while_freecam_holds_shared_input() {
    let (mut rig, freecam, _, minimap) = four_mods();
    rig.acquire(freecam, Capability::Input);

    let world_map = rig.route(key(KEY_M, true, NO_MODS));

    let toggle_world_map = rig.action(minimap, "toggle_world_map");
    assert_eq!(world_map.keybind, Some((minimap, toggle_world_map, KeybindPhase::Pressed)));
    assert!(world_map.consume_from_game);
    assert!(world_map.raw_targets.is_empty());

    let released = rig.route(key(KEY_M, false, NO_MODS));
    assert_eq!(released.keybind, Some((minimap, toggle_world_map, KeybindPhase::Released)));
    assert!(released.raw_targets.is_empty());

    let toggle_input = rig.route(key(KEY_E, true, CTRL));
    assert_eq!(toggle_input.keybind, Some((freecam, rig.action(freecam, "toggle_input"), KeybindPhase::Pressed)));
}

#[test]
fn while_held_bind_is_ignored_until_the_mod_holds_its_capability() {
    let (mut rig, freecam, _, _) = four_mods();

    let ignored = rig.route(key(KEY_W, true, NO_MODS));
    rig.route(key(KEY_W, false, NO_MODS));

    assert_eq!(ignored.keybind, None);
    assert_eq!(ignored.blocked, None);
    assert!(!ignored.consume_from_game);
    assert!(ignored.raw_targets.is_empty());

    rig.acquire(freecam, Capability::Input);
    let forward = rig.route(key(KEY_W, true, NO_MODS));
    let held = rig.route(repeat(KEY_W, NO_MODS));
    let fast = rig.route(key(VK_CONTROL, true, CTRL));

    let fly_forward = rig.action(freecam, "fly_forward");
    assert_eq!(forward.keybind, Some((freecam, fly_forward, KeybindPhase::Pressed)));
    assert!(forward.consume_from_game);
    assert_eq!(held.keybind, Some((freecam, fly_forward, KeybindPhase::Repeat)));
    assert_eq!(fast.keybind, Some((freecam, rig.action(freecam, "fly_fast"), KeybindPhase::Pressed)));
}

#[test]
fn bind_blocked_by_exclusive_camera_is_consumed_and_names_the_holder() {
    let (mut rig, freecam, dejavu, _) = four_mods();
    rig.acquire(dejavu, Capability::Camera);

    let decision = rig.route(key(KEY_P, true, CTRL));

    let toggle = rig.action(freecam, "toggle");
    assert_eq!(decision.keybind, None);
    assert_eq!(
        decision.blocked,
        Some(ToastKind::Blocked { capability: Capability::Camera, holder: dejavu, mod_index: freecam, action: toggle })
    );
    assert!(decision.consume_from_game);
    assert!(decision.raw_targets.is_empty());

    let held = rig.route(repeat(KEY_P, CTRL));
    let released = rig.route(key(KEY_P, false, CTRL));
    assert_eq!(held.blocked, None);
    assert!(held.consume_from_game);
    assert_eq!(released.keybind, None);
    assert!(released.consume_from_game);
}

#[test]
fn keys_pressed_while_the_panel_is_open_never_reach_a_mod_or_the_game() {
    let (mut rig, _, _, _) = four_mods();
    rig.panel_open = true;
    rig.route(key(KEY_G, true, NO_MODS));
    rig.route(key(KEY_W, true, NO_MODS));

    rig.panel_open = false;
    let raw_repeat = rig.route(repeat(KEY_G, NO_MODS));
    let bind_repeat = rig.route(repeat(KEY_W, NO_MODS));
    let raw_up = rig.route(key(KEY_G, false, NO_MODS));
    let bind_up = rig.route(key(KEY_W, false, NO_MODS));

    for decision in [raw_repeat, bind_repeat, raw_up, bind_up] {
        assert!(decision.raw_targets.is_empty());
        assert_eq!(decision.keybind, None);
        assert!(decision.consume_from_game);
        assert!(!decision.to_panel);
    }

    let fresh = rig.route(key(KEY_G, true, NO_MODS));
    assert!(fresh.raw_targets.is_empty());
    assert!(!fresh.consume_from_game);
}

struct Chords;

impl Chords {
    fn plain(key: u32) -> Chord {
        Chord { key, ctrl: false, shift: false, alt: false, f3: false }
    }

    fn ctrl(key: u32) -> Chord {
        Chord { key, ctrl: true, shift: false, alt: false, f3: false }
    }

    fn f3(key: u32) -> Chord {
        Chord { key, ctrl: false, shift: false, alt: false, f3: true }
    }
}

#[test]
fn a_letter_bound_by_the_text_owner_goes_to_its_field() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.rebind(&[(freecam, "toggle", Chords::plain(KEY_P))]);
    rig.keyboard_owner = Some(freecam);

    let down = rig.route(key(KEY_P, true, NO_MODS));
    let held = rig.route(repeat(KEY_P, NO_MODS));
    let up = rig.route(key(KEY_P, false, NO_MODS));

    for decision in [down, held, up] {
        assert_eq!(decision.raw_targets, mask(&[freecam]));
        assert_eq!(decision.keybind, None);
        assert!(decision.consume_from_game);
    }
}

#[test]
fn a_chord_bound_by_the_text_owner_goes_to_its_field() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.rebind(&[(freecam, "toggle", Chords::ctrl(KEY_Z)), (freecam, "clear_path", Chords::plain(VK_DELETE))]);
    rig.keyboard_owner = Some(freecam);

    let undo = rig.route(key(KEY_Z, true, CTRL));
    let delete = rig.route(key(VK_DELETE, true, NO_MODS));

    for decision in [undo, delete] {
        assert_eq!(decision.raw_targets, mask(&[freecam]));
        assert_eq!(decision.keybind, None);
        assert!(decision.consume_from_game);
    }
}

#[test]
fn a_keybind_of_another_mod_does_not_run_while_a_field_has_focus() {
    let (mut rig, _, dejavu, _) = four_mods();
    rig.keyboard_owner = Some(dejavu);

    let decision = rig.route(key(KEY_E, true, CTRL));

    assert_eq!(decision.keybind, None);
    assert_eq!(decision.raw_targets, mask(&[dejavu]));
    assert!(decision.consume_from_game);
}

#[test]
fn a_blocked_keybind_shows_no_toast_while_a_field_has_focus() {
    let (mut rig, _, dejavu, minimap) = four_mods();
    rig.acquire(dejavu, Capability::Camera);
    rig.keyboard_owner = Some(minimap);

    let decision = rig.route(key(KEY_P, true, CTRL));

    assert_eq!(decision.blocked, None);
    assert_eq!(decision.keybind, None);
    assert_eq!(decision.raw_targets, mask(&[minimap]));
}

#[test]
fn the_text_owner_gets_the_key_before_an_input_holder() {
    let (mut rig, freecam, dejavu, _) = four_mods();
    rig.acquire(freecam, Capability::Input);
    rig.keyboard_owner = Some(dejavu);

    let down = rig.route(key(KEY_G, true, NO_MODS));
    let up = rig.route(key(KEY_G, false, NO_MODS));

    assert_eq!(down.raw_targets, mask(&[dejavu]));
    assert_eq!(up.raw_targets, mask(&[dejavu]));
}

#[test]
fn the_manager_toggle_chord_still_opens_the_panel_while_a_field_has_focus() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.keyboard_owner = Some(freecam);

    let decision = rig.route(key(KEY_M, true, CTRL_SHIFT));

    assert!(decision.toggle_panel);
    assert!(decision.consume_from_game);
    assert!(decision.raw_targets.is_empty());
}

#[test]
fn the_open_panel_still_gets_the_key_while_a_field_has_focus() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.keyboard_owner = Some(freecam);
    rig.panel_open = true;

    let decision = rig.route(key(KEY_G, true, NO_MODS));

    assert!(decision.to_panel);
    assert!(decision.raw_targets.is_empty());
}

#[test]
fn a_keybind_pressed_before_the_field_got_focus_is_released_to_its_keybind() {
    let (mut rig, freecam, _, minimap) = four_mods();
    let toggle = rig.action(freecam, "toggle");
    let down = rig.route(key(KEY_P, true, CTRL));
    rig.keyboard_owner = Some(minimap);

    let up = rig.route(key(KEY_P, false, CTRL));

    assert_eq!(down.keybind, Some((freecam, toggle, KeybindPhase::Pressed)));
    assert_eq!(up.keybind, Some((freecam, toggle, KeybindPhase::Released)));
    assert!(up.raw_targets.is_empty());
}

#[test]
fn a_key_pressed_in_a_field_is_released_to_the_field_after_focus_goes() {
    let (mut rig, _, dejavu, _) = four_mods();
    rig.keyboard_owner = Some(dejavu);
    rig.route(key(KEY_G, true, NO_MODS));
    rig.keyboard_owner = None;

    let up = rig.route(key(KEY_G, false, NO_MODS));

    assert_eq!(up.raw_targets, mask(&[dejavu]));
    assert!(up.consume_from_game);
}

#[test]
fn keybinds_run_again_when_no_field_has_focus() {
    let (mut rig, freecam, dejavu, _) = four_mods();
    rig.keyboard_owner = Some(dejavu);
    let typed = rig.route(key(KEY_E, true, CTRL));
    rig.route(key(KEY_E, false, CTRL));
    rig.keyboard_owner = None;

    let after = rig.route(key(KEY_E, true, CTRL));

    assert_eq!(typed.keybind, None);
    assert_eq!(after.keybind, Some((freecam, rig.action(freecam, "toggle_input"), KeybindPhase::Pressed)));
}

#[test]
fn a_click_in_the_game_viewport_reaches_the_game_and_the_layer_owner() {
    let (mut rig, ids) = Rig::new(vec![parse(DEJAVU)]);
    rig.pointer_owner = Some(ids[0]);
    let click = InputEvent::PointerButton { button: 0, down: true, x: 300.0, y: 200.0 };

    let outside = rig.route(click);
    rig.over_game_viewport = true;
    let inside = rig.route(click);

    assert!(outside.consume_from_game);
    assert!(!inside.consume_from_game);
    assert!(inside.raw_targets.contains(ids[0]));
}

const MOTION: InputEvent = InputEvent::PointerDelta { dx: 3.0, dy: -2.0 };

#[test]
fn the_panel_still_takes_motion() {
    let (mut rig, ids) = Rig::new(vec![input_mod("look", ClaimMode::Shared, true, false)]);
    rig.acquire(ids[0], Capability::Input);
    rig.panel_open = true;

    let decision = rig.route(MOTION);

    assert!(decision.to_panel);
    assert!(decision.consume_from_game);
    assert!(decision.raw_targets.is_empty());
}

fn assert_swallowed(decision: RouteDecision) {
    assert!(decision.consume_from_game, "{decision:?}");
    assert_eq!(decision.keybind, None, "{decision:?}");
    assert!(decision.raw_targets.is_empty(), "{decision:?}");
    assert!(!decision.to_panel, "{decision:?}");
    assert!(!decision.toggle_panel, "{decision:?}");
}

#[test]
fn f3_alone_reaches_nothing() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.rebind(&[(freecam, "toggle", Chords::f3(KEY_G))]);

    assert_swallowed(rig.route(key(VK_F3, true, NO_MODS)));
    assert_swallowed(rig.route(key(VK_F3, false, NO_MODS)));
}

#[test]
fn f3_then_keys_fire_each_f3_bind() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.rebind(&[(freecam, "toggle", Chords::f3(KEY_G)), (freecam, "clear_path", Chords::f3(KEY_L))]);
    let toggle = rig.action(freecam, "toggle");
    let clear_path = rig.action(freecam, "clear_path");

    let f3_down = rig.route(key(VK_F3, true, NO_MODS));
    let g_down = rig.route(key(KEY_G, true, NO_MODS));
    let g_up = rig.route(key(KEY_G, false, NO_MODS));
    let l_down = rig.route(key(KEY_L, true, NO_MODS));
    let l_up = rig.route(key(KEY_L, false, NO_MODS));
    let f3_up = rig.route(key(VK_F3, false, NO_MODS));

    assert_eq!(g_down.keybind, Some((freecam, toggle, KeybindPhase::Pressed)));
    assert_eq!(g_up.keybind, Some((freecam, toggle, KeybindPhase::Released)));
    assert_eq!(l_down.keybind, Some((freecam, clear_path, KeybindPhase::Pressed)));
    assert_eq!(l_up.keybind, Some((freecam, clear_path, KeybindPhase::Released)));
    for decision in [f3_down, g_down, g_up, l_down, l_up, f3_up] {
        assert!(decision.consume_from_game, "{decision:?}");
    }
}

#[test]
fn a_key_without_an_f3_bind_is_swallowed_while_f3_is_held() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.rebind(&[(freecam, "toggle", Chords::plain(KEY_G))]);
    rig.acquire(freecam, Capability::Input);

    rig.route(key(VK_F3, true, NO_MODS));

    assert_swallowed(rig.route(key(KEY_W, true, NO_MODS)));
    assert_swallowed(rig.route(repeat(KEY_W, NO_MODS)));
    assert_swallowed(rig.route(key(KEY_W, false, NO_MODS)));
    assert_swallowed(rig.route(key(KEY_G, true, NO_MODS)));
}

#[test]
fn plain_g_still_binds_after_f3_is_released() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.rebind(&[(freecam, "toggle", Chords::plain(KEY_G))]);
    let toggle = rig.action(freecam, "toggle");

    rig.route(key(VK_F3, true, NO_MODS));
    rig.route(key(VK_F3, false, NO_MODS));
    let g_down = rig.route(key(KEY_G, true, NO_MODS));

    assert_eq!(g_down.keybind, Some((freecam, toggle, KeybindPhase::Pressed)));
}

#[test]
fn f3_released_first_still_releases_the_bind() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.rebind(&[(freecam, "toggle", Chords::f3(KEY_G))]);
    let toggle = rig.action(freecam, "toggle");

    rig.route(key(VK_F3, true, NO_MODS));
    rig.route(key(KEY_G, true, NO_MODS));
    rig.route(key(VK_F3, false, NO_MODS));
    let g_up = rig.route(key(KEY_G, false, NO_MODS));

    assert_eq!(g_up.keybind, Some((freecam, toggle, KeybindPhase::Released)));
    assert!(g_up.consume_from_game);
}

#[test]
fn focus_lost_forgets_a_held_f3() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.rebind(&[(freecam, "toggle", Chords::plain(KEY_G))]);
    let toggle = rig.action(freecam, "toggle");

    rig.route(key(VK_F3, true, NO_MODS));
    rig.route(InputEvent::FocusLost);
    let g_down = rig.route(key(KEY_G, true, NO_MODS));

    assert_eq!(g_down.keybind, Some((freecam, toggle, KeybindPhase::Pressed)));
}

#[test]
fn text_owner_gets_f3_and_the_next_key_raw() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.rebind(&[(freecam, "toggle", Chords::f3(KEY_G))]);
    rig.keyboard_owner = Some(freecam);

    let f3_down = rig.route(key(VK_F3, true, NO_MODS));
    let g_down = rig.route(key(KEY_G, true, NO_MODS));

    for decision in [f3_down, g_down] {
        assert_eq!(decision.raw_targets, mask(&[freecam]));
        assert_eq!(decision.keybind, None);
    }
}

#[test]
fn f3_repeats_are_swallowed_and_g_still_binds() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.rebind(&[(freecam, "toggle", Chords::f3(KEY_G))]);
    let toggle = rig.action(freecam, "toggle");

    rig.route(key(VK_F3, true, NO_MODS));
    assert_swallowed(rig.route(repeat(VK_F3, NO_MODS)));
    assert_swallowed(rig.route(repeat(VK_F3, NO_MODS)));
    let g_down = rig.route(key(KEY_G, true, NO_MODS));
    let g_held = rig.route(repeat(KEY_G, NO_MODS));

    assert_eq!(g_down.keybind, Some((freecam, toggle, KeybindPhase::Pressed)));
    assert_eq!(g_held.keybind, Some((freecam, toggle, KeybindPhase::Repeat)));
}

#[test]
fn toggle_chord_with_f3_held_does_not_toggle() {
    let (mut rig, _, _, _) = four_mods();

    rig.route(key(VK_F3, true, NO_MODS));

    assert_swallowed(rig.route(key(KEY_M, true, CTRL_SHIFT)));
}

#[test]
fn an_input_lease_gets_no_raw_keys_or_motion_from_the_manager() {
    let (mut rig, ids) = Rig::new(vec![parse(HEADLESS)]);
    rig.acquire(ids[0], Capability::Input);

    let key = rig.route(key(KEY_G, true, NO_MODS));
    let motion = rig.route(InputEvent::PointerDelta { dx: 3.0, dy: 1.0 });
    let button = rig.route(InputEvent::PointerButton { button: 0, down: true, x: 1.0, y: 1.0 });

    for decision in [key, motion, button] {
        assert!(decision.raw_targets.is_empty());
        assert!(!decision.consume_from_game);
    }
}

#[test]
fn a_held_keybind_is_down_until_its_release() {
    let (mut rig, freecam, _, _) = four_mods();
    let toggle = rig.action(freecam, "toggle");

    rig.route(key(KEY_P, true, CTRL));
    assert!(rig.router.bind_held(freecam, toggle));

    rig.route(key(KEY_P, false, CTRL));
    assert!(!rig.router.bind_held(freecam, toggle));
}

const SHIFT: Modifiers = Modifiers { ctrl: false, shift: true, alt: false };
const ALT_SHIFT: Modifiers = Modifiers { ctrl: false, shift: true, alt: true };
const CTRL_ALT: Modifiers = Modifiers { ctrl: true, shift: false, alt: true };
const CTRL_SHIFT_ALT: Modifiers = Modifiers { ctrl: true, shift: true, alt: true };
const KEY_J: u32 = 0x4A;
const KEY_K: u32 = 0x4B;
const VK_EQUALS: u32 = 0xBB;

fn with(key: u32, ctrl: bool, shift: bool, alt: bool, f3: bool) -> Chord {
    Chord { key, ctrl, shift, alt, f3 }
}

#[test]
fn shift_m_fires_the_plain_m_bind() {
    let (mut rig, _, _, minimap) = four_mods();

    let decision = rig.route(key(KEY_M, true, SHIFT));

    let toggle_world_map = rig.action(minimap, "toggle_world_map");
    assert_eq!(decision.keybind, Some((minimap, toggle_world_map, KeybindPhase::Pressed)));
    assert!(decision.consume_from_game);
}

#[test]
fn alt_shift_k_fires_alt_k_over_plain_k() {
    let (mut rig, _, _, minimap) = four_mods();
    rig.rebind(&[
        (minimap, "cycle_shadow", Chords::plain(KEY_K)),
        (minimap, "cycle_shadow_reverse", with(KEY_K, false, false, true, false)),
    ]);

    let decision = rig.route(key(KEY_K, true, ALT_SHIFT));

    let reverse = rig.action(minimap, "cycle_shadow_reverse");
    assert_eq!(decision.keybind, Some((minimap, reverse, KeybindPhase::Pressed)));
}

#[test]
fn ctrl_k_fires_the_exact_ctrl_k_bind_not_plain_k() {
    let (mut rig, _, _, minimap) = four_mods();

    let decision = rig.route(key(KEY_K, true, CTRL));

    let reverse = rig.action(minimap, "cycle_shadow_reverse");
    assert_eq!(decision.keybind, Some((minimap, reverse, KeybindPhase::Pressed)));
}

#[test]
fn ctrl_shift_z_falls_back_to_ctrl_z() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.rebind(&[(freecam, "toggle_input", Chords::ctrl(KEY_Z))]);

    let decision = rig.route(key(KEY_Z, true, CTRL_SHIFT));

    assert_eq!(decision.keybind, Some((freecam, rig.action(freecam, "toggle_input"), KeybindPhase::Pressed)));
}

#[test]
fn ctrl_alt_k_with_ctrl_k_and_alt_k_bound_fires_nothing_and_passes() {
    let (mut rig, freecam, _, minimap) = four_mods();
    rig.rebind(&[
        (minimap, "cycle_shadow", Chords::ctrl(KEY_K)),
        (freecam, "clear_path", with(KEY_K, false, false, true, false)),
    ]);

    let decision = rig.route(key(KEY_K, true, CTRL_ALT));

    assert_eq!(decision.keybind, None);
    assert_eq!(decision.blocked, None);
    assert!(!decision.consume_from_game);
    assert!(decision.raw_targets.is_empty());
}

#[test]
fn f3_alt_shift_j_tie_fires_nothing_and_is_kept_from_the_game() {
    let (mut rig, _, _, minimap) = four_mods();
    rig.rebind(&[
        (minimap, "cycle_shadow", with(KEY_J, false, true, false, true)),
        (minimap, "cycle_shadow_reverse", with(KEY_J, false, false, true, true)),
    ]);
    rig.route(key(VK_F3, true, NO_MODS));

    let decision = rig.route(key(KEY_J, true, ALT_SHIFT));

    assert_swallowed(decision);
}

#[test]
fn f3_shift_m_does_not_fall_back_to_plain_m() {
    let (mut rig, _, _, _) = four_mods();
    rig.route(key(VK_F3, true, NO_MODS));

    let decision = rig.route(key(KEY_M, true, SHIFT));

    assert_swallowed(decision);
}

#[test]
fn shift_m_does_not_fall_back_to_f3_m() {
    let (mut rig, _, _, minimap) = four_mods();
    rig.rebind(&[(minimap, "toggle_world_map", Chords::f3(KEY_M))]);

    let decision = rig.route(key(KEY_M, true, SHIFT));

    assert_eq!(decision.keybind, None);
    assert!(!decision.consume_from_game);
}

#[test]
fn blocked_exact_bind_gives_its_toast_and_does_not_fall_back() {
    let (mut rig, freecam, dejavu, minimap) = four_mods();
    rig.rebind(&[(freecam, "toggle", Chords::ctrl(KEY_P)), (minimap, "toggle_world_map", Chords::plain(KEY_P))]);
    rig.acquire(dejavu, Capability::Camera);

    let decision = rig.route(key(KEY_P, true, CTRL));

    let toggle = rig.action(freecam, "toggle");
    assert_eq!(decision.keybind, None);
    assert_eq!(
        decision.blocked,
        Some(ToastKind::Blocked { capability: Capability::Camera, holder: dejavu, mod_index: freecam, action: toggle })
    );
}

#[test]
fn fallback_to_a_blocked_bind_gives_its_toast() {
    let (mut rig, freecam, dejavu, _) = four_mods();
    rig.rebind(&[(freecam, "toggle", Chords::plain(KEY_P))]);
    rig.acquire(dejavu, Capability::Camera);

    let decision = rig.route(key(KEY_P, true, SHIFT));

    let toggle = rig.action(freecam, "toggle");
    assert_eq!(decision.keybind, None);
    assert_eq!(
        decision.blocked,
        Some(ToastKind::Blocked { capability: Capability::Camera, holder: dejavu, mod_index: freecam, action: toggle })
    );
    assert!(decision.consume_from_game);
}

#[test]
fn while_held_exact_bind_not_live_lets_the_fallback_fire() {
    let (mut rig, freecam, _, minimap) = four_mods();
    rig.rebind(&[(freecam, "fly_forward", Chords::ctrl(VK_EQUALS)), (minimap, "zoom_in", Chords::plain(VK_EQUALS))]);

    let not_held = rig.route(key(VK_EQUALS, true, CTRL));
    rig.route(key(VK_EQUALS, false, CTRL));
    rig.acquire(freecam, Capability::Input);
    let held = rig.route(key(VK_EQUALS, true, CTRL));

    assert_eq!(not_held.keybind, Some((minimap, rig.action(minimap, "zoom_in"), KeybindPhase::Pressed)));
    assert_eq!(held.keybind, Some((freecam, rig.action(freecam, "fly_forward"), KeybindPhase::Pressed)));
}

#[test]
fn ctrl_pressed_with_shift_held_fires_the_plain_ctrl_bind() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.acquire(freecam, Capability::Input);

    let decision = rig.route(key(VK_CONTROL, true, CTRL_SHIFT));

    assert_eq!(decision.keybind, Some((freecam, rig.action(freecam, "fly_fast"), KeybindPhase::Pressed)));
}

#[test]
fn fallback_release_after_shift_is_let_go_goes_to_the_same_bind() {
    let (mut rig, _, _, minimap) = four_mods();
    let toggle_world_map = rig.action(minimap, "toggle_world_map");

    rig.route(key(KEY_M, true, SHIFT));
    let up = rig.route(key(KEY_M, false, NO_MODS));

    assert_eq!(up.keybind, Some((minimap, toggle_world_map, KeybindPhase::Released)));
    assert!(up.consume_from_game);
}

#[test]
fn fallback_repeat_goes_to_the_same_bind() {
    let (mut rig, _, _, minimap) = four_mods();
    let toggle_world_map = rig.action(minimap, "toggle_world_map");

    rig.route(key(KEY_M, true, SHIFT));
    let held = rig.route(repeat(KEY_M, NO_MODS));

    assert_eq!(held.keybind, Some((minimap, toggle_world_map, KeybindPhase::Repeat)));
}

#[test]
fn focused_text_field_gets_shift_m_as_raw_and_no_bind_fires() {
    let (mut rig, freecam, _, _) = four_mods();
    rig.keyboard_owner = Some(freecam);

    let decision = rig.route(key(KEY_M, true, SHIFT));

    assert_eq!(decision.keybind, None);
    assert_eq!(decision.raw_targets, mask(&[freecam]));
}

#[test]
fn panel_open_takes_shift_m_and_no_bind_fires() {
    let (mut rig, _, _, _) = four_mods();
    rig.panel_open = true;

    let decision = rig.route(key(KEY_M, true, SHIFT));

    assert!(decision.to_panel);
    assert_eq!(decision.keybind, None);
}

#[test]
fn toggle_chord_with_alt_added_does_not_toggle_the_panel() {
    let (mut rig, _, _, minimap) = four_mods();

    let decision = rig.route(key(KEY_M, true, CTRL_SHIFT_ALT));

    assert!(!decision.toggle_panel);
    assert_eq!(decision.keybind, Some((minimap, rig.action(minimap, "toggle_minimap"), KeybindPhase::Pressed)));
}

#[test]
fn f3_shift_k_falls_back_to_the_f3_k_bind() {
    let (mut rig, _, _, minimap) = four_mods();
    rig.rebind(&[(minimap, "cycle_shadow", Chords::f3(KEY_K))]);
    rig.route(key(VK_F3, true, NO_MODS));

    let decision = rig.route(key(KEY_K, true, SHIFT));

    assert_eq!(decision.keybind, Some((minimap, rig.action(minimap, "cycle_shadow"), KeybindPhase::Pressed)));
}

#[test]
fn alt_gr_fires_the_plain_alt_bind() {
    const VK_MENU: u32 = 0x12;
    let (mut rig, _, _, minimap) = four_mods();
    rig.rebind(&[(minimap, "toggle_world_map", Chords::plain(VK_MENU))]);

    let decision = rig.route(key(VK_MENU, true, CTRL_ALT));

    assert_eq!(decision.keybind, Some((minimap, rig.action(minimap, "toggle_world_map"), KeybindPhase::Pressed)));
}

const VK_ALT: u32 = 0x12;
const VK_GRAVE: u32 = 0xC0;

struct HolderRig;

impl HolderRig {
    fn bind(action: &str, chord: Chord, capability: Capability, scope: KeyScope) -> KeybindDecl {
        KeybindDecl {
            action: action.into(),
            label: action.into(),
            default_chord: chord,
            capability,
            scope,
            config_path: format!("keys.{action}"),
        }
    }

    // H claims Input exclusively and binds `holder_binds` while it holds Input; D claims nothing and binds
    // `other_binds` globally.
    fn two_mods(holder_binds: &[(&str, Chord)], other_binds: &[(&str, Chord)]) -> (Rig, ModIndex, ModIndex) {
        let mut holder = input_mod("holder", ClaimMode::Exclusive, false, false);
        holder.keybinds = holder_binds
            .iter()
            .map(|(action, chord)| Self::bind(action, *chord, Capability::Input, KeyScope::WhileHeld))
            .collect();
        let mut other = input_mod("other", ClaimMode::Shared, false, false);
        other.claims.clear();
        other.keybinds = other_binds
            .iter()
            .map(|(action, chord)| Self::bind(action, *chord, Capability::Input, KeyScope::Global))
            .collect();
        // D registers first, so its binds come first in the matcher
        let (rig, ids) = Rig::new(vec![other, holder]);
        (rig, ids[1], ids[0])
    }
}

const ALT_ONLY: Modifiers = Modifiers { ctrl: false, shift: false, alt: true };

#[test]
fn the_input_holder_alone_gets_a_chord_another_mod_binds() {
    let (mut rig, holder, _) =
        HolderRig::two_mods(&[("peek", Chords::plain(VK_ALT))], &[("ping", Chords::plain(VK_ALT))]);
    rig.acquire(holder, Capability::Input);

    let decision = rig.route(key(VK_ALT, true, ALT_ONLY));

    assert_eq!(decision.keybind, Some((holder, rig.action(holder, "peek"), KeybindPhase::Pressed)));
}

#[test]
fn no_other_mod_bind_fires_while_a_mod_holds_input() {
    let (mut rig, holder, _) = HolderRig::two_mods(
        &[("peek", Chords::plain(VK_ALT))],
        &[("ping", Chords::plain(VK_ALT)), ("grab", Chords::plain(KEY_G))],
    );
    rig.acquire(holder, Capability::Input);

    let decision = rig.route(key(KEY_G, true, NO_MODS));

    assert_eq!(decision.keybind, None);
    assert_eq!(decision.blocked, None);
}

#[test]
fn a_fallback_chord_matches_only_the_holders_binds() {
    let (mut rig, holder, _) =
        HolderRig::two_mods(&[("add_key", Chords::plain(KEY_K))], &[("zoom", Chords::plain(VK_GRAVE))]);
    rig.acquire(holder, Capability::Input);

    let alt_k = rig.route(key(KEY_K, true, ALT_ONLY));
    rig.route(key(KEY_K, false, ALT_ONLY));
    let shift_grave = rig.route(key(VK_GRAVE, true, SHIFT));

    assert_eq!(alt_k.keybind, Some((holder, rig.action(holder, "add_key"), KeybindPhase::Pressed)));
    assert_eq!(shift_grave.keybind, None);
}

#[test]
fn without_an_input_holder_global_binds_fire_as_before() {
    let (mut rig, _, other) = HolderRig::two_mods(
        &[("peek", Chords::plain(VK_ALT))],
        &[("ping", Chords::plain(VK_ALT)), ("zoom", Chords::plain(VK_GRAVE))],
    );

    let alt = rig.route(key(VK_ALT, true, ALT_ONLY));
    rig.route(key(VK_ALT, false, NO_MODS));
    let shift_grave = rig.route(key(VK_GRAVE, true, SHIFT));

    assert_eq!(alt.keybind, Some((other, rig.action(other, "ping"), KeybindPhase::Pressed)));
    assert_eq!(shift_grave.keybind, Some((other, rig.action(other, "zoom"), KeybindPhase::Pressed)));
}

#[test]
fn a_released_input_lease_gives_other_mods_their_binds_back() {
    let (mut rig, holder, other) =
        HolderRig::two_mods(&[("peek", Chords::plain(VK_ALT))], &[("ping", Chords::plain(VK_ALT))]);
    rig.acquire(holder, Capability::Input);
    rig.arbiter.release(holder, Capability::Input, &mut rig.hub);

    let decision = rig.route(key(VK_ALT, true, ALT_ONLY));

    assert_eq!(decision.keybind, Some((other, rig.action(other, "ping"), KeybindPhase::Pressed)));
}
