use amm_core::config::{ExclusiveResolution, PairKey, ResolutionBook, SuspensionResolution};
use amm_core::services::clash::ClashAnalyzer;
use amm_core::services::descriptor::DescriptorChecker;
use amm_core::services::registry::ModRegistry;
use amm_core::structs::clash::{BindRef, ClashKind, ClashReport};
use amm_core::structs::descriptor::{Capability, Chord, Claim, ClaimMode, Descriptor, KeyScope, KeybindDecl};
use amm_core::structs::registry::ModIndex;

const MINIMAP: &str = include_str!("../../../fixtures/four_mods/minimap.hcl");
const FREECAM: &str = include_str!("../../../fixtures/four_mods/freecam.hcl");
const LEVELS: &str = include_str!("../../../fixtures/four_mods/levels.hcl");
const DEJAVU: &str = include_str!("../../../fixtures/four_mods/dejavu.hcl");

const KEY_A: u32 = 0x41;
const KEY_B: u32 = 0x42;

fn chord(key: u32, ctrl: bool) -> Chord {
    Chord { key, ctrl, shift: false, alt: false, f3: false }
}

fn claim(capability: Capability, mode: ClaimMode) -> Claim {
    Claim {
        capability,
        mode,
        reason: "test".into(),
        hide_vanilla_hud: false,
        block_player_turn: false,
        pass_pointer_motion: false,
        full_block: false,
    }
}

fn bind(action: &str, key: Chord, capability: Capability, scope: KeyScope) -> KeybindDecl {
    KeybindDecl {
        action: action.into(),
        label: action.into(),
        default_chord: key,
        capability,
        scope,
        config_path: format!("keys.{action}"),
    }
}

fn descriptor(id: &str, claims: Vec<Claim>, keybinds: Vec<KeybindDecl>) -> Descriptor {
    Descriptor {
        namespace: "test".into(),
        name: id.into(),
        display_name: id.into(),
        version: "0.1.0".into(),
        author: "test".into(),
        config_path: "config.hcl".into(),
        texture_budget_mb: None,
        texture_budget_count: None,
        claims,
        keybinds,
        input_passthrough: Vec::new(),
        settings: Vec::new(),
    }
}

fn default_chords(registry: &ModRegistry) -> Vec<(ModIndex, u16, Chord)> {
    registry
        .iter()
        .flat_map(|registered| {
            registered
                .descriptor
                .keybinds
                .iter()
                .enumerate()
                .map(move |(action, keybind)| (registered.index, action as u16, keybind.default_chord))
        })
        .collect()
}

fn registry_of(descriptors: Vec<Descriptor>) -> (ModRegistry, Vec<ModIndex>) {
    let mut registry = ModRegistry::new(16);
    let mut indexes = Vec::new();
    for descriptor in descriptors {
        let Ok(index) = registry.register(descriptor, true) else {
            panic!("fixture mod did not register");
        };
        indexes.push(index);
    }
    (registry, indexes)
}

fn analyze_defaults(registry: &ModRegistry, book: &ResolutionBook) -> ClashReport {
    let chords = default_chords(registry);
    let mut analyzer = ClashAnalyzer::new();
    let report = analyzer.analyze(registry, book, &chords);
    ClashReport {
        conflicts: report.conflicts.clone(),
        interactions: report.interactions.clone(),
        truncated: report.truncated,
    }
}

fn camera_pair(first: ClaimMode, second: ClaimMode) -> (ModRegistry, Vec<ModIndex>) {
    registry_of(vec![
        descriptor("alpha", vec![claim(Capability::Camera, first)], Vec::new()),
        descriptor("beta", vec![claim(Capability::Camera, second)], Vec::new()),
    ])
}

#[test]
fn two_exclusive_claims_on_camera_are_a_conflict_with_a_badge_on_both() {
    let (registry, ix) = camera_pair(ClaimMode::Exclusive, ClaimMode::Exclusive);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert_eq!(report.conflicts.len(), 1);
    assert_eq!(report.conflicts[0].kind, ClashKind::Exclusive { capability: Capability::Camera, a: ix[0], b: ix[1] });
    assert!(!report.conflicts[0].reviewed);
    assert!(report.interactions.is_empty());
    assert_eq!(report.badge_count(ix[0]), 1);
    assert_eq!(report.badge_count(ix[1]), 1);
    assert_eq!(report.conflict_count(), 1);
}

#[test]
fn a_stored_resolution_marks_the_exclusive_clash_reviewed_and_clears_the_badge() {
    let (registry, ix) = camera_pair(ClaimMode::Exclusive, ClaimMode::Exclusive);
    let book = ResolutionBook::new()
        .with_exclusive(PairKey::new(Capability::Camera, "@test/beta", "@test/alpha"), ExclusiveResolution::DenySecond);

    let report = analyze_defaults(&registry, &book);

    assert_eq!(report.conflicts.len(), 1);
    assert!(report.conflicts[0].reviewed);
    assert_eq!(report.badge_count(ix[0]), 0);
    assert_eq!(report.badge_count(ix[1]), 0);
    assert_eq!(report.conflict_count(), 0);
}

#[test]
fn exclusive_and_shared_on_camera_is_an_interaction_without_a_badge() {
    let (registry, ix) = camera_pair(ClaimMode::Shared, ClaimMode::Exclusive);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert!(report.conflicts.is_empty());
    assert_eq!(report.interactions.len(), 1);
    assert_eq!(
        report.interactions[0].kind,
        ClashKind::Suspension { capability: Capability::Camera, exclusive: ix[1], shared: ix[0] }
    );
    assert!(!report.interactions[0].reviewed);
    assert_eq!(report.badge_count(ix[0]), 0);
    assert_eq!(report.badge_count(ix[1]), 0);
    assert_eq!(report.conflict_count(), 0);

    let book = ResolutionBook::new()
        .with_suspension(PairKey::new(Capability::Camera, "@test/alpha", "@test/beta"), SuspensionResolution::Coexist);
    assert!(analyze_defaults(&registry, &book).interactions[0].reviewed);
}

#[test]
fn two_shared_claims_on_one_capability_do_not_clash() {
    let (registry, _) = camera_pair(ClaimMode::Shared, ClaimMode::Shared);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert!(report.conflicts.is_empty());
    assert!(report.interactions.is_empty());
}

#[test]
fn the_four_spec_mods_give_one_interaction_and_no_conflict() {
    let checker = DescriptorChecker::new(128, 256);
    let descriptors: Vec<Descriptor> =
        [MINIMAP, FREECAM, LEVELS, DEJAVU].iter().map(|text| checker.parse(text).unwrap()).collect();
    let (registry, ix) = registry_of(descriptors);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert!(!report.truncated);
    assert!(report.conflicts.is_empty());
    assert_eq!(report.interactions.len(), 1);
    assert_eq!(
        report.interactions[0].kind,
        ClashKind::Suspension { capability: Capability::Camera, exclusive: ix[3], shared: ix[1] }
    );
    assert_eq!(report.conflict_count(), 0);
}

#[test]
fn two_global_binds_with_one_chord_in_two_mods_clash() {
    let (registry, ix) = registry_of(vec![
        descriptor("alpha", Vec::new(), vec![bind("go", chord(KEY_A, true), Capability::Overlay, KeyScope::Global)]),
        descriptor("beta", Vec::new(), vec![bind("run", chord(KEY_A, true), Capability::Hud, KeyScope::Global)]),
    ]);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert_eq!(report.conflicts.len(), 1);
    assert_eq!(
        report.conflicts[0].kind,
        ClashKind::Key {
            chord: chord(KEY_A, true),
            a: BindRef { mod_index: ix[0], action: 0 },
            b: BindRef { mod_index: ix[1], action: 0 },
        }
    );
    assert_eq!(report.badge_count(ix[0]), 1);
    assert_eq!(report.badge_count(ix[1]), 1);
}

#[test]
fn same_mod_binds_with_one_chord_are_reported() {
    let (registry, ix) = registry_of(vec![
        descriptor(
            "alpha",
            vec![claim(Capability::Input, ClaimMode::Exclusive)],
            vec![
                bind("one", chord(KEY_A, false), Capability::Overlay, KeyScope::Global),
                bind("two", chord(KEY_A, true), Capability::Overlay, KeyScope::Global),
                bind("again", chord(KEY_A, false), Capability::Overlay, KeyScope::Global),
                bind("held", chord(KEY_B, false), Capability::Input, KeyScope::WhileHeld),
                bind("held_too", chord(KEY_B, false), Capability::Input, KeyScope::WhileHeld),
            ],
        ),
        descriptor("beta", Vec::new(), vec![bind("other", chord(KEY_B, true), Capability::Hud, KeyScope::Global)]),
    ]);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert_eq!(report.conflicts.len(), 2);
    assert_eq!(
        report.conflicts[0].kind,
        ClashKind::Key {
            chord: chord(KEY_A, false),
            a: BindRef { mod_index: ix[0], action: 0 },
            b: BindRef { mod_index: ix[0], action: 2 },
        }
    );
    assert_eq!(
        report.conflicts[1].kind,
        ClashKind::Key {
            chord: chord(KEY_B, false),
            a: BindRef { mod_index: ix[0], action: 3 },
            b: BindRef { mod_index: ix[0], action: 4 },
        }
    );
    assert_eq!(report.badge_count(ix[1]), 0);
}

fn global_and_held(input_mode: ClaimMode) -> ClashReport {
    let (registry, _) = registry_of(vec![
        descriptor(
            "alpha",
            Vec::new(),
            vec![bind("toggle", chord(KEY_A, false), Capability::Overlay, KeyScope::Global)],
        ),
        descriptor(
            "beta",
            vec![claim(Capability::Input, input_mode)],
            vec![bind("move", chord(KEY_A, false), Capability::Input, KeyScope::WhileHeld)],
        ),
    ]);
    analyze_defaults(&registry, &ResolutionBook::new())
}

#[test]
fn global_and_while_held_on_shared_input_clash() {
    let report = global_and_held(ClaimMode::Shared);

    assert_eq!(report.conflicts.len(), 1);
    assert!(matches!(report.conflicts[0].kind, ClashKind::Key { .. }));
}

#[test]
fn global_and_while_held_on_exclusive_input_do_not_clash() {
    let report = global_and_held(ClaimMode::Exclusive);

    assert!(report.conflicts.is_empty());
}

fn two_held(second_mode: ClaimMode, second_capability: Capability) -> ClashReport {
    let (registry, _) = registry_of(vec![
        descriptor(
            "alpha",
            vec![claim(Capability::Camera, ClaimMode::Exclusive)],
            vec![bind("hold", chord(KEY_A, false), Capability::Camera, KeyScope::WhileHeld)],
        ),
        descriptor(
            "beta",
            vec![claim(second_capability, second_mode)],
            vec![bind("hold", chord(KEY_A, false), second_capability, KeyScope::WhileHeld)],
        ),
    ]);
    analyze_defaults(&registry, &ResolutionBook::new())
}

#[test]
fn while_held_binds_on_clashing_capabilities_do_not_clash() {
    let report = two_held(ClaimMode::Shared, Capability::Camera);

    assert!(report.conflicts.iter().all(|clash| !matches!(clash.kind, ClashKind::Key { .. })));
}

#[test]
fn while_held_binds_on_compatible_capabilities_clash() {
    let report = two_held(ClaimMode::Shared, Capability::Input);

    assert_eq!(report.conflicts.len(), 1);
    assert!(matches!(report.conflicts[0].kind, ClashKind::Key { .. }));
}

#[test]
fn key_clash_is_never_reviewed() {
    let (registry, _) = registry_of(vec![
        descriptor("alpha", Vec::new(), vec![bind("go", chord(KEY_A, false), Capability::Overlay, KeyScope::Global)]),
        descriptor("beta", Vec::new(), vec![bind("go", chord(KEY_A, false), Capability::Overlay, KeyScope::Global)]),
    ]);
    let book = ResolutionBook::new()
        .with_exclusive(PairKey::new(Capability::Overlay, "@test/alpha", "@test/beta"), ExclusiveResolution::DenySecond)
        .with_suspension(PairKey::new(Capability::Overlay, "@test/alpha", "@test/beta"), SuspensionResolution::Coexist);

    let report = analyze_defaults(&registry, &book);

    assert_eq!(report.conflicts.len(), 1);
    assert!(!report.conflicts[0].reviewed);
    assert_eq!(report.conflict_count(), 1);
}

#[test]
fn disabled_mods_are_left_out() {
    let (mut registry, ix) = registry_of(vec![
        descriptor(
            "alpha",
            vec![claim(Capability::Camera, ClaimMode::Exclusive)],
            vec![bind("go", chord(KEY_A, false), Capability::Overlay, KeyScope::Global)],
        ),
        descriptor(
            "beta",
            vec![claim(Capability::Camera, ClaimMode::Exclusive)],
            vec![bind("go", chord(KEY_A, false), Capability::Overlay, KeyScope::Global)],
        ),
    ]);
    registry.set_enabled(ix[1], false);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert!(report.conflicts.is_empty());
    assert!(report.interactions.is_empty());
}

#[test]
fn a_second_analysis_replaces_the_first_report() {
    let (mut registry, ix) = camera_pair(ClaimMode::Exclusive, ClaimMode::Exclusive);
    let book = ResolutionBook::new();
    let mut analyzer = ClashAnalyzer::new();
    assert_eq!(analyzer.analyze(&registry, &book, &[]).conflict_count(), 1);

    registry.set_enabled(ix[0], false);

    assert_eq!(analyzer.analyze(&registry, &book, &[]).conflict_count(), 0);
}

#[test]
fn key_clashes_stop_at_the_cap_when_every_bind_shares_one_chord() {
    let descriptors: Vec<Descriptor> = (0..16)
        .map(|n| {
            let keybinds = (0..128)
                .map(|b| bind(&format!("a{b}"), chord(KEY_A, false), Capability::Overlay, KeyScope::Global))
                .collect();
            descriptor(&format!("mod{n}"), Vec::new(), keybinds)
        })
        .collect();
    let (registry, _) = registry_of(descriptors);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert_eq!(report.conflicts.len(), ClashAnalyzer::MAX_KEY_CLASHES);
    assert!(report.truncated);
}

const KEY_D: u32 = 0x44;
const KEY_J: u32 = 0x4A;
const KEY_K: u32 = 0x4B;
const VK_EQUALS: u32 = 0xBB;

fn with(key: u32, ctrl: bool, shift: bool, alt: bool, f3: bool) -> Chord {
    Chord { key, ctrl, shift, alt, f3 }
}

fn fallbacks(report: &ClashReport) -> Vec<ClashKind> {
    report
        .interactions
        .iter()
        .map(|clash| clash.kind)
        .filter(|kind| matches!(kind, ClashKind::Fallback { .. }))
        .collect()
}

#[test]
fn plain_equals_and_other_mods_ctrl_equals_are_a_fallback_interaction() {
    let (registry, ix) = registry_of(vec![
        descriptor(
            "alpha",
            Vec::new(),
            vec![bind("zoom_in", chord(VK_EQUALS, false), Capability::Hud, KeyScope::Global)],
        ),
        descriptor(
            "beta",
            Vec::new(),
            vec![bind("bigger", chord(VK_EQUALS, true), Capability::Overlay, KeyScope::WhileHeld)],
        ),
    ]);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert!(report.conflicts.is_empty());
    assert_eq!(
        fallbacks(&report),
        vec![ClashKind::Fallback {
            chord: chord(VK_EQUALS, true),
            specific: BindRef { mod_index: ix[1], action: 0 },
            fallback: BindRef { mod_index: ix[0], action: 0 },
        }]
    );
    assert!(!report.interactions[0].reviewed);
    assert!(report.interactions[0].kind.involves(ix[0]));
    assert!(report.interactions[0].kind.involves(ix[1]));
    assert_eq!(report.badge_count(ix[0]), 0);
    assert_eq!(report.badge_count(ix[1]), 0);
}

#[test]
fn same_mod_k_and_ctrl_k_are_not_reported() {
    let (registry, _) = registry_of(vec![descriptor(
        "alpha",
        Vec::new(),
        vec![
            bind("cycle", chord(KEY_K, false), Capability::Hud, KeyScope::Global),
            bind("reverse", chord(KEY_K, true), Capability::Hud, KeyScope::WhileHeld),
        ],
    )]);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert!(fallbacks(&report).is_empty());
}

#[test]
fn different_f3_is_not_reported() {
    let (registry, _) = registry_of(vec![
        descriptor("alpha", Vec::new(), vec![bind("go", chord(KEY_K, false), Capability::Hud, KeyScope::Global)]),
        descriptor(
            "beta",
            Vec::new(),
            vec![bind("go", with(KEY_K, true, false, false, true), Capability::Overlay, KeyScope::WhileHeld)],
        ),
    ]);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert!(fallbacks(&report).is_empty());
}

#[test]
fn different_keys_are_not_reported() {
    let (registry, _) = registry_of(vec![
        descriptor("alpha", Vec::new(), vec![bind("go", chord(KEY_K, false), Capability::Hud, KeyScope::Global)]),
        descriptor("beta", Vec::new(), vec![bind("go", chord(KEY_J, true), Capability::Overlay, KeyScope::WhileHeld)]),
    ]);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert!(fallbacks(&report).is_empty());
}

#[test]
fn while_held_specific_on_exclusive_input_over_a_global_fallback_is_reported() {
    let (registry, ix) = registry_of(vec![
        descriptor(
            "alpha",
            Vec::new(),
            vec![bind("toggle", chord(KEY_A, false), Capability::Overlay, KeyScope::Global)],
        ),
        descriptor(
            "beta",
            vec![claim(Capability::Input, ClaimMode::Exclusive)],
            vec![bind("move", chord(KEY_A, true), Capability::Input, KeyScope::WhileHeld)],
        ),
    ]);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert_eq!(
        fallbacks(&report),
        vec![ClashKind::Fallback {
            chord: chord(KEY_A, true),
            specific: BindRef { mod_index: ix[1], action: 0 },
            fallback: BindRef { mod_index: ix[0], action: 0 },
        }]
    );
}

#[test]
fn global_specific_alt_d_over_a_while_held_d_is_not_reported() {
    let alt_d = with(KEY_D, false, false, true, false);
    let (registry, _) = registry_of(vec![
        descriptor("hotbar", Vec::new(), vec![bind("rotate_up", alt_d, Capability::Input, KeyScope::Global)]),
        descriptor(
            "freecam",
            vec![claim(Capability::Input, ClaimMode::Shared)],
            vec![bind("fly_right", chord(KEY_D, false), Capability::Input, KeyScope::WhileHeld)],
        ),
    ]);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert!(fallbacks(&report).is_empty());
}

#[test]
fn fallback_entries_stop_at_the_bound_and_set_truncated() {
    // sixteen mods: one per Ctrl/Shift/Alt set and half of 256 keys, so each key has 19 fallback pairs, 4864 in all
    let descriptors: Vec<Descriptor> = (0..16u32)
        .map(|n| {
            let (set, half) = (n % 8, n / 8);
            let keybinds = (0..128u32)
                .map(|b| {
                    let key = with(0x1000 + half * 128 + b, set & 1 != 0, set & 2 != 0, set & 4 != 0, false);
                    bind(&format!("a{b}"), key, Capability::Overlay, KeyScope::WhileHeld)
                })
                .collect();
            descriptor(&format!("mod{n}"), Vec::new(), keybinds)
        })
        .collect();
    let (registry, _) = registry_of(descriptors);

    let report = analyze_defaults(&registry, &ResolutionBook::new());

    assert!(report.conflicts.is_empty());
    assert_eq!(fallbacks(&report).len(), ClashAnalyzer::MAX_KEY_CLASHES);
    assert!(report.truncated);
}
