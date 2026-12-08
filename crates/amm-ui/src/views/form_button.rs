use amml_i18n::text::Text;
use amml_ui::draw::{Corner, Draw, TextFit, TextStyle, TypeSize};
use amml_ui::font::FontFace;
use amml_ui::icon::IconSize;
use amml_ui::state::{InteractionState, StateStyle};
use amml_ui::text::UiText;
use amml_ui::tokens::rule::FocusRing;
use amml_ui::tokens::{ColorToken, SpacingToken, color, spacing};
use amml_ui::widget::Tooltip;
use egui::{Align2, Color32, CursorIcon, Painter, Rect, Response, Sense, Ui, Vec2, pos2, vec2};

/// The looks of a button in a list head, a record editor and an image tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormButtonKind {
    /// The accent fill, white label and glyph: Add.
    Accent,
    /// A line-strong border on no fill, dim glyph: Move up and Move down.
    Outline,
    /// The outline look with the danger colour on glyph and label: Remove.
    Danger,
    /// The field fill with a line-strong border and a label: Choose image.
    Field,
}

/// A button with an optional glyph (a Segoe Fluent Icons code point) and an optional label, in one `FormButtonKind`.
/// A button with no label shows its tooltip on hover.
pub struct FormButton {
    kind: FormButtonKind,
    icon: Option<char>,
    label: Option<Text>,
    tooltip: Option<Text>,
}

impl FormButton {
    /// Paper: Mod manager, `Servers · full length`, the Add, Remove and Move buttons: the height.
    const HEIGHT: f32 = 32.0;
    /// Paper: Mod manager, `Servers · full length`, Remove: the padding left and right.
    const OUTLINE_PAD_X: f32 = 12.0;
    /// Paper: Mod manager, `Servers · full length`, Remove: the gap between glyph and label.
    const OUTLINE_GAP: f32 = 6.0;
    /// Paper: Mod manager, `Servers · full length`, Choose image: the padding left and right.
    const FIELD_PAD_X: f32 = 12.0;
    /// Paper: Mod manager, `Servers · full length`, Choose image: the padding above and below.
    const FIELD_PAD_Y: f32 = 5.0;
    /// The add glyph.
    pub const ADD: char = '\u{E710}';
    /// The up arrow glyph.
    pub const UP: char = '\u{E74A}';
    /// The down arrow glyph.
    pub const DOWN: char = '\u{E74B}';
    /// The trash glyph.
    pub const DELETE: char = '\u{E74D}';
    const LABEL: TextStyle = TextStyle::new(TypeSize::Label, FontFace::Semibold);

    pub fn new(kind: FormButtonKind, icon: Option<char>, label: Option<Text>, tooltip: Option<Text>) -> Self {
        Self { kind, icon, label, tooltip }
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        self.show_enabled(ui, true)
    }

    /// Shows the button; when `enabled` is false it is dimmed and takes no click.
    pub fn show_enabled(self, ui: &mut Ui, enabled: bool) -> Response {
        let size = self.size(ui);
        let sense = if enabled { Sense::click() } else { Sense::hover() };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        let state = InteractionState::of(&response, enabled);
        self.paint(ui.painter(), rect, state);
        if !enabled {
            return response;
        }
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        match self.tooltip {
            Some(text) => Tooltip::new(text).attach(response),
            None => response,
        }
    }

    fn paint(&self, painter: &Painter, rect: Rect, state: InteractionState) {
        let painter = &state.painter(painter);
        if state == InteractionState::Focused {
            FocusRing::paint(painter, rect, Corner::Control.radius(rect));
        }
        let fill = match self.kind {
            FormButtonKind::Accent => StateStyle::Accent,
            FormButtonKind::Field => StateStyle::Field,
            FormButtonKind::Outline | FormButtonKind::Danger => StateStyle::Clear,
        };
        Draw::fill(painter, rect, Corner::Control, fill.fill(state));
        if self.kind != FormButtonKind::Accent {
            Draw::stroke(painter, rect, Corner::Control, <color::LineStrong as ColorToken>::VALUE);
        }
        let colour = self.colour();
        let icon_side = IconSize::Small.points();
        let label = self.label.as_ref().map(|text| UiText::resolve(painter.ctx(), text));
        let galley = label.map(|text| Draw::galley(painter, &text, Self::LABEL, colour, TextFit::Line));
        let label_width = galley.as_ref().map_or(0.0, |galley| galley.size().x);
        let gap = self.gap();
        let icon_width = self.icon.map_or(0.0, |_| icon_side);
        let between = if self.icon.is_some() && galley.is_some() { gap } else { 0.0 };
        let group = icon_width + between + label_width;
        let mut left = rect.center().x - group / 2.0;
        if let Some(icon) = self.icon {
            painter.text(
                pos2(left + icon_side / 2.0, rect.center().y),
                Align2::CENTER_CENTER,
                icon,
                FontFace::Icons.id(icon_side),
                colour,
            );
            left += icon_side + between;
        }
        if let Some(galley) = galley {
            painter.galley(pos2(left, rect.center().y - galley.size().y / 2.0), galley, colour);
        }
    }

    /// The size the button takes.
    pub fn size(&self, ui: &Ui) -> Vec2 {
        let label = self.label.as_ref().map_or(0.0, |text| {
            let words = UiText::resolve(ui.ctx(), text);
            Draw::measure(ui.ctx(), &words, Self::LABEL).x.ceil()
        });
        let icon = self.icon.map_or(0.0, |_| IconSize::Small.points());
        let between = if self.icon.is_some() && self.label.is_some() { self.gap() } else { 0.0 };
        match self.kind {
            FormButtonKind::Field => {
                vec2(label + 2.0 * Self::FIELD_PAD_X, TypeSize::Label.line_height() + 2.0 * Self::FIELD_PAD_Y)
            }
            _ if self.label.is_none() => vec2(Self::HEIGHT, Self::HEIGHT),
            FormButtonKind::Accent => {
                vec2(icon + between + label + 2.0 * <spacing::ButtonX as SpacingToken>::VALUE, Self::HEIGHT)
            }
            FormButtonKind::Outline | FormButtonKind::Danger => {
                vec2(icon + between + label + 2.0 * Self::OUTLINE_PAD_X, Self::HEIGHT)
            }
        }
    }

    fn gap(&self) -> f32 {
        match self.kind {
            FormButtonKind::Accent => <spacing::S as SpacingToken>::VALUE,
            _ => Self::OUTLINE_GAP,
        }
    }

    fn colour(&self) -> Color32 {
        match self.kind {
            FormButtonKind::Accent => <color::OnAccent as ColorToken>::VALUE,
            FormButtonKind::Danger => <color::Danger as ColorToken>::VALUE,
            FormButtonKind::Outline if self.label.is_none() => <color::TextDim as ColorToken>::VALUE,
            FormButtonKind::Outline | FormButtonKind::Field => <color::Text as ColorToken>::VALUE,
        }
    }
}
