use amm_core::services::input::CornerRow;
use amm_core::structs::menu::{CornerSlot, CornerTarget, MenuBadgeTone, MenuEntry};
use amml_i18n::text::{Text, UserText};
use amml_ui::icon::Icon;
use amml_ui::widget::{CornerButton, CornerButtonLead, EntryBadge, EntryButton, PillTone};
use egui::{Rect, Ui, UiBuilder, pos2};

use crate::model::{PanelAction, PanelIntent, PanelModel};

/// The corner row in the bottom-right while the game shows its own cursor: the square Mods button, then each
/// mod's menu entry for this screen to its left. It sits above the game's version text, so it never covers it.
/// A click on Mods asks to open the panel; a click on an entry asks to tell its mod.
pub struct CornerRowView;

impl CornerRowView {
    /// Draws the row and returns the rect around it, in points.
    pub fn show(ui: &mut Ui, screen: Rect, model: &PanelModel, out: &mut Vec<PanelIntent>) -> Option<Rect> {
        let mut buttons: Vec<(CornerTarget, EntryButton)> = model
            .menu_entries()
            .map(|entry| (CornerTarget::Entry { owner: entry.owner, id: entry.id }, Self::entry_button(entry)))
            .collect();
        let widths: Vec<(CornerTarget, f32)> =
            buttons.iter().map(|(target, button)| (*target, button.width(ui.ctx()))).collect();
        let mut slots: Vec<CornerSlot> = Vec::with_capacity(widths.len() + 1);
        CornerRow::layout(screen.width(), screen.height(), &widths, &mut slots);
        for slot in &slots {
            let [min_x, min_y, max_x, max_y] = slot.rect;
            let rect = Rect::from_min_max(pos2(min_x, min_y), pos2(max_x, max_y));
            // a child ui, so the row never moves the cursor of the screen under it
            let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
            let clicked = match slot.target {
                CornerTarget::Mods => CornerButton::new(CornerButtonLead::Icon(Icon::Mods)).show(&mut child).clicked(),
                CornerTarget::Entry { .. } => {
                    let Some(position) = buttons.iter().position(|(target, _)| *target == slot.target) else {
                        continue;
                    };
                    buttons.remove(position).1.show(&mut child).clicked()
                }
            };
            if clicked {
                let action = match slot.target {
                    CornerTarget::Mods => PanelAction::Open,
                    CornerTarget::Entry { owner, id } => PanelAction::MenuEntry { owner, id },
                };
                out.push(PanelIntent::Action(action));
            }
        }
        CornerRow::bounds(&slots)
            .map(|[min_x, min_y, max_x, max_y]| Rect::from_min_max(pos2(min_x, min_y), pos2(max_x, max_y)))
    }

    // a mod's entry: its mark, its label, its detail line and its badge, all as the mod gave them
    fn entry_button(entry: &MenuEntry) -> EntryButton {
        let user = |text: &str| Text::user(UserText::from_model(text.to_owned()));
        let detail = (!entry.detail.is_empty()).then(|| user(&entry.detail));
        let badge = entry.badge.as_ref().map(|badge| EntryBadge::new(Self::pill_tone(badge.tone), user(&badge.text)));
        EntryButton::new(UserText::from_model(entry.mark.clone()), user(&entry.label), detail, badge)
    }

    fn pill_tone(tone: MenuBadgeTone) -> PillTone {
        match tone {
            MenuBadgeTone::Accent => PillTone::Accent,
            MenuBadgeTone::Success => PillTone::Success,
            MenuBadgeTone::Warning => PillTone::Warning,
            MenuBadgeTone::Danger => PillTone::Danger,
        }
    }
}
