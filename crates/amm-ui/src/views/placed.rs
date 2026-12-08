use egui::{Rect, Response, Ui, UiBuilder};

/// A widget shown inside a rect the parent already reserved. The parent's cursor does not move.
pub struct Placed;

impl Placed {
    pub fn show(ui: &mut Ui, rect: Rect, widget: impl FnOnce(&mut Ui) -> Response) -> Response {
        widget(&mut ui.new_child(UiBuilder::new().max_rect(rect)))
    }
}
