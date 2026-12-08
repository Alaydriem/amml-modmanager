use amml_i18n::text::Text;
use amml_ui::draw::{Corner, Draw, TextFit, TextStyle, TypeSize};
use amml_ui::font::FontFace;
use amml_ui::icon::{Icon, IconSize};
use amml_ui::state::InteractionState;
use amml_ui::text::UiText;
use amml_ui::tokens::{ColorToken, SpacingToken, color, spacing};
use amml_ui::widget::{Chip, SectionHeader};
use egui::{Align, Frame, Layout, Margin, Pos2, Rangef, Rect, Response, Sense, Ui, UiBuilder, Vec2, pos2, vec2};

use crate::views::{CardDecor, TextLine};

/// A section header over a card whose rows are a setting row (label and help left, control right) or a stacked
/// field (label, input, help under it). It looks like the kit's section card and also holds the stacked field.
pub struct FieldCard<'u> {
    ui: &'u mut Ui,
    count: usize,
}

impl FieldCard<'_> {
    /// Paper: Mod manager, `Widget / Section card`, the card's padding left and right.
    const PAD_X: f32 = 20.0;
    /// Paper: Mod manager, `Widget / Section card`, a row's padding above and below.
    const ROW_PAD_Y: f32 = 14.0;
    /// Paper: Mod manager, `Servers · from a URL`, a stacked field's padding above.
    const STACK_TOP: f32 = 16.0;
    /// Paper: Mod manager, `Servers · from a URL`, a stacked field's padding below.
    const STACK_BOTTOM: f32 = 18.0;
    /// Paper: Mod manager, `Servers · from a URL`, the gap between a stacked field's parts.
    const STACK_GAP: f32 = 8.0;
    /// Paper: Mod manager, `Widget / Section card`, the changed marker's inset from the row's top and bottom.
    const MARKER_INSET: f32 = 10.0;
    /// Paper: Mod manager, `Widget / Section card`, the gap between the label, help and note lines.
    const LINE_GAP: f32 = 2.0;
    const NOTE: TextStyle = TextStyle::new(TypeSize::Help, FontFace::Semibold);
    const LABEL: TextStyle = TextStyle::new(TypeSize::Body, FontFace::Regular);
    const HELP: TextStyle = TextStyle::new(TypeSize::Help, FontFace::Regular);

    /// Shows the header `title` and the card; `rows` adds the rows.
    pub fn show(ui: &mut Ui, title: Text, rows: impl FnOnce(&mut FieldCard<'_>)) {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            SectionHeader::new(title).show(ui);
            Frame::new()
                .fill(<color::BgPanel as ColorToken>::VALUE)
                .stroke(Draw::border(<color::Line as ColorToken>::VALUE))
                .corner_radius(Corner::Panel.radius(Rect::NOTHING))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    rows(&mut FieldCard { ui, count: 0 });
                });
        });
    }

    /// A row: `label` and `help` at the left, the control that `control` shows at the right.
    pub fn row(
        &mut self,
        (label, help): (&Text, Option<&Text>),
        decor: CardDecor,
        control: impl FnOnce(&mut Ui) -> Response,
    ) -> Response {
        self.divider();
        let ui = &mut *self.ui;
        let width = ui.available_width();
        // the control's size is known only after it is shown: the last frame's size
        let size_id = ui.next_auto_id().with("control size");
        let known: Vec2 = ui.ctx().data(|data| data.get_temp(size_id)).unwrap_or(Vec2::ZERO);
        let gap = if known.x > 0.0 { <spacing::L as SpacingToken>::VALUE } else { 0.0 };
        let column = (width - 2.0 * Self::PAD_X - known.x - gap).max(0.0);
        let text = <color::Text as ColorToken>::VALUE;
        let dim = <color::TextDim as ColorToken>::VALUE;
        let label =
            Draw::galley(ui.painter(), &UiText::resolve(ui.ctx(), label), Self::LABEL, text, TextFit::Wrap(column));
        let help = help.map(|help| {
            Draw::galley(ui.painter(), &UiText::resolve(ui.ctx(), help), Self::HELP, dim, TextFit::Wrap(column))
        });
        let note = decor.note.as_ref().map(|note| {
            let width = (column - Self::note_indent()).max(0.0);
            let words = UiText::resolve(ui.ctx(), note);
            Draw::galley(ui.painter(), &words, Self::NOTE, <color::Warning as ColorToken>::VALUE, TextFit::Wrap(width))
        });
        let below = [help.as_ref(), note.as_ref()].into_iter().flatten().map(|galley| Self::LINE_GAP + galley.size().y);
        let lines = label.size().y + below.sum::<f32>();
        let height = lines.max(known.y) + 2.0 * Self::ROW_PAD_Y;
        let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        if decor.changed {
            Self::marker(ui, rect);
        }
        let top = rect.center().y - lines / 2.0;
        Self::paint_lines(ui, pos2(rect.left() + Self::PAD_X, top), (label, help, note), (decor.chip, column));
        let area = rect.shrink2(vec2(Self::PAD_X, 0.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(area).layout(Layout::right_to_left(Align::Center)));
        let shown = control(&mut child);
        let used = shown.rect.size();
        response |= shown;
        if (used - known).abs().max_elem() > 0.5 {
            ui.ctx().data_mut(|data| data.insert_temp(size_id, used));
            ui.ctx().request_discard("a card row's control changed size");
        }
        response
    }

    /// A stacked field: `label`, then the input that `input` shows at the width it is given, then `help`.
    pub fn stacked(
        &mut self,
        (label, help): (&Text, Option<&Text>),
        decor: CardDecor,
        input: impl FnOnce(&mut Ui, f32) -> Response,
    ) -> Response {
        self.divider();
        let margin = Margin {
            left: Self::PAD_X as i8,
            right: Self::PAD_X as i8,
            top: Self::STACK_TOP as i8,
            bottom: Self::STACK_BOTTOM as i8,
        };
        let ui = &mut *self.ui;
        let full = ui.available_width();
        let framed = Frame::new().inner_margin(margin).show(ui, |ui| {
            ui.set_width(full - 2.0 * Self::PAD_X);
            ui.spacing_mut().item_spacing.y = Self::STACK_GAP;
            let width = ui.available_width();
            let words = UiText::resolve(ui.ctx(), label);
            let text = <color::Text as ColorToken>::VALUE;
            let galley = Draw::galley(ui.painter(), &words, Self::LABEL, text, TextFit::Wrap(width));
            let (rect, _) = ui.allocate_exact_size(vec2(width, galley.size().y), Sense::hover());
            Self::paint_lines(ui, rect.min, (galley, None, None), (decor.chip, width));
            let response = input(ui, width);
            if let Some(help) = help {
                TextLine::show(ui, help, Self::HELP, <color::TextDim as ColorToken>::VALUE);
            }
            if let Some(note) = &decor.note {
                let warning = <color::Warning as ColorToken>::VALUE;
                let (line, _) = ui.allocate_exact_size(vec2(width, TypeSize::Help.line_height()), Sense::hover());
                Self::paint_note(ui, line.min, note, warning);
            }
            response
        });
        if decor.changed {
            Self::marker(ui, framed.response.rect);
        }
        framed.inner
    }

    // a line between two rows, inset like the rows' text
    fn divider(&mut self) {
        if self.count > 0 {
            let rect = self.ui.max_rect();
            let x = Rangef::new(rect.left() + Self::PAD_X, rect.right() - Self::PAD_X);
            Draw::divider(self.ui.painter(), x, self.ui.cursor().top(), <color::Line as ColorToken>::VALUE);
        }
        self.count += 1;
    }

    // the accent bar at a row's left edge: the value has an edit that is not saved
    fn marker(ui: &Ui, rect: Rect) {
        let bar = Rect::from_min_max(
            pos2(rect.left(), rect.top() + Self::MARKER_INSET),
            pos2(rect.left() + <spacing::Indicator as SpacingToken>::VALUE, rect.bottom() - Self::MARKER_INSET),
        );
        Draw::fill(ui.painter(), bar, Corner::Full, <color::Accent as ColorToken>::VALUE);
    }

    // the indent of a note's text: its icon and the gap after it
    fn note_indent() -> f32 {
        IconSize::Small.points() + <spacing::Xs as SpacingToken>::VALUE
    }

    // a note line: the info icon, then the text, in the warning colour, at `at`
    fn paint_note(ui: &Ui, at: Pos2, note: &Text, warning: egui::Color32) {
        let words = UiText::resolve(ui.ctx(), note);
        let galley = Draw::galley(ui.painter(), &words, Self::NOTE, warning, TextFit::Line);
        let side = IconSize::Small.points();
        let line = galley.rows.first().map_or(0.0, |row| row.rect().height());
        let slot = Rect::from_min_size(pos2(at.x, at.y + (line - side) / 2.0), vec2(side, side));
        Icon::Info.paint(ui.painter(), slot, IconSize::Small, warning);
        ui.painter().galley(pos2(at.x + Self::note_indent(), at.y), galley, warning);
    }

    // the label with the chip after its first line, the help and the note under it
    fn paint_lines(
        ui: &Ui,
        top_left: Pos2,
        (label, help, note): (
            std::sync::Arc<egui::Galley>,
            Option<std::sync::Arc<egui::Galley>>,
            Option<std::sync::Arc<egui::Galley>>,
        ),
        (chip, column): (Option<Chip>, f32),
    ) {
        let painter = ui.painter();
        let first_row = label.rows.first().map_or(0.0, |row| row.rect().width());
        let first_centre = top_left.y + label.rows.first().map_or(0.0, |row| row.rect().center().y);
        let mut y = top_left.y + label.size().y;
        painter.galley(top_left, label, <color::Text as ColorToken>::VALUE);
        if let Some(chip) = chip {
            let gap = <spacing::M as SpacingToken>::VALUE;
            let room = (column - first_row - gap).max(Chip::height());
            let size = vec2(chip.desired_width(painter.ctx()).min(room), Chip::height());
            let place = Rect::from_min_size(pos2(top_left.x + first_row + gap, first_centre - size.y / 2.0), size);
            chip.paint(painter, place, InteractionState::Rest);
        }
        if let Some(help) = help {
            y += Self::LINE_GAP;
            let height = help.size().y;
            painter.galley(pos2(top_left.x, y), help, <color::TextDim as ColorToken>::VALUE);
            y += height;
        }
        if let Some(note) = note {
            y += Self::LINE_GAP;
            let warning = <color::Warning as ColorToken>::VALUE;
            let line = note.rows.first().map_or(0.0, |row| row.rect().height());
            let side = IconSize::Small.points();
            let slot = Rect::from_min_size(pos2(top_left.x, y + (line - side) / 2.0), vec2(side, side));
            Icon::Info.paint(painter, slot, IconSize::Small, warning);
            painter.galley(pos2(top_left.x + Self::note_indent(), y), note, warning);
        }
    }
}
