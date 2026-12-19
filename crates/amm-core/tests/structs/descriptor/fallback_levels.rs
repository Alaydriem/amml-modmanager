use amm_core::structs::descriptor::Chord;

const KEY_D: u32 = 0x44;
const KEY_J: u32 = 0x4A;

fn chord(key: u32, ctrl: bool, shift: bool, alt: bool, f3: bool) -> Chord {
    Chord { key, ctrl, shift, alt, f3 }
}

fn levels(start: Chord) -> Vec<Vec<Chord>> {
    start.fallback_levels().map(|level| level.chords().to_vec()).collect()
}

#[test]
fn fallback_levels_of_ctrl_shift_alt_are_three_three_one() {
    let start = chord(KEY_D, true, true, true, false);

    let found = levels(start);

    let sizes: Vec<usize> = found.iter().map(Vec::len).collect();
    assert_eq!(sizes, vec![3, 3, 1]);
    let mut first = found[0].clone();
    first.sort_unstable();
    let mut expected = vec![
        chord(KEY_D, true, true, false, false),
        chord(KEY_D, true, false, true, false),
        chord(KEY_D, false, true, true, false),
    ];
    expected.sort_unstable();
    assert_eq!(first, expected);
    assert_eq!(found[2], vec![chord(KEY_D, false, false, false, false)]);
    assert!(found.iter().flatten().all(|c| c.key == KEY_D && !c.f3));
}

#[test]
fn fallback_levels_of_alt_shift_d_start_with_alt_d_and_shift_d() {
    let found = levels(chord(KEY_D, false, true, true, false));

    assert_eq!(found.len(), 2);
    let mut first = found[0].clone();
    first.sort_unstable();
    let mut expected = vec![chord(KEY_D, false, true, false, false), chord(KEY_D, false, false, true, false)];
    expected.sort_unstable();
    assert_eq!(first, expected);
    assert_eq!(found[1], vec![chord(KEY_D, false, false, false, false)]);
}

#[test]
fn fallback_levels_of_a_bare_key_are_empty() {
    assert!(levels(chord(KEY_D, false, false, false, false)).is_empty());
    assert!(levels(chord(KEY_D, false, false, false, true)).is_empty());
}

#[test]
fn fallback_levels_keep_f3() {
    let found = levels(chord(KEY_J, false, true, true, true));

    assert_eq!(found.len(), 2);
    let mut first = found[0].clone();
    first.sort_unstable();
    let mut expected = vec![chord(KEY_J, false, true, false, true), chord(KEY_J, false, false, true, true)];
    expected.sort_unstable();
    assert_eq!(first, expected);
    assert_eq!(found[1], vec![chord(KEY_J, false, false, false, true)]);
    assert!(found.iter().flatten().all(|c| c.f3));
}
