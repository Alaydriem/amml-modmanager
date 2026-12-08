use amml_i18n::text::Text;
use amml_ui::draw::{Draw, TextFit, TextStyle};
use amml_ui::text::UiText;
use egui::{Color32, Response, Sense, Ui, vec2};

/// A paragraph in one style and colour, wrapped to the width left in the `Ui`.
pub struct TextLine;

impl TextLine {
    pub fn show(ui: &mut Ui, text: &Text, style: TextStyle, colour: Color32) -> Response {
        let width = ui.available_width();
        let words = UiText::resolve(ui.ctx(), text);
        let galley = Draw::galley(ui.painter(), &words, style, colour, TextFit::Wrap(width));
        let (rect, response) = ui.allocate_exact_size(vec2(width, galley.size().y), Sense::hover());
        ui.painter().galley(rect.min, galley, colour);
        response
    }
}
