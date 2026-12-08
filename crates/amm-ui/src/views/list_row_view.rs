use std::path::Path;

use amml_i18n::text::{Text, UserText};
use amml_ui::draw::{Corner, Draw, TextFit, TextStyle, TypeSize};
use amml_ui::font::FontFace;
use amml_ui::icon::{Icon, IconSize};
use amml_ui::state::{InteractionState, StateStyle};
use amml_ui::tokens::{ColorToken, SpacingToken, color, spacing};
use egui::{Align2, Id, Rect, Response, Sense, Ui, Vec2, pos2, vec2};

use crate::AmmMessage;
use crate::model::RecordSummary;
use crate::runtime::ImageTextures;
use crate::views::{CoverPicture, DashedBox, GripHandle, Placed};

/// The collapsed head of one record of a list field: grip, picture, title and detail, and the chevron. It is also
/// the head of the open record.
pub struct ListRowView;

impl ListRowView {
    /// Paper: Mod manager, `Servers · list`, a collapsed row's height.
    pub const HEIGHT: f32 = 68.0;
    /// Paper: Mod manager, `Servers · list`, a row's padding left.
    const PAD_LEFT: f32 = 12.0;
    /// Paper: Mod manager, `Servers · list`, a row's padding right.
    const PAD_RIGHT: f32 = 16.0;
    /// Paper: Mod manager, `Servers · list`, a row's picture.
    const PICTURE: Vec2 = vec2(76.0, 43.0);
    /// Paper: Mod manager, `Servers · list`, the chevron box's side.
    const CHEVRON_SIDE: f32 = 28.0;
    /// Paper: Mod manager, `Servers · list`, the gap between the title and the detail.
    const TEXT_GAP: f32 = 2.0;
    const TITLE: TextStyle = TextStyle::new(TypeSize::Body, FontFace::Semibold);
    const DETAIL: TextStyle = TextStyle::new(TypeSize::Note, FontFace::Regular);

    /// Shows the row, `HEIGHT` high and as wide as the `Ui`. Returns the row's response (a click opens or closes the
    /// record) and the grip's response (a drag starts a reorder).
    pub fn show(
        ui: &mut Ui,
        config_dir: Option<&Path>,
        summary: &RecordSummary,
        (open, id): (bool, Id),
    ) -> (Response, Response) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), Self::HEIGHT), Sense::hover());
        let row = ui.interact(rect, id, Sense::click());
        let state = InteractionState::of(&row, true);
        if !open {
            Draw::fill(ui.painter(), rect, Corner::None, StateStyle::Clear.fill(state));
        }
        let gap = <spacing::M as SpacingToken>::VALUE;
        let grip_rect = Rect::from_min_size(
            pos2(rect.left() + Self::PAD_LEFT, rect.center().y - GripHandle::SIZE.y / 2.0),
            GripHandle::SIZE,
        );
        let grip = Placed::show(ui, grip_rect, GripHandle::show);
        let picture =
            Rect::from_min_size(pos2(grip_rect.right() + gap, rect.center().y - Self::PICTURE.y / 2.0), Self::PICTURE);
        Self::paint_picture(ui, config_dir, &summary.picture, picture);
        let chevron = Rect::from_min_size(
            pos2(rect.right() - Self::PAD_RIGHT - Self::CHEVRON_SIDE, rect.center().y - Self::CHEVRON_SIDE / 2.0),
            vec2(Self::CHEVRON_SIDE, Self::CHEVRON_SIDE),
        );
        let (icon, colour) = if open {
            (Icon::ChevronUp, <color::Text as ColorToken>::VALUE)
        } else {
            (Icon::ChevronDown, <color::TextDim as ColorToken>::VALUE)
        };
        icon.paint(ui.painter(), chevron, IconSize::Small, colour);
        let text_left = picture.right() + gap;
        Self::paint_text(ui, summary, pos2(text_left, rect.center().y), (chevron.left() - gap - text_left).max(0.0));
        (row, grip)
    }

    // the record's picture, or the dashed empty box
    fn paint_picture(ui: &mut Ui, config_dir: Option<&Path>, name: &str, rect: Rect) {
        let loaded = config_dir.and_then(|dir| ImageTextures::of(ui.ctx()).thumbnail(ui.ctx(), dir, name));
        let painter = ui.painter();
        match loaded {
            Some((texture, size)) => {
                CoverPicture::paint(painter, rect, Corner::Small, texture, size);
                Draw::stroke(painter, rect, Corner::Small, <color::LineStrong as ColorToken>::VALUE);
            }
            None => {
                Draw::fill(painter, rect, Corner::Small, <color::BgField as ColorToken>::VALUE);
                DashedBox::paint(painter, rect, <color::LineStrong as ColorToken>::VALUE);
            }
        }
    }

    // the title over the detail, centred on `middle` and cut at `width`
    fn paint_text(ui: &Ui, summary: &RecordSummary, middle: egui::Pos2, width: f32) {
        let title_height = TypeSize::Body.line_height();
        let total = title_height + Self::TEXT_GAP + TypeSize::Note.line_height();
        let top = middle.y - total / 2.0;
        let (title, colour) = if summary.title.is_empty() {
            (Text::message(AmmMessage::NewItem), <color::TextFaint as ColorToken>::VALUE)
        } else {
            (Text::user(UserText::from_model(summary.title.clone())), <color::Text as ColorToken>::VALUE)
        };
        let painter = ui.painter();
        Draw::text(
            painter,
            pos2(middle.x, top),
            Align2::LEFT_TOP,
            &title,
            Self::TITLE,
            colour,
            TextFit::Truncate(width),
        );
        Draw::text(
            painter,
            pos2(middle.x, top + title_height + Self::TEXT_GAP),
            Align2::LEFT_TOP,
            &Text::user(UserText::from_model(summary.detail.clone())),
            Self::DETAIL,
            <color::TextDim as ColorToken>::VALUE,
            TextFit::Truncate(width),
        );
    }
}
