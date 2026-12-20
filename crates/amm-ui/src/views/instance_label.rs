use amml_i18n::text::{Args, Text, UserText};
use amml_ui::draw::{Draw, TextFit, TextStyle, TypeSize};
use amml_ui::font::FontFace;
use amml_ui::text::UiText;
use amml_ui::tokens::{ColorToken, SpacingToken, color, spacing};
use egui::{Rect, Ui, pos2};

use crate::AmmMessage;
use crate::model::PanelModel;

/// The running game instance, `AMML / <instance>`, on one line directly above the corner row, its right edge on the
/// row's right edge. It is drawn in the look of Paper `Widget / Caption`: `--text-caption` in `--color-text-faint`.
pub struct InstanceLabelView;

impl InstanceLabelView {
    const STYLE: TextStyle = TextStyle::new(TypeSize::Caption, FontFace::Regular);

    /// Draws the label above `corner`, the rect of the corner row, and returns its rect in points. Draws nothing and
    /// returns `None` when the loader gave no instance folder.
    pub fn show(ui: &mut Ui, corner: Rect, model: &PanelModel) -> Option<Rect> {
        let instance = model.instance_name()?;
        let text = Text::format(
            AmmMessage::InstanceLabel,
            Args::new().user("instance", UserText::from_model(instance.to_owned())),
        );
        let words = UiText::resolve(ui.ctx(), &text);
        let colour = <color::TextFaint as ColorToken>::VALUE;
        let galley = Draw::galley(ui.painter(), &words, Self::STYLE, colour, TextFit::Line);
        let gap = <spacing::S as SpacingToken>::VALUE;
        let size = galley.size();
        let top_left = pos2(corner.max.x - size.x, corner.min.y - gap - size.y);
        ui.painter().galley(top_left, galley, colour);
        Some(Rect::from_min_size(top_left, size))
    }
}
