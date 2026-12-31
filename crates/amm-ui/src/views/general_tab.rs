use amm_core::services::settings::ColorCodec;
use std::path::Path;

use amm_core::structs::descriptor::{
    ApplyMode, ColorEncoding, EnumOption, EnumStyle, FieldKind, SettingField, SettingsSection,
};
use amm_core::structs::registry::{ModIndex, RegisteredMod};
use amml_i18n::text::{Text, UserText};
use amml_ui::icon::Icon;
use amml_ui::tokens::{SpacingToken, spacing};
use amml_ui::widget::{
    Banner, BannerTone, Chip, ChipKind, ChipTone, ColourField, ColourValue, DragField, Dropdown, DropdownOption,
    SectionCard, SectionCardRows, SettingControl, SettingRow, Slider,
};
use egui::{Id, Response, Sense, Ui, Vec2};

use crate::model::{ImageTarget, PanelAction, PanelIntent, PanelModel};
use crate::views::{CardDecor, FieldCard, ImageFieldView, ListFieldView, SegmentedChoice, ValueControl, ValueText};
use crate::{AmmId, AmmMessage};

/// The General tab: every schema section with its non-chord fields as a section card, each field a
/// setting row with its control, its apply mode and the value a game change wrote while the
/// operator's edit was pending.
pub struct GeneralTab;

impl GeneralTab {
    /// Paper: Mod manager screen 02, a slider's width.
    const SLIDER_WIDTH: f32 = 250.0;
    /// Paper: Mod manager screen 02, a dropdown's width.
    const CHOICE_WIDTH: f32 = 250.0;

    pub fn show(
        ui: &mut Ui,
        model: &PanelModel,
        registered: &RegisteredMod,
        refusal: Option<AmmMessage>,
        out: &mut Vec<PanelIntent>,
    ) {
        let sections: Vec<&SettingsSection> =
            registered.descriptor.settings.iter().filter(|section| Self::fields(section).next().is_some()).collect();
        if sections.is_empty() {
            let banner = Banner::new(BannerTone::Info, Text::message(AmmMessage::NoSettings));
            banner.body(Text::message(AmmMessage::NoSettingsBody)).show(ui);
            return;
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        Self::refusal(ui, refusal);
        let mut position = 0;
        for (number, section) in sections.iter().enumerate() {
            if number > 0 {
                ui.add_space(<spacing::L as SpacingToken>::VALUE);
            }
            // a hidden field keeps its position, so the ids of the others do not move when it shows
            let (mut lists, mut plain) = (Vec::new(), Vec::new());
            for field in Self::fields(section) {
                if matches!(field.kind, FieldKind::List { .. }) {
                    lists.push((position, field));
                } else {
                    plain.push((position, field));
                }
                position += 1;
            }
            plain.append(&mut lists);
            Self::section(ui, model, registered, section, &plain, out);
        }
    }

    /// Why the last chosen image was refused, above the settings.
    pub fn refusal(ui: &mut Ui, refusal: Option<AmmMessage>) {
        if let Some(message) = refusal {
            Banner::new(BannerTone::Danger, Text::message(message)).show(ui);
            ui.add_space(<spacing::L as SpacingToken>::VALUE);
        }
    }

    /// The fields `fields` of one section, each with its position, in that order; the hidden ones are left out.
    /// Settings that follow each other share a card under the section title, and a list has its own head and rows.
    pub fn section(
        ui: &mut Ui,
        model: &PanelModel,
        registered: &RegisteredMod,
        section: &SettingsSection,
        fields: &[(usize, &SettingField)],
        out: &mut Vec<PanelIntent>,
    ) {
        let index = registered.index;
        let stacked = Self::fields(section).any(|field| field.show_when.is_some());
        let shown: Vec<(usize, &SettingField)> =
            fields.iter().filter(|(_, field)| model.field_shown(index, field)).copied().collect();
        let is_list = |(_, field): &(usize, &SettingField)| matches!(field.kind, FieldKind::List { .. });
        for (number, run) in shown.chunk_by(|a, b| is_list(a) == is_list(b)).enumerate() {
            if run.first().is_some_and(is_list) {
                for &(at, field) in run {
                    if let FieldKind::List { add, item, summary } = &field.kind {
                        let list = (field, add.as_str(), item.as_slice(), summary.as_ref());
                        ListFieldView::show(ui, (model, index), list, Self::field_id(index, at), out);
                    }
                }
                continue;
            }
            if number > 0 {
                ui.add_space(<spacing::L as SpacingToken>::VALUE);
            }
            let title = Text::user(UserText::from_model(section.title.clone()));
            if stacked {
                FieldCard::show(ui, title, |card| {
                    for &(at, field) in run {
                        let id = Self::field_id(index, at);
                        if let Some(value) = Self::card_row(card, model, index, field, id, out) {
                            Self::edit(index, field, value, out);
                        }
                    }
                });
            } else {
                SectionCard::new(title).show(ui, |rows| {
                    for &(at, field) in run {
                        let id = Self::field_id(index, at);
                        if let Some(value) = Self::row(rows, model, index, field, id, out) {
                            Self::edit(index, field, value, out);
                        }
                    }
                });
            }
        }
    }

    fn edit(index: ModIndex, field: &SettingField, value: hcl::Value, out: &mut Vec<PanelIntent>) {
        let path = field.path.clone();
        out.push(PanelIntent::Action(PanelAction::Edit { mod_index: index, path, value }));
    }

    /// The id of the field at `position` among the fields of a mod's General tab.
    pub fn field_id(index: ModIndex, position: usize) -> Id {
        Id::unique(AmmId::Setting(position)).with(index)
    }

    // one field as a row of a `FieldCard`; a field with `show_when` is a stacked field. Returns the new value when
    // the operator changed it
    fn card_row(
        card: &mut FieldCard<'_>,
        model: &PanelModel,
        index: ModIndex,
        field: &SettingField,
        id: Id,
        out: &mut Vec<PanelIntent>,
    ) -> Option<hcl::Value> {
        let value = model.field_value(index, field);
        let mut edit = None;
        let mut pick = false;
        let config_dir = model.config_dir(index);
        let label = Text::user(UserText::from_model(field.label.clone()));
        let help = (!field.help.is_empty()).then(|| Text::user(UserText::from_model(field.help.clone())));
        let draft = model.draft(index);
        let decor = CardDecor {
            changed: draft.is_some_and(|draft| draft.is_edited(&field.path)),
            chip: Self::apply_chip(field.apply),
            note: draft
                .and_then(|draft| draft.game_change_note(&field.path))
                .map(|written| ValueText::changed_in_game(field, written)),
        };
        if field.show_when.is_some() {
            card.stacked((&label, help.as_ref()), decor, |ui, width| match &field.kind {
                FieldKind::Text { placeholder, lines, .. } => {
                    ValueControl::form_text(ui, id, (placeholder.as_deref(), *lines), &value, (width, &mut edit))
                }
                kind => Self::control(ui, id, kind, &value, (&mut edit, &mut pick, config_dir)),
            });
        } else {
            card.row((&label, help.as_ref()), decor, |ui| match &field.kind {
                FieldKind::Bool => ValueControl::toggle(ui, &value, &mut edit),
                kind => Self::control(ui, id, kind, &value, (&mut edit, &mut pick, config_dir)),
            });
        }
        if pick {
            let target = ImageTarget { mod_index: index, path: field.path.clone(), record: None };
            out.push(PanelIntent::Action(PanelAction::PickImage(target)));
        }
        edit
    }

    /// The settings of a section that have a row: all but the chords, which the key binds show.
    pub fn fields(section: &SettingsSection) -> impl Iterator<Item = &SettingField> {
        section.fields.iter().filter(|field| !matches!(field.kind, FieldKind::Chord))
    }

    // one field's row; returns the new value when the operator changed it
    fn row(
        rows: &mut SectionCardRows,
        model: &PanelModel,
        index: ModIndex,
        field: &SettingField,
        id: Id,
        out: &mut Vec<PanelIntent>,
    ) -> Option<hcl::Value> {
        let draft = model.draft(index);
        let value = model.field_value(index, field);
        let mut on = value.as_bool().unwrap_or(false);
        let mut edit = None;
        let mut pick = false;
        let config_dir = model.config_dir(index);
        let control = match &field.kind {
            FieldKind::Bool => SettingControl::Toggle(&mut on),
            kind => SettingControl::Other(Box::new(|ui, _| {
                Self::control(ui, id, kind, &value, (&mut edit, &mut pick, config_dir))
            })),
        };
        let mut row = SettingRow::new(Text::user(UserText::from_model(field.label.clone())), control)
            .changed(draft.is_some_and(|draft| draft.is_edited(&field.path)));
        if !field.help.is_empty() {
            row = row.help(Text::user(UserText::from_model(field.help.clone())));
        }
        if let Some(chip) = Self::apply_chip(field.apply) {
            row = row.chip(chip);
        }
        if let Some(written) = draft.and_then(|draft| draft.game_change_note(&field.path)) {
            row = row.note(ValueText::changed_in_game(field, written));
        }
        let response = rows.row(row);
        if pick {
            let target = ImageTarget { mod_index: index, path: field.path.clone(), record: None };
            out.push(PanelIntent::Action(PanelAction::PickImage(target)));
        }
        if matches!(field.kind, FieldKind::Bool) && response.changed() {
            return Some(hcl::Value::from(on));
        }
        edit
    }

    // the control of a field that is not on/off, laid right to left; `edit` gets a changed value
    fn control(
        ui: &mut Ui,
        id: Id,
        kind: &FieldKind,
        value: &hcl::Value,
        (edit, pick, config_dir): (&mut Option<hcl::Value>, &mut bool, Option<&Path>),
    ) -> Response {
        match kind {
            FieldKind::Int { min, max, step } => {
                let (low, high) = (*min as f64, *max as f64);
                let mut number = value.as_i64().unwrap_or(*min) as f64;
                let response = Self::number(ui, id, (low, high, *step as f64), &mut number, |field| field.decimals(0));
                if response.changed() {
                    *edit = Some(hcl::Value::from(number.round() as i64));
                }
                response
            }
            FieldKind::Float { min, max, step, unit } => {
                let mut number = value.as_f64().unwrap_or(*min);
                let decimals = u8::try_from(ValueText::decimals(*step)).unwrap_or(u8::MAX);
                let unit = ValueText::unit(unit.as_deref());
                let response =
                    Self::number(ui, id, (*min, *max, *step), &mut number, |field| field.decimals(decimals).unit(unit));
                if response.changed() {
                    *edit = Some(hcl::Value::from(number));
                }
                response
            }
            FieldKind::Enum { options, style: EnumStyle::Segmented } => {
                SegmentedChoice::show(ui, id, options, value, edit)
            }
            FieldKind::Enum { options, style: EnumStyle::Dropdown } => Self::choice(ui, id, options, value, edit),
            FieldKind::Color { alpha, encoding } => Self::colour(ui, id, (*alpha, *encoding), value, edit),
            FieldKind::Text { placeholder, .. } => ValueControl::text(ui, id, placeholder.as_deref(), value, edit),
            FieldKind::Image => {
                let (response, clicked) = ImageFieldView::show(ui, config_dir, value.as_str().unwrap_or_default());
                *pick = clicked;
                response
            }
            FieldKind::Bool | FieldKind::Chord | FieldKind::List { .. } => {
                ui.allocate_response(Vec2::ZERO, Sense::hover())
            }
        }
    }

    // a number field at the right with a slider before it, both on `number`
    fn number(
        ui: &mut Ui,
        id: Id,
        (min, max, step): (f64, f64, f64),
        number: &mut f64,
        look: impl FnOnce(DragField) -> DragField,
    ) -> Response {
        let field = ValueControl::drag(ui, id, (min, max, step), number, look);
        let slider = Slider::new(number, min..=max).step(step).show(ui, Self::SLIDER_WIDTH);
        field | slider
    }

    fn choice(
        ui: &mut Ui,
        id: Id,
        options: &[EnumOption],
        value: &hcl::Value,
        edit: &mut Option<hcl::Value>,
    ) -> Response {
        let labels =
            options.iter().map(|option| DropdownOption::new(Text::user(UserText::from_model(option.label.clone()))));
        let mut selected = options.iter().position(|option| option.value == *value);
        let response = Dropdown::new(id, &mut selected, labels.collect()).show(ui, Self::CHOICE_WIDTH);
        if response.changed() {
            *edit = selected.and_then(|picked| options.get(picked)).map(|option| option.value.clone());
        }
        response
    }

    fn colour(
        ui: &mut Ui,
        id: Id,
        (alpha, encoding): (bool, ColorEncoding),
        value: &hcl::Value,
        edit: &mut Option<hcl::Value>,
    ) -> Response {
        let [r, g, b, a] = ColorCodec::to_rgba(value, encoding).unwrap_or([u8::MAX; 4]);
        let mut colour = ColourValue { rgba: [r, g, b, if alpha { a } else { u8::MAX }], alpha };
        let response = ColourField::new(id, &mut colour).show(ui);
        if response.changed() {
            let [r, g, b, a] = colour.rgba;
            *edit = Some(ColorCodec::from_rgba([r, g, b, if alpha { a } else { u8::MAX }], encoding));
        }
        response
    }

    fn apply_chip(apply: ApplyMode) -> Option<Chip> {
        let message = match apply {
            ApplyMode::Live => return None,
            ApplyMode::WorldReload => AmmMessage::AppliesAfterReload,
            ApplyMode::Restart => AmmMessage::AppliesAfterRestart,
        };
        Some(Chip::new(ChipKind::Display(ChipTone::Outline), Text::message(message)).icon(Icon::Info))
    }
}
