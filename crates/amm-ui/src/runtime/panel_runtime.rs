use amm_core::services::egui_bridge::{MeshFlattener, RawInputBuilder};
use amm_core::structs::frame::{FrameInputData, UiEvent, UiEventKind};
use amm_core::structs::input::Modifiers;
use amm_core::structs::mesh::MeshBuffers;
use std::path::PathBuf;
use std::sync::Arc;

use amml_i18n::localize::Localizer;
use amml_i18n::text::Text;
use amml_ui::font::FontSource;
use amml_ui::text::{UiLocale, UiText};
use amml_ui::theme::Theme;
use egui::{Context, Event, OutputCommand, PlatformOutput, RawInput, Rect};

use crate::AmmMessage;
use crate::model::{PanelAction, PanelController, PanelIntent, PanelModel};
use crate::runtime::{IconTextures, PanelLocale};
use crate::views::{HeaderView, ModDetailView, PanelLayout};

/// The manager's own egui pass: the panel, the toasts and the menu button. It owns the
/// egui context, the panel state and the reused event, intent and action buffers. The host runs it
/// on each frame where the panel is open, a toast is visible or the menu button shows, draws `out`,
/// and applies the returned actions.
pub struct PanelRuntime {
    fonts: FontSource,
    // the panel's words in the manager's language; set again on every new context
    localizer: Arc<Localizer>,
    ctx: Context,
    builder: RawInputBuilder,
    controller: PanelController,
    // one texture per mod icon, uploaded into `ctx`
    icons: IconTextures,
    events: Vec<UiEvent>,
    intents: Vec<PanelIntent>,
    actions: Vec<PanelAction>,
    // the menu button's rect in physical pixels from the last pass that drew it
    menu_button: Option<[f32; 4]>,
    // the panel's close button rect in physical pixels from the last pass that drew the panel
    close_button: Option<[f32; 4]>,
    // the search field's rect in physical pixels from the last pass that drew it
    search_field: Option<[f32; 4]>,
    // a text field had keyboard focus at the end of the last pass
    text_focused: bool,
    // clipboard text the host read for a Ctrl+V, given to the focused field in the next pass
    pasted: Option<String>,
    // a Ctrl+V reached a focused field and the host has not read the clipboard for it yet
    paste_wanted: bool,
    // the last text a Ctrl+C or Ctrl+X copied that the host has not put on the clipboard yet
    copied: Option<String>,
}

impl PanelRuntime {
    const ESCAPE: u32 = 0x1B;

    /// `locale` is the manager's language code: empty for English, `en_XA` for the pseudo-locale. `image_chooser`
    /// gives the file of an image setting; it runs on a thread of its own and may block.
    pub fn new(fonts: FontSource, locale: &str, image_chooser: fn() -> Option<PathBuf>) -> Self {
        let localizer = PanelLocale::localizer(locale);
        Self {
            fonts,
            ctx: Self::context(fonts, &localizer),
            localizer,
            builder: RawInputBuilder::new(),
            controller: PanelController::with_image_chooser(image_chooser),
            icons: IconTextures::new(),
            events: Vec::new(),
            intents: Vec::new(),
            actions: Vec::new(),
            menu_button: None,
            close_button: None,
            search_field: None,
            text_focused: false,
            pasted: None,
            paste_wanted: false,
            copied: None,
        }
    }

    /// Runs one pass, fills `out` in physical pixels, and returns the actions for the host. The
    /// returned slice is reused by the next call.
    pub fn run(&mut self, input: &FrameInputData, model: &PanelModel, out: &mut MeshBuffers) -> &[PanelAction] {
        self.actions.clear();
        self.intents.clear();
        self.keys(input, model);
        self.drop_focus_after_close();
        let filtered = FrameInputData { events: &self.events, ..*input };
        let mut raw = RawInput::default();
        self.builder.build(&filtered, &mut raw);
        self.paste_into(&mut raw);
        self.icons.sync(&self.ctx, model);
        let controller = &mut self.controller;
        let icons = &self.icons;
        let intents = &mut self.intents;
        let mut corner = None;
        self.ctx.data_mut(|data| {
            data.remove::<Rect>(HeaderView::close_id());
            data.remove::<Rect>(ModDetailView::search_id());
        });
        let mut output = self.ctx.run_ui(raw, |ui| {
            controller.update_search(model, || UiText::resolve(ui.ctx(), &Text::message(AmmMessage::KeybindsTitle)));
            corner = PanelLayout::show(ui, model, controller, icons, intents);
            if controller.apply_search(intents) {
                ui.ctx().request_discard("the search text changed");
            }
        });
        let ppp = output.pixels_per_point;
        self.text_focused = self.ctx.text_edit_focused();
        self.take_copy(&mut output.platform_output);
        let primitives = self.ctx.tessellate(std::mem::take(&mut output.shapes), ppp);
        let textures = self.ctx.tex_manager();
        MeshFlattener::flatten(&primitives, &output.textures_delta, &textures.read(), ppp, out);
        output.textures_delta.clear();
        self.menu_button = corner.map(|rect| Self::pixels(input, rect));
        let close = self.ctx.data(|data| data.get_temp::<Rect>(HeaderView::close_id()));
        self.close_button = close.map(|rect| Self::pixels(input, rect));
        let field = self.ctx.data(|data| data.get_temp::<Rect>(ModDetailView::search_id()));
        self.search_field = field.map(|rect| Self::pixels(input, rect));
        self.apply_intents();
        if let Some(edit) = self.controller.finish_image_pick(model) {
            self.push(&edit);
        }
        &self.actions
    }

    /// Where the last pass drew the corner row (the Mods button and the menu entries) in physical pixels, or `None`
    /// when it drew none.
    pub fn menu_button_rect(&self) -> Option<[f32; 4]> {
        self.menu_button
    }

    /// Where the last pass drew the panel's close button in physical pixels, or `None` when it drew no panel.
    pub fn close_button_rect(&self) -> Option<[f32; 4]> {
        self.close_button
    }

    /// Where the last pass drew the search field in physical pixels, or `None` when it drew none.
    pub fn search_field_rect(&self) -> Option<[f32; 4]> {
        self.search_field
    }

    /// True once after a pass where Ctrl+V reached a focused text field. egui has no clipboard of its own, so the
    /// host then reads the clipboard and gives the text back with `paste`.
    pub fn take_paste_request(&mut self) -> bool {
        std::mem::replace(&mut self.paste_wanted, false)
    }

    /// Clipboard text for the field that asked with Ctrl+V. The next pass gives it to that field; when no field has
    /// focus by then, the text is dropped.
    pub fn paste(&mut self, text: String) {
        self.pasted = Some(text);
    }

    /// The text the last Ctrl+C or Ctrl+X copied, once, for the host to put on the clipboard.
    pub fn take_copied(&mut self) -> Option<String> {
        self.copied.take()
    }

    /// The device dropped every texture: the next pass sends the full font atlas again.
    pub fn textures_lost(&mut self) {
        self.ctx = Self::context(self.fonts, &self.localizer);
        self.icons.clear();
        self.text_focused = false;
    }

    /// The person picked another language: the next pass draws in it.
    pub fn set_locale(&mut self, code: &str) {
        self.localizer = PanelLocale::localizer(code);
        UiLocale::set(&self.ctx, Arc::clone(&self.localizer));
    }

    /// The panel state, for host commands that must follow the panel's rules, such as the toggle
    /// chord closing the panel through `on_action(&PanelAction::Close)`.
    pub fn controller_mut(&mut self) -> &mut PanelController {
        &mut self.controller
    }

    // a rect in points as physical pixels
    fn pixels(input: &FrameInputData, rect: Rect) -> [f32; 4] {
        let ppp = input.pixels_per_point.max(f32::EPSILON);
        [rect.min.x * ppp, rect.min.y * ppp, rect.max.x * ppp, rect.max.y * ppp]
    }

    fn context(fonts: FontSource, localizer: &Arc<Localizer>) -> Context {
        let ctx = Context::default();
        Theme::install(&ctx, fonts);
        UiLocale::set(&ctx, Arc::clone(localizer));
        ctx
    }

    // Takes the key events the panel itself handles out of the stream egui sees: every key while a
    // rebind waits for its chord, where Escape cancels it, and Escape, which clears the search text, else closes.
    fn keys(&mut self, input: &FrameInputData, model: &PanelModel) {
        self.events.clear();
        let keyboard = input.input_flags & FrameInputData::ALLOW_KEYBOARD != 0;
        for event in input.events {
            let is_key = event.kind == UiEventKind::Key || event.kind == UiEventKind::Char;
            if !keyboard || !model.panel_open() || !is_key {
                self.events.push(*event);
                continue;
            }
            if self.controller.rebinding().is_some() {
                if event.kind == UiEventKind::Key {
                    let mods = Self::modifiers(event.modifiers);
                    if let Some(action) = self.controller.on_key(event.key, event.down, mods) {
                        self.actions.push(action);
                    }
                }
                continue;
            }
            if event.kind == UiEventKind::Key && event.key == Self::ESCAPE {
                if event.down && !self.controller.search_text().is_empty() {
                    self.controller.clear_search();
                } else if event.down {
                    self.push(&PanelAction::Close);
                }
                continue;
            }
            self.events.push(*event);
        }
    }

    // egui keeps the focus while no pass runs, so a field would have it again when the panel opens
    fn drop_focus_after_close(&mut self) {
        if !self.controller.take_closed() {
            return;
        }
        self.ctx.memory_mut(|memory| {
            if let Some(id) = memory.focused() {
                memory.surrender_focus(id);
            }
        });
        self.text_focused = false;
    }

    // Gives pasted text to the field that had focus in the last pass, and notes a Ctrl+V that reached one.
    fn paste_into(&mut self, raw: &mut RawInput) {
        let asked = self.builder.take_paste_request();
        let pasted = self.pasted.take();
        if !self.text_focused {
            return;
        }
        if let Some(text) = pasted {
            raw.events.push(Event::Paste(text));
        }
        self.paste_wanted |= asked;
    }

    fn take_copy(&mut self, output: &mut PlatformOutput) {
        for command in output.commands.drain(..) {
            if let OutputCommand::CopyText(text) = command {
                self.copied = Some(text);
            }
        }
    }

    fn apply_intents(&mut self) {
        let intents = std::mem::take(&mut self.intents);
        for intent in &intents {
            match intent {
                PanelIntent::Action(action) => self.push(action),
                PanelIntent::ShowPage(page) => self.controller.show_page(*page),
                PanelIntent::BeginRebind(target) => self.controller.begin_rebind(*target),
                PanelIntent::Search(text) => self.controller.search(text.clone()),
            }
        }
        self.intents = intents;
    }

    fn push(&mut self, action: &PanelAction) {
        if let Some(result) = self.controller.on_action(action) {
            self.actions.push(result);
        }
    }

    fn modifiers(mask: u8) -> Modifiers {
        Modifiers {
            ctrl: mask & UiEvent::MOD_CTRL != 0,
            shift: mask & UiEvent::MOD_SHIFT != 0,
            alt: mask & UiEvent::MOD_ALT != 0,
        }
    }
}
