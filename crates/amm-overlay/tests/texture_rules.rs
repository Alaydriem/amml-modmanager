use amm_abi::types::AmmTextureDelta;
use amm_ffi::types::AmmHostLayer;
use amm_overlay::TextureRules;

// a 2 x 2 delta at (0, 0) whose 16 bytes start at byte 4
fn delta() -> AmmTextureDelta {
    AmmTextureDelta { id: 1, sampler: 0, full: 1, x: 0, y: 0, width: 2, height: 2, byte_offset: 4, byte_len: 16 }
}

#[test]
fn the_pixels_of_a_delta_are_its_bytes() {
    let bytes: Vec<u8> = (0..24).collect();

    assert_eq!(TextureRules::pixels_of(&delta(), &bytes), Some(&bytes[4..20]));
}

#[test]
fn a_delta_whose_bytes_are_short_or_empty_is_none() {
    let bytes = [0u8; 20];
    let short_length = AmmTextureDelta { byte_len: 15, ..delta() };
    let past_the_end = AmmTextureDelta { byte_offset: 5, ..delta() };
    let no_width = AmmTextureDelta { width: 0, ..delta() };
    let no_height = AmmTextureDelta { height: 0, ..delta() };
    let huge = AmmTextureDelta { width: 65_536, height: 65_536, ..delta() };

    for delta in [short_length, past_the_end, no_width, no_height, huge] {
        assert_eq!(TextureRules::pixels_of(&delta, &bytes), None, "{delta:?}");
    }
}

#[test]
fn a_partial_delta_fits_only_inside_the_texture() {
    let at = |x, y| AmmTextureDelta { x, y, full: 0, ..delta() };

    assert!(TextureRules::fits(&at(2, 2), 4, 4));
    assert!(!TextureRules::fits(&at(3, 2), 4, 4));
    assert!(!TextureRules::fits(&at(2, 3), 4, 4));
    assert!(!TextureRules::fits(&at(u32::MAX, 0), 4, 4));
}

#[test]
fn the_mods_stop_below_the_limit_and_the_manager_at_it() {
    let mods_full = TextureRules::MAX_TEXTURES - TextureRules::MANAGER_RESERVED;

    assert_eq!(mods_full, 8128);
    assert!(TextureRules::has_room(0, mods_full - 1));
    assert!(!TextureRules::has_room(0, mods_full));
    assert!(TextureRules::has_room(AmmHostLayer::MANAGER, mods_full));
    assert!(!TextureRules::has_room(AmmHostLayer::MANAGER, TextureRules::MAX_TEXTURES));
}

#[test]
fn a_delta_whose_size_does_not_fit_64_bits_is_none() {
    // 2^31 x 2^31 x 4 bytes is 2^64
    let delta = AmmTextureDelta { width: 1 << 31, height: 1 << 31, ..delta() };

    assert_eq!(TextureRules::pixels_of(&delta, &[0u8; 20]), None);
}
