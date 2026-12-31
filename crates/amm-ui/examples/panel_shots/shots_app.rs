use amm_core::structs::frame::MenuScreen;
use amm_ui::AmmMessage;
use amm_ui::model::{ListOpen, PanelController, PanelIntent, PanelModel};
use amm_ui::runtime::{IconTextures, PanelLocale};
use amm_ui::views::{GeneralTab, PanelLayout};
use amml_i18n::text::Text;
use amml_ui::font::FontSource;
use amml_ui::text::UiLocale;
use amml_ui::text::UiText;
use amml_ui::theme::Theme;
use egui::{Context, Ui, ViewportCommand, vec2};

use crate::full_length::FullLength;
use crate::game_backdrop::GameBackdrop;
use crate::scene::Scene;
use crate::server_scene::ServerScene;
use crate::shot::Shot;
use crate::shot_runner::ShotRunner;

// Draws the manager panel over a stand-in game frame, one shot after another
pub struct ShotsApp {
    scene: Scene,
    // the one mod of the server shots, in managers of their own so the other shots keep their four mods
    servers: ServerScene,
    shot: usize,
    controller: PanelController,
    intents: Vec<PanelIntent>,
    icons: IconTextures,
    runner: Option<ShotRunner>,
}

impl ShotsApp {
    const MANAGER_VERSION: &str = "1.4.1";

    /// `locale` is a language code, as the manager stores it: empty for English.
    pub fn new(
        ctx: &Context,
        mut scene: Scene,
        mut servers: ServerScene,
        runner: Option<ShotRunner>,
        first: usize,
        locale: &str,
    ) -> Self {
        Theme::install(ctx, FontSource::Embedded);
        // the second record of the server list is open in every server shot: the servers list is the third field
        let mut open = ListOpen::load(ctx);
        open.added(GeneralTab::field_id(servers.servers, 2), 1);
        open.store(ctx);
        UiLocale::set(ctx, PanelLocale::localizer(locale));
        let shot = first.min(Shot::ALL.len() - 1);
        Self::stage(&mut scene, &mut servers, Shot::ALL[shot]);
        let controller = Shot::ALL[shot].controller(&scene, &servers);
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Self::size(Shot::ALL[shot])));
        Self { scene, servers, shot, controller, intents: Vec::new(), icons: IconTextures::new(), runner }
    }

    // a menu shot closes the panel on the start screen; every other shot has the panel open
    fn stage(scene: &mut Scene, servers: &mut ServerScene, shot: Shot) {
        scene.manager.set_menu_screen(if shot.is_menu() { MenuScreen::Start } else { MenuScreen::None });
        scene.manager.set_panel_open(!shot.is_menu());
        servers.manager.set_panel_open(true);
        servers.url_manager.set_panel_open(true);
    }

    fn size(shot: Shot) -> egui::Vec2 {
        let [width, height] = shot.window_size();
        vec2(width, height)
    }

    fn advance(&mut self, ctx: &Context) {
        self.shot += 1;
        match Shot::ALL.get(self.shot) {
            Some(next) => {
                Self::stage(&mut self.scene, &mut self.servers, *next);
                self.controller = next.controller(&self.scene, &self.servers);
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(Self::size(*next)));
            }
            None => ctx.send_viewport_cmd(ViewportCommand::Close),
        }
    }

    // keeps a --view run responsive: page, tab and rebind changes go to the controller
    fn apply_intents(&mut self) {
        for intent in self.intents.drain(..) {
            match intent {
                PanelIntent::Action(action) => {
                    self.controller.on_action(&action);
                }
                PanelIntent::ShowPage(page) => self.controller.show_page(page),
                PanelIntent::BeginRebind(target) => self.controller.begin_rebind(target),
                PanelIntent::Search(text) => self.controller.search(text),
            }
        }
    }
}

impl eframe::App for ShotsApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let Some(shot) = Shot::ALL.get(self.shot).copied() else {
            return;
        };
        GameBackdrop::paint(ui.painter(), ui.max_rect());
        if shot.is_menu() {
            GameBackdrop::paint_menu(ui.painter(), ui.max_rect());
        }
        let manager = match shot {
            Shot::ServerList | Shot::ServerFull => &self.servers.manager,
            Shot::ServerUrl => &self.servers.url_manager,
            _ => &self.scene.manager,
        };
        let model = PanelModel::new(manager, Self::MANAGER_VERSION, shot.now_ms());
        self.icons.sync(ui.ctx(), &model);
        self.controller.update_search(&model, || UiText::resolve(ui.ctx(), &Text::message(AmmMessage::KeybindsTitle)));
        if shot == Shot::ServerFull {
            let parts = (&self.controller, &self.icons);
            FullLength::paint(ui, &model, parts, self.servers.servers, &mut self.intents);
        } else {
            PanelLayout::show(ui, &model, &self.controller, &self.icons, &mut self.intents);
        }
        self.apply_intents();
        let ctx = ui.ctx().clone();
        let saved = self.runner.as_mut().is_some_and(|runner| runner.tick(&ctx, shot.file_name()));
        if saved {
            self.advance(&ctx);
        }
    }
}
