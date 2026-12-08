use amml_ui::draw::Draw;
use egui::{Color32, Painter, Rect, Shape};

/// A dashed rectangle outline, the border of an empty picture place.
pub struct DashedBox;

impl DashedBox {
    /// Paper: Mod manager, `Servers · full length`, the empty logo tile: the dash length.
    const DASH: f32 = 4.0;
    /// Paper: Mod manager, `Servers · full length`, the empty logo tile: the gap between dashes.
    const GAP: f32 = 3.0;

    /// Paints a one pixel dashed outline just inside `rect`.
    pub fn paint(painter: &Painter, rect: Rect, colour: Color32) {
        let inner = rect.shrink(0.5);
        let corners =
            [inner.left_top(), inner.right_top(), inner.right_bottom(), inner.left_bottom(), inner.left_top()];
        painter.extend(Shape::dashed_line(&corners, Draw::border(colour), Self::DASH, Self::GAP));
    }
}
