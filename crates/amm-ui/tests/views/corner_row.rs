use amm_core::structs::frame::MenuScreen;
use amm_core::structs::menu::{MenuBadge, MenuBadgeTone, MenuScreens};
use amm_ui::model::PanelModel;
use amm_ui::views::CornerRowView;
use amml_ui::font::FontSource;
use amml_ui::theme::Theme;
use amml_ui::tokens::{ColorToken, color};
use egui::{Color32, Context, RawInput, Rect, Shape, pos2};

use crate::support::{FourMods, MINIMAP};

const SCREEN: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1920.0, 1080.0));

// the texts and the filled rect colours of one pass of the corner row
struct RowLook {
    texts: Vec<String>,
    fills: Vec<Color32>,
}

impl RowLook {
    fn of(mods: &FourMods) -> Self {
        let ctx = Context::default();
        Theme::install(&ctx, FontSource::Embedded);
        let model = PanelModel::new(&mods.manager, "1.4.1", 0);
        let mut shapes = Vec::new();
        // two passes, so the fonts the first one loads are there for the second
        for _ in 0..2 {
            let mut out = Vec::new();
            let raw = RawInput { screen_rect: Some(SCREEN), ..RawInput::default() };
            let mut output = ctx.run_ui(raw, |ui| {
                CornerRowView::show(ui, SCREEN, &model, &mut out);
            });
            output.textures_delta.clear();
            shapes = output.shapes.into_iter().map(|clipped| clipped.shape).collect();
        }
        let mut look = Self { texts: Vec::new(), fills: Vec::new() };
        look.collect(&shapes);
        look
    }

    fn collect(&mut self, shapes: &[Shape]) {
        for shape in shapes {
            match shape {
                Shape::Text(text) => self.texts.push(text.galley.text().to_owned()),
                Shape::Rect(rect) => self.fills.push(rect.fill),
                Shape::Vec(inner) => self.collect(inner),
                _ => {}
            }
        }
    }

    fn has_text(&self, text: &str) -> bool {
        self.texts.iter().any(|painted| painted == text)
    }
}

fn mods_with_entry() -> (FourMods, amm_core::structs::menu::MenuEntryId) {
    let mut mods = FourMods::new(MINIMAP);
    let dejavu = mods.dejavu;
    let id = mods
        .manager
        .register_menu_entry(dejavu, "Dejavu", "DV", MenuScreens::START)
        .unwrap_or_else(|error| panic!("{error}"));
    mods.manager.set_menu_screen(MenuScreen::Start);
    (mods, id)
}

fn update(mods: &mut FourMods, id: amm_core::structs::menu::MenuEntryId, detail: &str, badge: Option<MenuBadge>) {
    let dejavu = mods.dejavu;
    if let Err(error) = mods.manager.update_menu_entry(dejavu, id, detail, badge) {
        panic!("{error}");
    }
}

#[test]
fn an_entry_with_no_detail_and_no_badge_shows_its_mark_and_its_label_only() {
    let (mods, _) = mods_with_entry();

    let look = RowLook::of(&mods);

    assert!(look.has_text("DV") && look.has_text("Dejavu"), "{:?}", look.texts);
    assert!(!look.has_text("6 replays") && !look.has_text("Recording"), "{:?}", look.texts);
}

#[test]
fn an_entry_shows_the_detail_and_the_badge_the_mod_set_and_drops_them_when_cleared() {
    let (mut mods, id) = mods_with_entry();
    let badge = MenuBadge { text: "Recording".to_owned(), tone: MenuBadgeTone::Danger };

    update(&mut mods, id, "6 replays", Some(badge));
    let set = RowLook::of(&mods);
    update(&mut mods, id, "", None);
    let cleared = RowLook::of(&mods);

    assert!(set.has_text("6 replays") && set.has_text("Recording"), "{:?}", set.texts);
    assert!(!cleared.has_text("6 replays") && !cleared.has_text("Recording"), "{:?}", cleared.texts);
}

#[test]
fn the_badge_takes_the_colour_of_its_tone() {
    let tones = [
        (MenuBadgeTone::Danger, color::DangerSoft::VALUE),
        (MenuBadgeTone::Warning, color::WarningSoft::VALUE),
        (MenuBadgeTone::Accent, color::AccentSoft::VALUE),
    ];
    for (tone, soft) in tones {
        let (mut mods, id) = mods_with_entry();

        update(&mut mods, id, "", Some(MenuBadge { text: "Live".to_owned(), tone }));

        assert!(RowLook::of(&mods).fills.contains(&soft), "{tone:?}");
    }
}
