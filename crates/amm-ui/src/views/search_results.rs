use amm_core::structs::descriptor::SettingsSection;
use amm_core::structs::registry::RegisteredMod;
use amm_core::structs::settings::{SearchGroup, SearchResults};
use amml_i18n::text::{Text, UserText};
use amml_ui::tokens::{SpacingToken, spacing};
use amml_ui::widget::{Banner, BannerTone, SectionHeader};
use egui::Ui;

use crate::AmmMessage;
use crate::model::{PanelController, PanelIntent, PanelModel, RebindTarget};
use crate::views::{GeneralTab, KeybindsTab};

/// What the search found on a mod's page: the matching settings in the cards of their sections and the matching
/// key binds in one group, best group first.
pub struct SearchResultsView;

impl SearchResultsView {
    pub fn show(
        ui: &mut Ui,
        (model, controller): (&PanelModel, &PanelController),
        registered: &RegisteredMod,
        results: &SearchResults,
        out: &mut Vec<PanelIntent>,
    ) {
        ui.spacing_mut().item_spacing.y = 0.0;
        if results.groups.is_empty() {
            let typed = Text::user(UserText::from_model(controller.search_text().to_owned()));
            Banner::new(BannerTone::Info, Text::message(AmmMessage::NoSettingsMatch)).body(typed).show(ui);
            return;
        }
        GeneralTab::refusal(ui, controller.image_refusal());
        let mut drawn = false;
        for group in &results.groups {
            // a group whose settings are all hidden now draws nothing
            if !Self::visible(model, registered, group) {
                continue;
            }
            if drawn {
                ui.add_space(<spacing::L as SpacingToken>::VALUE);
            }
            drawn = true;
            match group {
                SearchGroup::Settings { section, fields } => {
                    let Some(section_of) = registered.descriptor.settings.get(*section) else {
                        continue;
                    };
                    let before: usize = registered.descriptor.settings.iter().take(*section).map(Self::count).sum();
                    let fields: Vec<_> = fields
                        .iter()
                        .filter_map(|at| {
                            let field = section_of.fields.get(*at)?;
                            let own = GeneralTab::fields(section_of).position(|other| other.path == field.path)?;
                            Some((before + own, field))
                        })
                        .collect();
                    GeneralTab::section(ui, model, registered, section_of, &fields, out);
                }
                SearchGroup::Keybinds { actions } => {
                    SectionHeader::new(Text::message(AmmMessage::KeybindsTitle)).show(ui);
                    let rows = model.keybind_rows();
                    let found = actions.iter().filter_map(|action| {
                        rows.iter().find(|row| {
                            matches!(row.target, RebindTarget::Mod { mod_index, action: of }
                                if mod_index == registered.index && usize::from(of) == *action)
                        })
                    });
                    KeybindsTab::table(ui, model, controller, found, out);
                }
            }
        }
    }

    fn count(section: &SettingsSection) -> usize {
        GeneralTab::fields(section).count()
    }

    fn visible(model: &PanelModel, registered: &RegisteredMod, group: &SearchGroup) -> bool {
        match group {
            SearchGroup::Settings { section, fields } => {
                registered.descriptor.settings.get(*section).is_some_and(|section| {
                    fields
                        .iter()
                        .filter_map(|at| section.fields.get(*at))
                        .any(|field| model.field_shown(registered.index, field))
                })
            }
            SearchGroup::Keybinds { actions } => !actions.is_empty(),
        }
    }
}
