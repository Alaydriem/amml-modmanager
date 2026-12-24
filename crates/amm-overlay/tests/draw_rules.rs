use amm_abi::types::AmmDrawCmd;
use amm_overlay::{ClipRect, DrawRules};

fn cmd(index_offset: u32, index_count: u32) -> AmmDrawCmd {
    AmmDrawCmd { texture: 1, index_offset, index_count, clip: [0.0; 4], shader: 0, sampler: 0 }
}

#[test]
fn a_range_inside_the_mesh_is_drawn_up_to_its_last_index() {
    assert_eq!(DrawRules::command_range(&cmd(3, 3), 6), Some(3..6));
}

#[test]
fn a_range_that_is_empty_or_ends_past_the_indices_is_none() {
    for (offset, count) in [(0, 0), (3, 4), (7, 1), (1, u32::MAX)] {
        assert_eq!(DrawRules::command_range(&cmd(offset, count), 6), None, "{offset} {count}");
    }
}

#[test]
fn a_clip_is_cut_to_the_target_and_grown_to_whole_pixels() {
    let clip = DrawRules::clip([-10.0, 1.5, 200.0, 20.25], 64, 32);

    assert_eq!(clip, Some(ClipRect { left: 0, top: 1, right: 64, bottom: 21 }));
}

#[test]
fn a_clip_with_nothing_inside_the_target_is_none() {
    for clip in [[64.0, 0.0, 80.0, 16.0], [0.0, 32.0, 16.0, 48.0], [-16.0, 0.0, 0.0, 16.0], [10.0, 10.0, 10.0, 20.0]] {
        assert_eq!(DrawRules::clip(clip, 64, 32), None, "{clip:?}");
    }
}

#[test]
fn a_clip_with_an_edge_that_is_not_finite_is_none() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for edge in 0..4 {
            let mut clip = [0.0, 0.0, 16.0, 16.0];
            clip[edge] = bad;
            assert_eq!(DrawRules::clip(clip, 64, 32), None, "{clip:?}");
        }
    }
}
