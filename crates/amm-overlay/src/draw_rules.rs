use std::ops::Range;

use amm_abi::types::AmmDrawCmd;

use crate::clip_rect::ClipRect;

/// What a renderer of any graphics API does with a draw command.
pub struct DrawRules;

impl DrawRules {
    /// The indices `cmd` draws, counted from the first index of its mesh of `index_count` indices. `None` when the
    /// command draws nothing or reaches past the mesh.
    pub fn command_range(cmd: &AmmDrawCmd, index_count: usize) -> Option<Range<u32>> {
        let offset = cmd.index_offset as usize;
        if cmd.index_count == 0 || offset > index_count || cmd.index_count as usize > index_count - offset {
            return None;
        }
        Some(cmd.index_offset..cmd.index_offset.checked_add(cmd.index_count)?)
    }

    /// The clip rectangle `[left, top, right, bottom]` of a command in whole pixels, cut to a target of `width` x
    /// `height` in case the target was resized after the frame was composed. `None` when an edge is not finite or
    /// nothing is left.
    pub fn clip(clip: [f32; 4], width: u32, height: u32) -> Option<ClipRect> {
        if clip.iter().any(|edge| !edge.is_finite()) {
            return None;
        }
        let (width, height) = (width as f32, height as f32);
        let rect = ClipRect {
            left: clip[0].clamp(0.0, width).floor() as u32,
            top: clip[1].clamp(0.0, height).floor() as u32,
            right: clip[2].clamp(0.0, width).ceil() as u32,
            bottom: clip[3].clamp(0.0, height).ceil() as u32,
        };
        (rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
    }
}
