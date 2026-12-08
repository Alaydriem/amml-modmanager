use amm_core::structs::descriptor::{ListItemField, ListSummary, SettingField};
use amm_core::structs::registry::ModIndex;
use amml_i18n::text::{Text, UserText};
use amml_ui::draw::{Corner, Draw, TextFit, TextStyle, TypeSize};
use amml_ui::font::FontFace;
use amml_ui::tokens::{ColorToken, SpacingToken, color, spacing};
use egui::epaint::RectShape;
use egui::layers::ShapeIdx;
use egui::{
    Align2, Context, CornerRadius, CursorIcon, DragAndDrop, Id, LayerId, Order, Rangef, Rect, Sense, Shape, StrokeKind,
    Ui, pos2, vec2,
};

use crate::AmmMessage;
use crate::model::{ListChange, ListEdit, ListOpen, PanelAction, PanelIntent, PanelModel, RecordSummary};
use crate::views::{FormButton, FormButtonKind, ListRowView, Placed, RecordEditor};

/// A list setting: a head with the label, the count and the Add button, then one container of rows. A row is a
/// collapsed record; at most one is open and shows its editor. Rows reorder by dragging the grip. Every change is one
/// `Edit` with the whole array.
pub struct ListFieldView;

impl ListFieldView {
    /// Paper: Mod manager, `Servers · list`, the list head's height (the Add button's height).
    const HEAD_HEIGHT: f32 = 32.0;
    /// Paper: Mod manager, `Servers · list`, the list head's padding left.
    const HEAD_PAD_LEFT: f32 = 2.0;
    /// Paper: Mod manager, `Servers · list`, the count chip's padding left and right.
    const CHIP_PAD_X: f32 = 7.0;
    /// Paper: Mod manager, `Servers · full length`, the open row's accent bar inset from the row's top and bottom.
    const BAR_INSET: f32 = 10.0;
    const CAPTION: TextStyle = TextStyle::new(TypeSize::Caption, FontFace::Semibold).tracked();
    const COUNT: TextStyle = TextStyle::new(TypeSize::Caption, FontFace::Regular);

    pub fn show(
        ui: &mut Ui,
        (model, index): (&PanelModel, ModIndex),
        (field, add, item, summary): (&SettingField, &str, &[ListItemField], Option<&ListSummary>),
        id: Id,
        out: &mut Vec<PanelIntent>,
    ) {
        let value = model.field_value(index, field);
        let count = match &value {
            hcl::Value::Array(records) => records.len(),
            _ => 0,
        };
        let ctx = ui.ctx().clone();
        let mut open = ListOpen::load(&ctx);
        let mut change = Self::head(ui, field, add, count);
        ui.add_space(<spacing::M as SpacingToken>::VALUE);
        if count > 0 {
            let rows = Self::body(ui, (model, index), (field, item, summary), (&value, count), (id, &open), out);
            change = change.or(rows);
        }
        let Some(change) = change else {
            return;
        };
        let list = match change {
            ListChange::Toggle(position) => {
                open.toggle(id, position);
                open.store(&ctx);
                return;
            }
            ListChange::Set(list) => list,
            ListChange::Add => {
                open.added(id, count);
                ListEdit::add(&value, item)
            }
            ListChange::Remove(position) => {
                open.removed(id, position);
                ListEdit::remove(&value, position)
            }
            ListChange::Move { from, to } => {
                open.moved(id, from, to);
                ListEdit::move_to(&value, from, to)
            }
        };
        open.store(&ctx);
        if list != value {
            out.push(PanelIntent::Action(PanelAction::Edit {
                mod_index: index,
                path: field.path.clone(),
                value: list,
            }));
        }
    }

    // the label as a section caption, the count chip and the Add button
    fn head(ui: &mut Ui, field: &SettingField, add: &str, count: usize) -> Option<ListChange> {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), Self::HEAD_HEIGHT), Sense::hover());
        let caption = Draw::text(
            ui.painter(),
            pos2(row.left() + Self::HEAD_PAD_LEFT, row.center().y),
            Align2::LEFT_CENTER,
            &Text::user(UserText::from_model(field.label.clone())),
            Self::CAPTION,
            <color::TextFaint as ColorToken>::VALUE,
            TextFit::Truncate(row.width() / 2.0),
        );
        let digits = count.to_string();
        let number_width = Draw::measure(ui.ctx(), &digits, Self::COUNT).x.ceil();
        let height = TypeSize::Note.line_height();
        let chip = Rect::from_min_size(
            pos2(caption.right() + <spacing::S as SpacingToken>::VALUE, row.center().y - height / 2.0),
            vec2(number_width + 2.0 * Self::CHIP_PAD_X, height),
        );
        Draw::fill(ui.painter(), chip, Corner::Full, <color::BgField as ColorToken>::VALUE);
        Draw::text(
            ui.painter(),
            chip.center(),
            Align2::CENTER_CENTER,
            &Text::user(UserText::from_model(digits)),
            Self::COUNT,
            <color::TextDim as ColorToken>::VALUE,
            TextFit::Line,
        );
        let label = if add.is_empty() {
            Text::message(AmmMessage::Add)
        } else {
            Text::user(UserText::from_model(add.to_owned()))
        };
        let button = FormButton::new(FormButtonKind::Accent, Some(FormButton::ADD), Some(label), None);
        let size = button.size(ui);
        let place = Rect::from_min_size(pos2(row.right() - size.x, row.center().y - size.y / 2.0), size);
        let clicked = Placed::show(ui, place, |ui| button.show(ui)).clicked();
        clicked.then_some(ListChange::Add)
    }

    // the container of rows; returns what the person did in a row or by dragging one
    fn body(
        ui: &mut Ui,
        (model, index): (&PanelModel, ModIndex),
        (field, item, summary): (&SettingField, &[ListItemField], Option<&ListSummary>),
        (list, count): (&hcl::Value, usize),
        (id, open): (Id, &ListOpen),
        out: &mut Vec<PanelIntent>,
    ) -> Option<ListChange> {
        let ctx = ui.ctx().clone();
        let fill = ui.painter().add(Shape::Noop);
        let top = ui.cursor().min;
        let width = ui.available_width();
        let mut change = None;
        let mut spans: Vec<Rect> = Vec::with_capacity(count);
        let open_now = open.index(id);
        for position in 0..count {
            let record = match list {
                hcl::Value::Array(records) => records.get(position),
                _ => None,
            };
            let shown = RecordSummary::new(record, item, summary);
            let is_open = open_now == Some(position);
            let row_id = id.with(position);
            let raised = ui.painter().add(Shape::Noop);
            let start = ui.cursor().min;
            let (row, grip) = ListRowView::show(ui, model.config_dir(index), &shown, (is_open, row_id));
            if row.clicked() {
                change = change.or(Some(ListChange::Toggle(position)));
            }
            if grip.drag_started() {
                DragAndDrop::set_payload(&ctx, (id, position));
            }
            if grip.dragged() {
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
            if is_open {
                let edited =
                    RecordEditor::show(ui, (model, index), (field, item), (list, position, count), row_id, out);
                change = edited.or(change);
            }
            let span = Rect::from_min_max(start, pos2(start.x + width, ui.cursor().min.y));
            spans.push(span);
            if is_open {
                Self::paint_open(ui, raised, span, (position == 0, position + 1 == count));
            }
            if position + 1 < count {
                let line = <color::Line as ColorToken>::VALUE;
                Draw::divider(ui.painter(), Rangef::new(span.left(), span.right()), span.bottom() - 1.0, line);
            }
        }
        let all = Rect::from_min_max(top, pos2(top.x + width, ui.cursor().min.y));
        let corner = Corner::Panel.radius(all);
        ui.painter().set(fill, RectShape::filled(all, corner, <color::BgPanel as ColorToken>::VALUE));
        let border = Draw::border(<color::Line as ColorToken>::VALUE);
        ui.painter().rect_stroke(all, corner, border, StrokeKind::Inside);
        let dropped = Self::reorder(&ctx, id, &spans);
        dropped.or(change)
    }

    // the open row's raised fill, rounded where the row is the container's first or last, and the accent bar at its left
    fn paint_open(ui: &Ui, raised: ShapeIdx, span: Rect, (first, last): (bool, bool)) {
        let corner = Corner::Panel.radius(span);
        let radius = CornerRadius {
            nw: if first { corner.nw } else { 0 },
            ne: if first { corner.ne } else { 0 },
            sw: if last { corner.sw } else { 0 },
            se: if last { corner.se } else { 0 },
        };
        ui.painter().set(raised, RectShape::filled(span, radius, <color::BgRaised as ColorToken>::VALUE));
        let bar = Rect::from_min_max(
            pos2(span.left(), span.top() + Self::BAR_INSET),
            pos2(span.left() + <spacing::Indicator as SpacingToken>::VALUE, span.bottom() - Self::BAR_INSET),
        );
        Draw::fill(ui.painter(), bar, Corner::Full, <color::Accent as ColorToken>::VALUE);
    }

    // while a row of this list is dragged, a line shows where it lands; on release the row moves there
    fn reorder(ctx: &Context, id: Id, spans: &[Rect]) -> Option<ListChange> {
        let payload = DragAndDrop::payload::<(Id, usize)>(ctx).filter(|payload| payload.0 == id)?;
        let from = payload.1;
        let pointer = ctx.pointer_latest_pos()?;
        let nearest = spans.iter().position(|span| span.y_range().contains(pointer.y));
        let (target, before) = match (nearest, spans.first()) {
            (Some(position), _) => (position, pointer.y < spans[position].center().y),
            (None, Some(first)) if pointer.y < first.top() => (0, true),
            _ => (spans.len().checked_sub(1)?, false),
        };
        let slot = if before { target } else { target + 1 };
        let to = if from < slot { slot - 1 } else { slot };
        let line_y = if before { spans[target].top() } else { spans[target].bottom() };
        let half = <spacing::Divider as SpacingToken>::VALUE;
        let bar =
            Rect::from_min_max(pos2(spans[target].left(), line_y - half), pos2(spans[target].right(), line_y + half));
        let painter = ctx.layer_painter(LayerId::new(Order::Foreground, id));
        Draw::fill(&painter, bar, Corner::None, <color::Accent as ColorToken>::VALUE);
        if ctx.input(|input| input.pointer.any_released()) {
            DragAndDrop::clear_payload(ctx);
            return (to != from).then_some(ListChange::Move { from, to });
        }
        None
    }
}
