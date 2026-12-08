use std::sync::Arc;

use amm_core::structs::descriptor::FieldKind;
use amml_i18n::text::{Args, Text, UserText};
use amml_ui::draw::{Corner, Draw, TextStyle, TypeSize};
use amml_ui::font::FontFace;
use amml_ui::tokens::{ColorToken, SpacingToken, color, spacing};
use amml_ui::widget::{DragField, TextField, TextFieldKind, Toggle};
use egui::text::LayoutJob;
use egui::{
    Frame, Galley, Id, Margin, Rect, Response, RichText, Sense, StrokeKind, TextEdit, TextFormat, Ui, UiBuilder, vec2,
};

use crate::views::Placed;
use crate::{AmmId, AmmMessage};

/// The controls that edit one value, shared by a setting row and the fields of a list record. Each one
/// shows `value`, and puts the new value in `edit` when the person changed it.
pub struct ValueControl;

impl ValueControl {
    /// Paper: Mod manager screen 02, a dropdown's width; a text field takes the same.
    pub const TEXT_WIDTH: f32 = 250.0;
    /// Paper: Mod manager screen 02, the number field's width beside a slider.
    pub const NUMBER_WIDTH: f32 = 104.0;
    /// Paper: Mod manager, `Servers · full length`, a form input's padding left and right.
    const INPUT_PAD_X: f32 = 12.0;
    /// Paper: Mod manager, `Servers · full length`, a multi-line input's padding above and below.
    const AREA_PAD_Y: f32 = 9.0;
    /// Paper: Mod manager, `Servers · full length`, a multi-line input's line height.
    const AREA_LINE: f32 = 22.0;
    /// Paper: Mod manager, `Servers · full length`, a multi-line input's height beyond its lines.
    const AREA_EXTRA: f32 = 18.0;
    const BODY: TextStyle = TextStyle::new(TypeSize::Body, FontFace::Regular);

    /// A one-line text field.
    pub fn text(
        ui: &mut Ui,
        id: Id,
        placeholder: Option<&str>,
        value: &hcl::Value,
        edit: &mut Option<hcl::Value>,
    ) -> Response {
        let mut typed = value.as_str().unwrap_or_default().to_owned();
        let hint = Text::user(UserText::from_model(placeholder.unwrap_or_default().to_owned()));
        let response = TextField::new(id, &mut typed, TextFieldKind::Plain, hint).show(ui, Self::TEXT_WIDTH);
        if response.changed() {
            *edit = Some(hcl::Value::from(typed));
        }
        response
    }

    /// A text input for a form: full `width`, `lines` rows (one row is a button-high box). `edit` gets the typed text.
    pub fn form_text(
        ui: &mut Ui,
        id: Id,
        (placeholder, lines): (Option<&str>, u8),
        value: &hcl::Value,
        (width, edit): (f32, &mut Option<hcl::Value>),
    ) -> Response {
        let mut typed = value.as_str().unwrap_or_default().to_owned();
        let multi = lines > 1;
        let height = if multi {
            f32::from(lines) * Self::AREA_LINE + Self::AREA_EXTRA
        } else {
            <spacing::Button as SpacingToken>::VALUE
        };
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        Self::paint_input(ui, rect, ui.memory(|memory| memory.has_focus(id)));
        let inner = if multi {
            rect.shrink2(vec2(Self::INPUT_PAD_X, Self::AREA_PAD_Y))
        } else {
            let row = Self::BODY.size.line_height();
            Rect::from_center_size(rect.center(), vec2((rect.width() - 2.0 * Self::INPUT_PAD_X).max(0.0), row))
        };
        let colour = <color::Text as ColorToken>::VALUE;
        let hint = RichText::new(placeholder.unwrap_or_default())
            .font(Self::BODY.font_id())
            .color(<color::TextFaint as ColorToken>::VALUE);
        let mut child = ui.new_child(UiBuilder::new().max_rect(inner));
        child.set_clip_rect(inner.intersect(ui.clip_rect()));
        let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, wrap: f32| -> Arc<Galley> {
            let format = TextFormat {
                font_id: Self::BODY.font_id(),
                color: colour,
                line_height: Some(Self::AREA_LINE),
                ..TextFormat::default()
            };
            let mut job = LayoutJob::single_section(text.as_str().to_owned(), format);
            job.wrap.max_width = wrap;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let widget = if multi {
            TextEdit::multiline(&mut typed).desired_rows(usize::from(lines))
        } else {
            TextEdit::singleline(&mut typed)
        };
        let widget = widget
            .id(id)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .font(Self::BODY.font_id())
            .text_color(colour)
            .hint_text(hint)
            .desired_width(inner.width());
        let widget = if multi { widget.layouter(&mut layouter) } else { widget };
        let response = child.put(inner, widget);
        if response.changed() {
            *edit = Some(hcl::Value::from(typed));
        }
        response
    }

    /// A whole-number input for a form, `width` wide, holding a value in `min..=max`. A typed number outside the range
    /// is put at its nearest end; text that is not a number gives no edit.
    pub fn form_int(
        ui: &mut Ui,
        id: Id,
        (min, max): (i64, i64),
        value: &hcl::Value,
        (width, edit): (f32, &mut Option<hcl::Value>),
    ) -> Response {
        let held = ui.memory(|memory| memory.has_focus(id));
        let text_id = id.with(AmmId::TypedNumber);
        let mut typed = if held { ui.data(|data| data.get_temp::<String>(text_id)) } else { None }
            .unwrap_or_else(|| value.as_i64().unwrap_or(min).to_string());
        let (rect, _) = ui.allocate_exact_size(vec2(width, <spacing::Button as SpacingToken>::VALUE), Sense::hover());
        Self::paint_input(ui, rect, held);
        let row = Self::BODY.size.line_height();
        let inner = Rect::from_center_size(rect.center(), vec2((rect.width() - 2.0 * Self::INPUT_PAD_X).max(0.0), row));
        let widget = TextEdit::singleline(&mut typed)
            .id(id)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .font(Self::BODY.font_id())
            .text_color(<color::Text as ColorToken>::VALUE)
            .desired_width(inner.width());
        let response = Placed::show(ui, inner, |ui| ui.add(widget));
        if response.changed() {
            if let Ok(number) = typed.trim().parse::<i64>() {
                *edit = Some(hcl::Value::from(number.clamp(min, max)));
            }
            ui.data_mut(|data| data.insert_temp(text_id, typed));
        } else if !held {
            ui.data_mut(|data| data.remove_temp::<String>(text_id));
        }
        response
    }

    // the box of a form input: the field fill and a line-strong border, or the focus ring's border while focused
    fn paint_input(ui: &Ui, rect: Rect, focused: bool) {
        let painter = ui.painter();
        Draw::fill(painter, rect, Corner::Control, <color::BgField as ColorToken>::VALUE);
        if focused {
            let ring =
                egui::Stroke::new(<spacing::FocusRing as SpacingToken>::VALUE, <color::FocusRing as ColorToken>::VALUE);
            painter.rect_stroke(rect, Corner::Control.radius(rect), ring, StrokeKind::Inside);
        } else {
            Draw::stroke(painter, rect, Corner::Control, <color::LineStrong as ColorToken>::VALUE);
        }
    }

    /// A number field on `number`, in the range `min..=max` of the setting.
    pub fn drag(
        ui: &mut Ui,
        id: Id,
        (min, max, step): (f64, f64, f64),
        number: &mut f64,
        look: impl FnOnce(DragField) -> DragField,
    ) -> Response {
        let reason = Text::format(
            AmmMessage::ValueRange,
            Args::new()
                .user("min", UserText::from_model(min.to_string()))
                .user("max", UserText::from_model(max.to_string())),
        );
        look(DragField::new(id, number).step(step).range(min..=max, reason)).show(ui, Self::NUMBER_WIDTH)
    }

    /// A whole-number field for an `Int` kind.
    pub fn int(ui: &mut Ui, id: Id, kind: &FieldKind, value: &hcl::Value, edit: &mut Option<hcl::Value>) -> Response {
        let FieldKind::Int { min, max, step } = kind else {
            return ui.allocate_response(egui::Vec2::ZERO, egui::Sense::hover());
        };
        let mut number = value.as_i64().unwrap_or(*min) as f64;
        let response =
            Self::drag(ui, id, (*min as f64, *max as f64, *step as f64), &mut number, |field| field.decimals(0));
        if response.changed() {
            *edit = Some(hcl::Value::from(number.round() as i64));
        }
        response
    }

    /// An on/off toggle.
    pub fn toggle(ui: &mut Ui, value: &hcl::Value, edit: &mut Option<hcl::Value>) -> Response {
        let mut on = value.as_bool().unwrap_or(false);
        let response = Toggle::new(&mut on).show(ui);
        if response.changed() {
            *edit = Some(hcl::Value::from(on));
        }
        response
    }
}
