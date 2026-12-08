use amml_ui::tokens::{ColorToken, color};
use egui::{Painter, Rect, Response, Sense, Ui, Vec2, pos2, vec2};

/// The six-dot handle of a list row; dragging it reorders the row.
pub struct GripHandle;

impl GripHandle {
    /// Paper: Mod manager, `Servers · list`, a row's grip.
    pub const SIZE: Vec2 = vec2(12.0, 20.0);
    /// Paper: Mod manager, `Servers · list`, the dot radius.
    const DOT: f32 = 1.6;
    /// Paper: Mod manager, `Servers · list`, the dot centres in the grip's box.
    const DOTS: [(f32, f32); 6] = [(3.0, 4.0), (9.0, 4.0), (3.0, 10.0), (9.0, 10.0), (3.0, 16.0), (9.0, 16.0)];

    /// Allocates the handle; the response senses drags.
    pub fn show(ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(Self::SIZE, Sense::drag());
        Self::paint(ui.painter(), rect);
        response
    }

    fn paint(painter: &Painter, rect: Rect) {
        for (x, y) in Self::DOTS {
            painter.circle_filled(
                pos2(rect.left() + x, rect.top() + y),
                Self::DOT,
                <color::TextFaint as ColorToken>::VALUE,
            );
        }
    }
}
