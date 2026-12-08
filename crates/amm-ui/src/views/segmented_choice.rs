use amm_core::structs::descriptor::EnumOption;
use amml_i18n::text::{Text, UserText};
use amml_ui::draw::{Corner, Draw, TextFit, TextStyle, TypeSize};
use amml_ui::font::FontFace;
use amml_ui::state::{InteractionState, StateStyle};
use amml_ui::tokens::{ColorToken, SpacingToken, color, spacing};
use egui::{Align2, CursorIcon, Id, Rect, Response, Sense, Ui, pos2, vec2};

/// An enum setting drawn as one track of options, the chosen one filled. It hugs its options.
pub struct SegmentedChoice;

impl SegmentedChoice {
    /// Paper: Mod manager, `Servers · list`, the segmented control: the padding between track and options.
    const PAD: f32 = 3.0;
    /// Paper: Mod manager, `Servers · list`, the gap between two options.
    const GAP: f32 = 2.0;
    /// Paper: Mod manager, `Servers · list`, an option's padding left and right.
    const OPTION_PAD_X: f32 = 14.0;
    /// Paper: Mod manager, `Servers · list`, an option's padding above and below.
    const OPTION_PAD_Y: f32 = 6.0;
    const SELECTED: TextStyle = TextStyle::new(TypeSize::Label, FontFace::Semibold);
    const OTHER: TextStyle = TextStyle::new(TypeSize::Label, FontFace::Regular);

    /// Shows the options with the one equal to `value` chosen; `edit` gets the value of an option the person clicked.
    pub fn show(
        ui: &mut Ui,
        id: Id,
        options: &[EnumOption],
        value: &hcl::Value,
        edit: &mut Option<hcl::Value>,
    ) -> Response {
        let selected = options.iter().position(|option| option.value == *value);
        let widths: Vec<f32> = options
            .iter()
            .map(|option| Draw::measure(ui.ctx(), &option.label, Self::SELECTED).x.ceil() + 2.0 * Self::OPTION_PAD_X)
            .collect();
        let border = <spacing::Border as SpacingToken>::VALUE;
        let inset = Self::PAD + border;
        let gaps = Self::GAP * options.len().saturating_sub(1) as f32;
        let height = TypeSize::Label.line_height() + 2.0 * Self::OPTION_PAD_Y + 2.0 * inset;
        let size = vec2(widths.iter().sum::<f32>() + gaps + 2.0 * inset, height);
        let (track, mut response) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter();
        Draw::fill(painter, track, Corner::Control, <color::BgField as ColorToken>::VALUE);
        Draw::stroke(painter, track, Corner::Control, <color::LineStrong as ColorToken>::VALUE);
        let mut left = track.left() + inset;
        for (position, option) in options.iter().enumerate() {
            let cell = Rect::from_min_max(
                pos2(left, track.top() + inset),
                pos2(left + widths[position], track.bottom() - inset),
            );
            left += widths[position] + Self::GAP;
            let part = ui.interact(cell, id.with(position), Sense::click());
            let state = InteractionState::of(&part, true).inner();
            let chosen = selected == Some(position);
            let (fill, style, colour) = if chosen {
                (StateStyle::Soft, Self::SELECTED, <color::Text as ColorToken>::VALUE)
            } else if state == InteractionState::Rest {
                (StateStyle::Clear, Self::OTHER, <color::TextDim as ColorToken>::VALUE)
            } else {
                (StateStyle::Clear, Self::OTHER, <color::Text as ColorToken>::VALUE)
            };
            Draw::fill(ui.painter(), cell, Corner::Small, fill.fill(state));
            let label = Text::user(UserText::from_model(option.label.clone()));
            Draw::text(
                ui.painter(),
                cell.center(),
                Align2::CENTER_CENTER,
                &label,
                style,
                colour,
                TextFit::Truncate(cell.width()),
            );
            if part.clicked() && !chosen {
                *edit = Some(option.value.clone());
                response.mark_changed();
            }
            response |= part.on_hover_cursor(CursorIcon::PointingHand);
        }
        response
    }
}
