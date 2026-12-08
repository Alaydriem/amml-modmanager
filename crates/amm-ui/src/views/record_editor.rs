use amm_core::structs::descriptor::{FieldKind, ListItemField, SettingField};
use amm_core::structs::registry::ModIndex;
use amml_i18n::text::{Text, UserText};
use amml_ui::draw::{Draw, TextFit, TextStyle, TypeSize};
use amml_ui::font::FontFace;
use amml_ui::text::UiText;
use amml_ui::tokens::{ColorToken, SpacingToken, color, spacing};
use egui::{Align2, Frame, Id, Margin, Rangef, Rect, Sense, Ui, UiBuilder, pos2, vec2};

use crate::AmmMessage;
use crate::model::{ImageTarget, ListChange, ListEdit, PanelAction, PanelIntent, PanelModel};
use crate::views::{FormButton, FormButtonKind, ImageFieldView, Placed, TileClick, ValueControl};

// consecutive items drawn together: fields on one line, or the row of image tiles
enum Group {
    Fields(Vec<usize>),
    Images(Vec<usize>),
}

// the record being edited: its place in the list and the value of every key
struct Record<'a> {
    item: &'a [ListItemField],
    value: Option<&'a hcl::Value>,
}

impl Record<'_> {
    fn current(&self, part: &ListItemField) -> hcl::Value {
        match self.value {
            Some(hcl::Value::Object(map)) => map.get(&part.name).cloned().unwrap_or_else(|| part.default.clone()),
            _ => part.default.clone(),
        }
    }
}

/// The fields of one open record of a list field: labels above full-width inputs, items that share a `row` side by
/// side, the image items as a row of tiles, and the footer with the list's help and the Move and Remove buttons.
pub struct RecordEditor;

impl RecordEditor {
    /// Paper: Mod manager, `Servers · full length`, the editor's padding above.
    const PAD_TOP: i8 = 4;
    /// Paper: Mod manager, `Servers · full length`, the editor's padding right.
    const PAD_RIGHT: i8 = 24;
    /// Paper: Mod manager, `Servers · full length`, the editor's padding below.
    const PAD_BOTTOM: i8 = 20;
    /// Paper: Mod manager, `Servers · full length`, the editor's padding left.
    const PAD_LEFT: i8 = 48;
    /// Paper: Mod manager, `Servers · full length`, the gap between fields.
    const FIELD_GAP: f32 = 18.0;
    /// Paper: Mod manager, `Servers · full length`, the gap between a field's label and its input.
    const LABEL_GAP: f32 = 6.0;
    /// Paper: Mod manager, `Servers · full length`, the width of an Int field that shares a line.
    const INT_WIDTH: f32 = 120.0;
    /// Paper: Mod manager, `Servers · full length`, the footer's padding above its content.
    const FOOTER_PAD_TOP: f32 = 16.0;
    /// Paper: Mod manager, `Servers · full length`, the Move buttons' side and the footer content's height.
    const FOOTER_HEIGHT: f32 = 32.0;
    const LABEL: TextStyle = TextStyle::new(TypeSize::Help, FontFace::Semibold);
    const HINT: TextStyle = TextStyle::new(TypeSize::Caption, FontFace::Regular);
    const HELP: TextStyle = TextStyle::new(TypeSize::Help, FontFace::Regular);

    /// Shows the editor of the record at `position` of `list`, the value of `field`, which holds `count` records.
    /// Returns what the person changed.
    pub fn show(
        ui: &mut Ui,
        (model, index): (&PanelModel, ModIndex),
        (field, item): (&SettingField, &[ListItemField]),
        (list, position, count): (&hcl::Value, usize, usize),
        id: Id,
        out: &mut Vec<PanelIntent>,
    ) -> Option<ListChange> {
        let value = match list {
            hcl::Value::Array(records) => records.get(position),
            _ => None,
        };
        let record = Record { item, value };
        let margin =
            Margin { left: Self::PAD_LEFT, right: Self::PAD_RIGHT, top: Self::PAD_TOP, bottom: Self::PAD_BOTTOM };
        Frame::new()
            .inner_margin(margin)
            .show(ui, |ui| {
                let mut change = None;
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = Self::FIELD_GAP;
                for (number, group) in Self::groups(item).into_iter().enumerate() {
                    let group_id = id.with(number);
                    let edit = match group {
                        Group::Fields(members) => Self::fields(ui, group_id, &record, &members),
                        Group::Images(members) => {
                            let target = (index, field, position);
                            Self::images(ui, (model.config_dir(index), group_id), &record, (&members, target), out)
                        }
                    };
                    if let Some((name, value)) = edit {
                        change = change.or_else(|| Some(ListChange::Set(ListEdit::set(list, position, &name, value))));
                    }
                }
                change.or(Self::footer(ui, &field.help, position, count))
            })
            .inner
    }

    fn groups(item: &[ListItemField]) -> Vec<Group> {
        let mut groups: Vec<Group> = Vec::new();
        for (number, part) in item.iter().enumerate() {
            let image = matches!(part.kind, FieldKind::Image);
            match groups.last_mut() {
                Some(Group::Images(members)) if image => members.push(number),
                Some(Group::Fields(members)) if !image && part.row.is_some() && item[members[0]].row == part.row => {
                    members.push(number);
                }
                _ if image => groups.push(Group::Images(vec![number])),
                _ => groups.push(Group::Fields(vec![number])),
            }
        }
        groups
    }

    // fields of one line side by side; returns the key and value the person changed
    fn fields(ui: &mut Ui, id: Id, record: &Record<'_>, members: &[usize]) -> Option<(String, hcl::Value)> {
        let gap = <spacing::L as SpacingToken>::VALUE;
        let shared = members.len() > 1;
        let fixed = |number: &usize| shared && matches!(record.item[*number].kind, FieldKind::Int { .. });
        let fixed_count = members.iter().filter(|number| fixed(number)).count();
        let flexible = members.len() - fixed_count;
        let total = ui.available_width() - gap * (members.len() - 1) as f32;
        let each = if flexible > 0 { (total - Self::INT_WIDTH * fixed_count as f32) / flexible as f32 } else { 0.0 };
        let start = ui.cursor().min;
        let mut left = start.x;
        let mut tallest = 0.0_f32;
        let mut changed = None;
        for number in members {
            let width = if fixed(number) { Self::INT_WIDTH } else { each }.max(0.0);
            let cell = Rect::from_min_size(pos2(left, start.y), vec2(width, ui.available_height()));
            let mut child = ui.new_child(UiBuilder::new().max_rect(cell));
            child.spacing_mut().item_spacing.y = Self::LABEL_GAP;
            let part = &record.item[*number];
            if let Some(value) = Self::cell(&mut child, id.with(*number), part, &record.current(part), width) {
                changed = Some((part.name.clone(), value));
            }
            tallest = tallest.max(child.min_rect().height());
            left += width + gap;
        }
        ui.allocate_rect(Rect::from_min_size(start, vec2(ui.available_width(), tallest)), Sense::hover());
        changed
    }

    // one field: its label with the hint at the right, then its input
    fn cell(ui: &mut Ui, id: Id, part: &ListItemField, value: &hcl::Value, width: f32) -> Option<hcl::Value> {
        let hint = part.hint.as_ref().map(|hint| Text::user(UserText::from_model(hint.clone())));
        Self::label_row(ui, width, &Text::user(UserText::from_model(part.label.clone())), hint.as_ref());
        let mut edit = None;
        match &part.kind {
            FieldKind::Text { placeholder, lines, .. } => {
                ValueControl::form_text(ui, id, (placeholder.as_deref(), *lines), value, (width, &mut edit));
            }
            FieldKind::Int { min, max, .. } => {
                ValueControl::form_int(ui, id, (*min, *max), value, (width, &mut edit));
            }
            FieldKind::Bool => {
                ValueControl::toggle(ui, value, &mut edit);
            }
            _ => {}
        }
        edit
    }

    // a label at the left and a caption at the right of one line; the caption gives way to the label
    fn label_row(ui: &mut Ui, width: f32, label: &Text, hint: Option<&Text>) {
        let (row, _) = ui.allocate_exact_size(vec2(width, TypeSize::Help.line_height()), Sense::hover());
        let gap = <spacing::S as SpacingToken>::VALUE;
        let used = Draw::text(
            ui.painter(),
            row.left_center(),
            Align2::LEFT_CENTER,
            label,
            Self::LABEL,
            <color::TextDim as ColorToken>::VALUE,
            TextFit::Truncate(width),
        );
        if let Some(hint) = hint {
            let room = (row.right() - used.right() - gap).max(0.0);
            Draw::text(
                ui.painter(),
                row.right_center(),
                Align2::RIGHT_CENTER,
                hint,
                Self::HINT,
                <color::TextFaint as ColorToken>::VALUE,
                TextFit::Truncate(room),
            );
        }
    }

    // the Images head and one tile per image item; returns the key the person set to no image
    fn images(
        ui: &mut Ui,
        (config_dir, id): (Option<&std::path::Path>, Id),
        record: &Record<'_>,
        (members, (index, field, position)): (&[usize], (ModIndex, &SettingField, usize)),
        out: &mut Vec<PanelIntent>,
    ) -> Option<(String, hcl::Value)> {
        let gap = <spacing::L as SpacingToken>::VALUE;
        let width = ui.available_width();
        Self::label_row(ui, width, &Text::message(AmmMessage::Images), Some(&Text::message(AmmMessage::ImageLimits)));
        let each = ((width - gap * (members.len() - 1) as f32) / members.len() as f32).max(0.0);
        // the tiles sit a small gap under their head, not a field gap
        let start = ui.cursor().min - vec2(0.0, Self::FIELD_GAP - <spacing::S as SpacingToken>::VALUE);
        let mut left = start.x;
        let mut tallest = 0.0_f32;
        let mut changed = None;
        for number in members {
            let cell = Rect::from_min_size(pos2(left, start.y), vec2(each, ui.available_height()));
            let mut child = ui.new_child(UiBuilder::new().max_rect(cell));
            let part = &record.item[*number];
            let name = record.current(part);
            let label = Text::user(UserText::from_model(part.label.clone()));
            let hint = part.hint.as_ref().map(|hint| Text::user(UserText::from_model(hint.clone())));
            let tile_id = id.with(*number);
            let click = ImageFieldView::tile(
                &mut child,
                config_dir,
                tile_id,
                name.as_str().unwrap_or_default(),
                (&label, hint.as_ref(), each),
            );
            match click {
                TileClick::Pick => {
                    let target = ImageTarget {
                        mod_index: index,
                        path: field.path.clone(),
                        record: Some((position, part.name.clone())),
                    };
                    out.push(PanelIntent::Action(PanelAction::PickImage(target)));
                }
                TileClick::Clear => changed = Some((part.name.clone(), hcl::Value::from(""))),
                TileClick::Nothing => {}
            }
            tallest = tallest.max(child.min_rect().height());
            left += each + gap;
        }
        ui.allocate_rect(Rect::from_min_size(start, vec2(width, tallest)), Sense::hover());
        changed
    }

    // the rule, the list's help at the left, then Move up, Move down and Remove
    fn footer(ui: &mut Ui, help: &str, position: usize, count: usize) -> Option<ListChange> {
        let gap = <spacing::M as SpacingToken>::VALUE;
        let width = ui.available_width();
        let remove = FormButton::new(
            FormButtonKind::Danger,
            Some(FormButton::DELETE),
            Some(Text::message(AmmMessage::Remove)),
            None,
        );
        let remove_size = remove.size(ui);
        let side = Self::FOOTER_HEIGHT;
        let help_width = (width - remove_size.x - 2.0 * side - 3.0 * gap).max(0.0);
        let galley = (!help.is_empty()).then(|| {
            let words = UiText::resolve(ui.ctx(), &Text::user(UserText::from_model(help.to_owned())));
            let dim = <color::TextDim as ColorToken>::VALUE;
            Draw::galley(ui.painter(), &words, Self::HELP, dim, TextFit::Wrap(help_width))
        });
        let content = galley.as_ref().map_or(0.0, |galley| galley.size().y).max(side);
        let rule = <spacing::Divider as SpacingToken>::VALUE;
        let (rect, _) = ui.allocate_exact_size(vec2(width, rule + Self::FOOTER_PAD_TOP + content), Sense::hover());
        let line = <color::Line as ColorToken>::VALUE;
        Draw::divider(ui.painter(), Rangef::new(rect.left(), rect.right()), rect.top(), line);
        let middle = rect.bottom() - content / 2.0;
        if let Some(galley) = galley {
            let at = pos2(rect.left(), middle - galley.size().y / 2.0);
            ui.painter().galley(at, galley, <color::TextDim as ColorToken>::VALUE);
        }
        let mut change = None;
        let remove_rect = Rect::from_center_size(pos2(rect.right() - remove_size.x / 2.0, middle), remove_size);
        if Placed::show(ui, remove_rect, |ui| remove.show(ui)).clicked() {
            change = Some(ListChange::Remove(position));
        }
        let down = Rect::from_center_size(pos2(remove_rect.left() - gap - side / 2.0, middle), vec2(side, side));
        let up = Rect::from_center_size(pos2(down.left() - gap - side / 2.0, middle), vec2(side, side));
        let down_button = FormButton::new(
            FormButtonKind::Outline,
            Some(FormButton::DOWN),
            None,
            Some(Text::message(AmmMessage::MoveDown)),
        );
        if Placed::show(ui, down, |ui| down_button.show_enabled(ui, position + 1 < count)).clicked() {
            change = Some(ListChange::Move { from: position, to: position + 1 });
        }
        let up_button = FormButton::new(
            FormButtonKind::Outline,
            Some(FormButton::UP),
            None,
            Some(Text::message(AmmMessage::MoveUp)),
        );
        if Placed::show(ui, up, |ui| up_button.show_enabled(ui, position > 0)).clicked() {
            change = Some(ListChange::Move { from: position, to: position - 1 });
        }
        change
    }
}
