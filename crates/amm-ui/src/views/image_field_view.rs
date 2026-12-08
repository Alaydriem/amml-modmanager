use std::path::Path;

use amml_i18n::text::Text;
use amml_ui::draw::{Corner, Draw, TextFit, TextStyle, TypeSize};
use amml_ui::font::FontFace;
use amml_ui::icon::{Icon, IconSize};
use amml_ui::text::UiText;
use amml_ui::tokens::{ColorToken, SpacingToken, color, spacing};
use amml_ui::widget::{ButtonKind, TextButton};
use egui::{Align2, Id, Rect, Response, Sense, Ui, Vec2, pos2, vec2};

use crate::AmmMessage;
use crate::runtime::ImageTextures;
use crate::views::{CoverPicture, DashedBox, FormButton, FormButtonKind, Placed, TileClick};

/// An image setting's control: a thumbnail of the image, or "No image", and the "Choose image" button.
pub struct ImageFieldView;

impl ImageFieldView {
    /// The thumbnail's width; its height is a field's height. Paper has no sheet for the image setting yet.
    const THUMB_WIDTH: f32 = 64.0;
    const EMPTY: TextStyle = TextStyle::new(TypeSize::Micro, FontFace::Regular);
    /// Paper: Mod manager, `Servers · full length`, an image tile's picture height.
    const TILE_HEIGHT: f32 = 150.0;
    /// Paper: Mod manager, `Servers · full length`, the pills' inset from the picture's bottom and right edges.
    const PILL_INSET: f32 = 8.0;
    /// Paper: Mod manager, `Servers · full length`, the gap between the Replace and delete pills.
    const PILL_GAP: f32 = 6.0;
    /// Paper: Mod manager, `Servers · full length`, the Replace pill's padding left and right.
    const PILL_PAD_X: f32 = 10.0;
    /// Paper: Mod manager, `Servers · full length`, the Replace pill's padding above and below.
    const PILL_PAD_Y: f32 = 4.0;
    /// Paper: Mod manager, `Servers · full length`, the delete pill's side.
    const DELETE_SIDE: f32 = 24.0;
    /// Paper: Mod manager, `Servers · full length`, the empty tile's picture glyph size.
    const PICTURE_GLYPH_SIZE: f32 = 20.0;
    /// The Segoe Fluent Icons picture glyph of an empty tile.
    const PICTURE_GLYPH: char = '\u{EB9F}';
    const PILL_LABEL: TextStyle = TextStyle::new(TypeSize::Caption, FontFace::Semibold);
    const TILE_LABEL: TextStyle = TextStyle::new(TypeSize::Label, FontFace::Semibold);
    const TILE_HINT: TextStyle = TextStyle::new(TypeSize::Caption, FontFace::Regular);

    /// Shows the control for the image `name` of the mod whose config folder is `config_dir`, laid right to left:
    /// the button, then the thumbnail. True when the person clicked "Choose image".
    pub fn show(ui: &mut Ui, config_dir: Option<&Path>, name: &str) -> (Response, bool) {
        let choose = TextButton::new(ButtonKind::Secondary, Text::message(AmmMessage::ChooseImage)).show(ui);
        ui.add_space(<spacing::M as SpacingToken>::VALUE);
        let picture = config_dir.and_then(|dir| ImageTextures::of(ui.ctx()).thumbnail(ui.ctx(), dir, name));
        let (rect, response) = ui
            .allocate_exact_size(Vec2::new(Self::THUMB_WIDTH, <spacing::Field as SpacingToken>::VALUE), Sense::hover());
        let painter = ui.painter();
        let corner = Corner::Control;
        Draw::fill(painter, rect, corner, <color::BgField as ColorToken>::VALUE);
        match picture {
            Some((texture, size)) => CoverPicture::paint(painter, rect, corner, texture, size),
            None => {
                let colour = <color::TextFaint as ColorToken>::VALUE;
                let words = UiText::resolve(ui.ctx(), &Text::message(AmmMessage::NoImage));
                let galley = Draw::galley(painter, &words, Self::EMPTY, colour, TextFit::Truncate(rect.width()));
                painter.galley(rect.center() - galley.size() / 2.0, galley, colour);
            }
        }
        Draw::stroke(painter, rect, corner, <color::LineStrong as ColorToken>::VALUE);
        (response, choose.clicked())
    }

    /// Shows one image as a tile `width` wide: the picture (Replace and delete over it, or Choose image when `name`
    /// holds no image), then `label` with `hint` at the right.
    pub fn tile(
        ui: &mut Ui,
        config_dir: Option<&Path>,
        id: Id,
        name: &str,
        (label, hint, width): (&Text, Option<&Text>, f32),
    ) -> TileClick {
        let picture = config_dir.and_then(|dir| ImageTextures::of(ui.ctx()).thumbnail(ui.ctx(), dir, name));
        ui.spacing_mut().item_spacing.y = <spacing::S as SpacingToken>::VALUE;
        let (rect, _) = ui.allocate_exact_size(vec2(width, Self::TILE_HEIGHT), Sense::hover());
        let click = match picture {
            Some((texture, size)) => {
                CoverPicture::paint(ui.painter(), rect, Corner::Control, texture, size);
                Draw::stroke(ui.painter(), rect, Corner::Control, <color::LineStrong as ColorToken>::VALUE);
                Self::pills(ui, rect, id)
            }
            None => Self::empty_tile(ui, rect),
        };
        Self::caption_row(ui, width, label, hint);
        click
    }

    // the Replace and delete pills at the picture's bottom right
    fn pills(ui: &mut Ui, picture: Rect, id: Id) -> TileClick {
        let pill = <color::Pill as ColorToken>::VALUE;
        let on_picture = <color::OnPicture as ColorToken>::VALUE;
        let delete = Rect::from_min_size(
            pos2(
                picture.right() - Self::PILL_INSET - Self::DELETE_SIDE,
                picture.bottom() - Self::PILL_INSET - Self::DELETE_SIDE,
            ),
            vec2(Self::DELETE_SIDE, Self::DELETE_SIDE),
        );
        let words = UiText::resolve(ui.ctx(), &Text::message(AmmMessage::Replace));
        let word_width = Draw::measure(ui.ctx(), &words, Self::PILL_LABEL).x.ceil();
        let replace = Rect::from_min_size(
            pos2(delete.left() - Self::PILL_GAP - word_width - 2.0 * Self::PILL_PAD_X, delete.top()),
            vec2(word_width + 2.0 * Self::PILL_PAD_X, TypeSize::Caption.line_height() + 2.0 * Self::PILL_PAD_Y),
        );
        let mut click = TileClick::Nothing;
        for (slot, (rect, which)) in [(replace, TileClick::Pick), (delete, TileClick::Clear)].into_iter().enumerate() {
            let part = ui.interact(rect, id.with(slot), Sense::click());
            Draw::fill(ui.painter(), rect, Corner::Small, pill);
            if part.clicked() {
                click = which;
            }
        }
        Draw::text(
            ui.painter(),
            replace.center(),
            Align2::CENTER_CENTER,
            &Text::message(AmmMessage::Replace),
            Self::PILL_LABEL,
            on_picture,
            TextFit::Line,
        );
        Icon::Delete.paint(ui.painter(), delete, IconSize::Small, on_picture);
        click
    }

    // the dashed empty tile: a picture glyph over the Choose image button
    fn empty_tile(ui: &mut Ui, rect: Rect) -> TileClick {
        Draw::fill(ui.painter(), rect, Corner::Control, <color::BgPanel as ColorToken>::VALUE);
        DashedBox::paint(ui.painter(), rect, <color::LineStrong as ColorToken>::VALUE);
        let button = FormButton::new(FormButtonKind::Field, None, Some(Text::message(AmmMessage::ChooseImage)), None);
        let button_size = button.size(ui);
        let gap = <spacing::S as SpacingToken>::VALUE;
        let stack = Self::PICTURE_GLYPH_SIZE + gap + button_size.y;
        let top = rect.center().y - stack / 2.0;
        let glyph = Rect::from_center_size(
            pos2(rect.center().x, top + Self::PICTURE_GLYPH_SIZE / 2.0),
            vec2(Self::PICTURE_GLYPH_SIZE, Self::PICTURE_GLYPH_SIZE),
        );
        ui.painter().text(
            glyph.center(),
            Align2::CENTER_CENTER,
            Self::PICTURE_GLYPH,
            FontFace::Icons.id(Self::PICTURE_GLYPH_SIZE),
            <color::TextFaint as ColorToken>::VALUE,
        );
        let place = Rect::from_min_size(pos2(rect.center().x - button_size.x / 2.0, glyph.bottom() + gap), button_size);
        let clicked = Placed::show(ui, place, |ui| button.show(ui)).clicked();
        if clicked { TileClick::Pick } else { TileClick::Nothing }
    }

    // the tile's label at the left and its hint at the right, on one line
    fn caption_row(ui: &mut Ui, width: f32, label: &Text, hint: Option<&Text>) {
        let (row, _) = ui.allocate_exact_size(vec2(width, TypeSize::Label.line_height()), Sense::hover());
        let gap = <spacing::S as SpacingToken>::VALUE;
        let left = Draw::text(
            ui.painter(),
            row.left_center(),
            Align2::LEFT_CENTER,
            label,
            Self::TILE_LABEL,
            <color::Text as ColorToken>::VALUE,
            TextFit::Truncate(width),
        );
        if let Some(hint) = hint {
            let room = (row.right() - left.right() - gap).max(0.0);
            Draw::text(
                ui.painter(),
                row.right_center(),
                Align2::RIGHT_CENTER,
                hint,
                Self::TILE_HINT,
                <color::TextFaint as ColorToken>::VALUE,
                TextFit::Truncate(room),
            );
        }
    }
}
