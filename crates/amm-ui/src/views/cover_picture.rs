use std::sync::Arc;

use amml_ui::draw::Corner;
use egui::epaint::{Brush, RectShape};
use egui::{Color32, Painter, Rect, TextureId, Vec2, pos2, vec2};

/// A picture that fills a rect without stretching: the part of the texture that has the rect's shape, centred.
pub struct CoverPicture;

impl CoverPicture {
    /// Paints `texture`, of pixel size `size`, into `rect` with `corner`.
    pub fn paint(painter: &Painter, rect: Rect, corner: Corner, texture: TextureId, size: Vec2) {
        let brush = Brush { fill_texture_id: texture, uv: Self::uv(size, rect.size()) };
        painter.add(RectShape {
            brush: Some(Arc::new(brush)),
            ..RectShape::filled(rect, corner.radius(rect), Color32::WHITE)
        });
    }

    /// The part of the texture, in 0..1 on both axes, that fills a rect of `rect` size. A texture or rect with no
    /// size gives the whole texture.
    pub fn uv(texture: Vec2, rect: Vec2) -> Rect {
        let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        if texture.x <= 0.0 || texture.y <= 0.0 || rect.x <= 0.0 || rect.y <= 0.0 {
            return full;
        }
        let wider = texture.x / texture.y;
        let wanted = rect.x / rect.y;
        if wider > wanted {
            let kept = wanted / wider;
            Rect::from_min_size(pos2((1.0 - kept) / 2.0, 0.0), vec2(kept, 1.0))
        } else {
            let kept = wider / wanted;
            Rect::from_min_size(pos2(0.0, (1.0 - kept) / 2.0), vec2(1.0, kept))
        }
    }
}
