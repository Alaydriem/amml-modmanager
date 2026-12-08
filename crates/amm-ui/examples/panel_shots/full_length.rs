use amm_core::structs::registry::ModIndex;
use amm_ui::model::{PanelController, PanelIntent, PanelModel, PanelPage};
use amm_ui::runtime::IconTextures;
use amm_ui::views::{HeaderView, ModDetailView, ModListView, PanelLayout};
use amml_ui::draw::{Corner, Draw};
use amml_ui::tokens::rule::Elevation;
use amml_ui::tokens::{ColorToken, SpacingToken, color, spacing};
use amml_ui::widget::{Surface, SurfaceLevel};
use egui::{Rect, Ui, UiBuilder, pos2, vec2};

// The panel as `PanelLayout` draws it on a 1554 point wide screen, stretched down to the window's bottom: the page of the mod
// shows unclipped. The panel's own height is capped, so this shot builds its parts itself.
pub struct FullLength;

impl FullLength {
    const MARGIN: f32 = 32.0;
    const SMALL: [f32; 2] = [1554.0, 800.0];

    pub fn paint(
        ui: &mut Ui,
        model: &PanelModel,
        (controller, icons): (&PanelController, &IconTextures),
        index: ModIndex,
        out: &mut Vec<PanelIntent>,
    ) {
        let screen = ui.max_rect();
        let small = Rect::from_min_size(egui::Pos2::ZERO, vec2(Self::SMALL[0], Self::SMALL[1]));
        let panel = PanelLayout::panel_rect(small);
        let bottom = screen.bottom() - Self::MARGIN;
        let rect = Rect::from_min_max(panel.min, pos2(panel.max.x, bottom));
        Draw::fill(ui.painter(), screen, Corner::None, <color::BgOverlay as ColorToken>::VALUE);
        let painter = ui.painter().clone();
        Surface::paint(&painter, rect, SurfaceLevel::Panel, Elevation::Floating);
        let header = Rect::from_min_size(rect.min, vec2(rect.width(), HeaderView::height()));
        HeaderView::show(&mut ui.new_child(UiBuilder::new().max_rect(header)), model, out);
        Draw::stroke(&painter, rect, Corner::Panel, <color::LineStrong as ColorToken>::VALUE);
        let sidebar = PanelLayout::sidebar(small);
        let line = <spacing::Divider as SpacingToken>::VALUE;
        let divider_x = sidebar.right() + <spacing::L as SpacingToken>::VALUE;
        let divider =
            Rect::from_min_max(pos2(divider_x, header.bottom()), pos2(divider_x + line, rect.bottom() - line));
        Draw::fill(&painter, divider, Corner::None, <color::Line as ColorToken>::VALUE);
        let list = Rect::from_min_max(sidebar.min, pos2(sidebar.max.x, sidebar.max.y));
        ModListView::show(&mut ui.new_child(UiBuilder::new().max_rect(list)), model, PanelPage::Mod(index), icons, out);
        let pane = PanelLayout::pane(small);
        let pane = Rect::from_min_max(pane.min, pos2(pane.max.x, bottom - <spacing::L as SpacingToken>::VALUE));
        ModDetailView::show(&mut ui.new_child(UiBuilder::new().max_rect(pane)), model, controller, icons, index, out);
    }
}
