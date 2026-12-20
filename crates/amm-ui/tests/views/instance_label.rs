use std::path::Path;

use amm_core::structs::descriptor::Capability;
use amm_core::structs::frame::MenuScreen;
use amm_core::structs::menu::MenuScreens;
use amm_ui::model::{PanelController, PanelModel};
use amm_ui::runtime::IconTextures;
use amm_ui::views::{CornerRowView, InstanceLabelView, PanelLayout};
use amml_ui::font::FontSource;
use amml_ui::theme::Theme;
use egui::{Context, RawInput, Rect, Shape, pos2};

use crate::support::{FourMods, MINIMAP};

const SCREEN: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1920.0, 1080.0));
const INSTANCE: &str = "1.26.71-test";

// the texts and rects of one pass of the corner row and the label
struct LabelLook {
    texts: Vec<(String, Rect, usize)>,
    corner: Option<Rect>,
    label: Option<Rect>,
}

impl LabelLook {
    fn of(mods: &FourMods) -> Self {
        Self::run(mods, |ui, model| {
            let corner = CornerRowView::show(ui, SCREEN, model, &mut Vec::new());
            let label = corner.and_then(|corner| InstanceLabelView::show(ui, corner, model));
            (corner, label)
        })
    }

    fn of_layout(mods: &FourMods) -> Self {
        let controller = PanelController::new();
        let icons = IconTextures::new();
        Self::run(mods, |ui, model| (PanelLayout::show(ui, model, &controller, &icons, &mut Vec::new()), None))
    }

    fn run(mods: &FourMods, mut pass: impl FnMut(&mut egui::Ui, &PanelModel) -> (Option<Rect>, Option<Rect>)) -> Self {
        let ctx = Context::default();
        Theme::install(&ctx, FontSource::Embedded);
        let model = PanelModel::new(&mods.manager, "1.4.1", 0);
        let mut shapes = Vec::new();
        let mut rects = (None, None);
        // two passes, so the fonts the first one loads are there for the second
        for _ in 0..2 {
            let raw = RawInput { screen_rect: Some(SCREEN), ..RawInput::default() };
            let mut output = ctx.run_ui(raw, |ui| rects = pass(ui, &model));
            output.textures_delta.clear();
            shapes = output.shapes.into_iter().map(|clipped| clipped.shape).collect();
        }
        let mut look = Self { texts: Vec::new(), corner: rects.0, label: rects.1 };
        look.collect(&shapes);
        look
    }

    fn collect(&mut self, shapes: &[Shape]) {
        for shape in shapes {
            match shape {
                Shape::Text(text) => {
                    let rect = text.galley.rect.translate(text.pos.to_vec2());
                    self.texts.push((text.galley.text().to_owned(), rect, text.galley.rows.len()));
                }
                Shape::Vec(inner) => self.collect(inner),
                _ => {}
            }
        }
    }

    fn label_text(&self) -> Option<&(String, Rect, usize)> {
        self.texts.iter().find(|(text, _, _)| text.starts_with("AMML / "))
    }
}

fn start_screen(instance: Option<&str>) -> FourMods {
    let mut mods = FourMods::new(MINIMAP);
    let dir = instance.map(|name| Path::new(r"C:\instances").join(name));
    mods.manager.set_instance_dir(dir.as_deref());
    mods.manager.set_menu_screen(MenuScreen::Start);
    mods
}

#[test]
fn label_shows_the_instance_name() {
    let look = LabelLook::of(&start_screen(Some(INSTANCE)));

    let label = look.label_text().map(|(text, _, _)| text.as_str());
    assert_eq!(label, Some("AMML / 1.26.71-test"), "{:?}", look.texts);
}

#[test]
fn label_sits_above_the_row_with_its_right_edge_on_the_row() {
    let mut mods = start_screen(Some(INSTANCE));
    for (owner, label, mark) in [(mods.dejavu, "Dejavu", "DV"), (mods.freecam, "Freecam", "FC")] {
        if let Err(error) = mods.manager.register_menu_entry(owner, label, mark, MenuScreens::START) {
            panic!("{error}");
        }
    }

    let look = LabelLook::of(&mods);

    let (Some(corner), Some(label)) = (look.corner, look.label) else {
        panic!("no corner row or no label: {:?}", look.texts);
    };
    assert!(label.max.y <= corner.min.y, "label {label:?} is not above the row {corner:?}");
    assert!((label.max.x - corner.max.x).abs() <= 1.0, "label {label:?} does not end at the row {corner:?}");
}

#[test]
fn a_long_instance_name_stays_on_one_line() {
    let name = "1.26.71.01-a-very-long-instance-name-test";
    assert_eq!(name.len(), 41);

    let look = LabelLook::of(&start_screen(Some(name)));

    let rows = look.label_text().map(|(_, _, rows)| *rows);
    assert_eq!(rows, Some(1), "{:?}", look.texts);
}

#[test]
fn no_instance_no_label() {
    let look = LabelLook::of(&start_screen(None));

    assert!(look.corner.is_some());
    assert_eq!(look.label, None);
    assert!(look.label_text().is_none(), "{:?}", look.texts);
}

#[test]
fn the_instance_label_shows_with_the_menu_button_only() {
    let mut mods = start_screen(Some(INSTANCE));
    assert!(LabelLook::of_layout(&mods).label_text().is_some());

    mods.manager.set_panel_open(true);
    assert!(LabelLook::of_layout(&mods).label_text().is_none(), "label drawn over the open panel");

    mods.manager.set_panel_open(false);
    mods.manager.set_menu_screen(MenuScreen::None);
    assert!(LabelLook::of_layout(&mods).label_text().is_none(), "label drawn during play");
}

#[test]
fn a_toast_stays_above_the_instance_label() {
    let mut mods = start_screen(Some(INSTANCE));
    let (dejavu, freecam) = (mods.dejavu, mods.freecam);
    mods.manager.acquire(dejavu, Capability::Camera, 0).unwrap_or_else(|error| panic!("dejavu acquires: {error}"));
    // freecam's shared claim is denied while DejaVu holds the camera exclusively: a denied toast
    mods.manager.acquire(freecam, Capability::Camera, 0).unwrap_or_else(|error| panic!("freecam asks: {error}"));

    let look = LabelLook::of_layout(&mods);

    let find = |wanted: &str| look.texts.iter().find(|(text, _, _)| text == wanted).map(|(_, rect, _)| *rect);
    let (Some(label), Some(message)) = (find("AMML / 1.26.71-test"), find("Freecam: the request was denied.")) else {
        panic!("no label or no toast in {:?}", look.texts);
    };
    assert!(message.max.y < label.min.y, "toast {message:?} reaches the label {label:?}");
}
