use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use amm_abi::types::{AmmCallbacks, AmmEvent, AmmHandle, AmmStatus};
use amm_client::bridge::{ClipboardBackend, ClipboardWorker};
use amm_core::config::ManagerConfig;
use amm_core::errors::ManagerError;
use amm_core::services::HubCatalog;
use amm_core::services::descriptor::DescriptorChecker;
use amm_core::services::manager::ManagerService;
use amm_core::services::settings::{ChordText, ManagerConfigFile};
use amm_core::services::{ControlBook, PackagedIcon, PanicGuard, PathRules};
use amm_core::structs::control::ControlValue;
use amm_core::structs::descriptor::Capability;
use amm_core::structs::event::ModEvent;
use amm_core::structs::frame::{FrameInputData, LayerKind, UiEvent, UiEventKind};
use amm_core::structs::hub::{CallbackId, OwnerId};
use amm_core::structs::icon::ModIcon;
use amm_core::structs::input::GameViewport;
use amm_core::structs::input::{InputEvent, Modifiers, RouteDecision};
use amm_core::structs::lease::AcquireOutcome;
use amm_core::structs::manager::TextureGrant;
use amm_core::structs::menu::{MenuBadge, MenuEntryId, MenuScreens};
use amm_core::structs::mesh::{GamePicture, MeshBuffers};
use amm_core::structs::registry::{ModIndex, ModMask};
use amm_core::structs::render::{RenderSize, RenderSizeState};
use amm_core::structs::settings::HclDocument;
use amm_core::structs::snapshot::LayerEntry;
use amm_hub::services::HubService;
use amm_store::logging::ModLogRouter;
use amm_store::services::{ConfigFile, IoQueue, IoThread};
use amm_store::structs::ReadOutcome;
use amm_ui::model::{PanelAction, PanelModel};
use amm_ui::runtime::PanelRuntime;
use amml_hub::{HubGate, InstanceId};
use amml_hub_protocol::{ControlSpec, RouteSpec, ToolSpec};
use amml_ui::font::FontSource;

use super::{
    ClientSlot, FrameCompositor, FrameJob, FrameStart, HolderBook, HostShared, HubCallbackEntry, HubCallbacks,
    HubFlight, HubInvoker, LogBridge, TableGate, UiEventBuffer,
};
use crate::types::{AmmHostFrame, AmmHostFrameInput, AmmHostRoute, GameWindow};

/// Everything the manager DLL runs: the manager service, the config writer thread, the panel, the compositor, one
/// client slot per mod slot and the gate of the registry tables. Every method runs under the host lock. The state
/// other threads read without the lock is published to `HostShared` after each call. Bounds: the slots, the panel
/// event buffer and the poll buffer are fixed at creation from the manager config.
pub struct HostRuntime {
    manager: ManagerService,
    checker: DescriptorChecker,
    io: Option<IoThread>,
    panel: PanelRuntime,
    // the panel's copy and paste; its thread starts on the first request
    clipboard: ClipboardWorker,
    compositor: Option<FrameCompositor>,
    // the texture grant of each mod slot that registered while a Present held the compositor, given at `end_frame`
    pending_grants: [Option<TextureGrant>; ModMask::CAPACITY],
    slots: Vec<ClientSlot>,
    // the config folder each live mod registered with, one entry per slot
    mod_dirs: Vec<Option<PathBuf>>,
    manager_dir: PathBuf,
    // the AMML mods folder that holds the manager; a mod's config folder must be inside it
    mods_root: Option<PathBuf>,
    gate: Arc<TableGate>,
    // the tools and routes of the open hub modules, and the handlers they registered
    hub_catalog: HubCatalog,
    hub_callbacks: HubCallbacks,
    // the hub calls running now; the stop waits for them
    hub_flight: Arc<HubFlight>,
    // the node that serves the hub catalog over MCP; None until `start_hub`
    hub: Option<HubService>,
    shared: Arc<HostShared>,
    holders: Arc<HolderBook>,
    logs: &'static LogBridge,
    panel_events: UiEventBuffer,
    panel_actions: Vec<PanelAction>,
    poll_buffer: Vec<ModEvent>,
    manager_version: String,
    now_ms: u64,
    // the size of the last size message; a message with the same size again is a resend
    last_size_message: Option<RenderSize>,
    pointer: (f32, f32),
    // the back buffer size of the last Present, 0 x 0 before the first
    back_buffer: GamePicture,
    modifiers: u8,
    last_telemetry_ms: u64,
    // toggle key presses logged so far
    toggle_seen: u8,
}

impl HostRuntime {
    const ESCAPE: u32 = 0x1B;
    const TOGGLE_SEEN_LIMIT: u8 = 20;
    const CONFIG_FILE: &'static str = "config.hcl";
    const IO_FLUSH: Duration = Duration::from_secs(2);
    const HUB_DRAIN: Duration = Duration::from_secs(2);
    const HUB_STOP: Duration = Duration::from_millis(500);
    const POLL_CHUNK: usize = 64;
    const MS_PER_SEC: u64 = 1000;

    /// Reads the manager config from `config_dir`, the manager's own config folder
    /// (`<mods>/@<namespace>/<name>/config`), starts logging and the config writer, and builds the panel. It opens the manager's log slot, which shutdown closes, and starts threads, so
    /// it must not run under the OS loader lock.
    pub fn new(config_dir: PathBuf, game_dir: PathBuf, manager_version: String) -> Result<HostRuntime, ManagerError> {
        let (config, config_file, config_fault) = Self::read_config(&config_dir);
        let manager_level = config.log_level_for(LogBridge::MANAGER_ID);
        let logs = LogBridge::process(&game_dir, config.log_sessions_kept);
        logs.open(ModLogRouter::MANAGER_SLOT, LogBridge::MANAGER_NAMESPACE, LogBridge::MANAGER_NAME, manager_level);
        if let Some(fault) = config_fault {
            curia::warn!("manager config not read, defaults used", { error: fault });
        }
        let budgets = config.budgets.clone();
        let io = IoThread::new(IoQueue::new(budgets.io_queue)).map_err(|error| {
            curia::error!("config writer did not start", { error: error.to_string() });
            logs.close(ModLogRouter::MANAGER_SLOT);
            ManagerError::from(error)
        })?;
        let slot_count = budgets.max_mods.min(ModMask::CAPACITY);
        let manager = ManagerService::new(config, config_file);
        let holders = Arc::new(HolderBook::empty());
        let shared =
            Arc::new(HostShared::new(manager.snapshot_source(), Arc::clone(&holders), manager.control_versions()));
        curia::info!("mod manager started", { version: manager_version.as_str(), slots: slot_count });
        Ok(Self {
            checker: DescriptorChecker::new(budgets.max_keybinds, budgets.max_fields),
            io: Some(io),
            panel: PanelRuntime::new(FontSource::Embedded, manager.locale(), GameWindow::pick_image),
            clipboard: ClipboardWorker::new(ClipboardBackend::Windows),
            compositor: Some(FrameCompositor::new(&budgets)),
            pending_grants: [None; ModMask::CAPACITY],
            slots: (0..slot_count).map(|_| ClientSlot::new(budgets.event_queue)).collect(),
            mod_dirs: vec![None; slot_count],
            mods_root: PathRules::mods_root(&config_dir).map(Path::to_path_buf),
            manager_dir: config_dir,
            gate: Arc::new(TableGate::new()),
            hub_catalog: HubCatalog::new(&budgets),
            hub_callbacks: HubCallbacks::new(
                budgets.hub_mods * (budgets.hub_tools_per_mod + budgets.hub_routes_per_mod),
            ),
            hub_flight: HubFlight::new_shared(budgets.hub_calls_in_flight),
            hub: None,
            shared,
            holders,
            logs,
            panel_events: UiEventBuffer::new(budgets.event_queue),
            panel_actions: Vec::new(),
            poll_buffer: vec![ModEvent::Enabled; Self::POLL_CHUNK],
            manager_version,
            now_ms: 0,
            last_size_message: None,
            pointer: (0.0, 0.0),
            back_buffer: GamePicture::new(0, 0),
            modifiers: 0,
            last_telemetry_ms: 0,
            toggle_seen: 0,
            manager,
        })
    }

    pub fn shared(&self) -> &Arc<HostShared> {
        &self.shared
    }

    /// The gate of the registry tables this host serves.
    pub fn table_gate(&self) -> &Arc<TableGate> {
        &self.gate
    }

    /// Closes the registry tables: from now on every table function answers `Disabled` (or 0, or nothing, for one
    /// that gives no status) without reaching the host. The host itself keeps running until it is shut down.
    pub fn disable_tables(&self) {
        if !self.gate.is_closed() {
            curia::info!("manager tables disabled");
        }
        self.gate.close();
    }

    /// Opens `module` in the hub catalog.
    pub fn hub_open(&mut self, module: &str) -> Result<OwnerId, AmmStatus> {
        self.hub_catalog.open(module).map_err(|error| AmmStatus::from(&error))
    }

    /// Registers a tool of `owner`. The registration keeps one reference on the handler's data: `entry.retain` runs
    /// once, and `hub_close` hands the entry back for its `release`.
    pub fn hub_register_tool(
        &mut self,
        owner: OwnerId,
        spec: ToolSpec,
        entry: HubCallbackEntry,
    ) -> Result<(), AmmStatus> {
        let id = self.hub_catalog.add_tool(owner, spec).map_err(|error| AmmStatus::from(&error))?;
        self.hub_keep(id, entry)
    }

    /// Registers a route of `owner`, as `hub_register_tool` does a tool.
    pub fn hub_register_route(
        &mut self,
        owner: OwnerId,
        spec: RouteSpec,
        entry: HubCallbackEntry,
    ) -> Result<(), AmmStatus> {
        let id = self.hub_catalog.add_route(owner, spec).map_err(|error| AmmStatus::from(&error))?;
        self.hub_keep(id, entry)
    }

    /// Removes `owner` and its entries from the catalog, then gives back the handlers of those entries. The caller
    /// calls each `release` once, outside the host lock. An owner that is not open gives none.
    pub fn hub_close(&mut self, owner: OwnerId) -> Vec<HubCallbackEntry> {
        let ids = self.hub_catalog.close(owner);
        self.hub_callbacks.take_all(&ids)
    }

    /// Starts the hub node of this process on the port of the manager config. The instance is named by the folder of
    /// `instance_dir`, or by the process id when there is none. A node that cannot start is logged and the host runs
    /// without a hub. A node that runs is kept.
    pub fn start_hub(&mut self, instance_dir: Option<&Path>) {
        if self.hub.is_some() {
            return;
        }
        let id = InstanceId::from_instance_dir(instance_dir, std::process::id());
        let (gate, controls) = (HubGate::windows_shared(), HubGate::controls_shared());
        match HubService::new(id, HubInvoker::new_shared(), gate, controls) {
            Ok(mut service) => {
                service.follow(self.manager.config().hub.port);
                self.hub = Some(service);
            }
            Err(error) => curia::warn!("hub did not start", { error: error.to_string() }),
        }
    }

    /// Names the running game instance after the folder of `instance_dir`; the start and pause screens show it.
    pub fn set_instance_dir(&mut self, instance_dir: Option<&Path>) {
        self.manager.set_instance_dir(instance_dir);
    }

    /// The role of the hub node now, or `None` while none runs.
    pub fn hub_role(&self) -> Option<amml_hub::HubRole> {
        self.hub.as_ref().map(HubService::role)
    }

    pub fn hub_catalog(&self) -> &HubCatalog {
        &self.hub_catalog
    }

    pub fn hub_callbacks(&self) -> &HubCallbacks {
        &self.hub_callbacks
    }

    pub fn hub_flight(&self) -> &Arc<HubFlight> {
        &self.hub_flight
    }

    fn hub_keep(&mut self, id: CallbackId, entry: HubCallbackEntry) -> Result<(), AmmStatus> {
        self.hub_callbacks.insert(id, entry).map_err(|error| AmmStatus::from(&error))?;
        // SAFETY: the mod gave `retain` and `user_data` as a pair that stays valid until `release` runs
        unsafe { (entry.retain)(entry.user_data as *const std::ffi::c_void) };
        Ok(())
    }

    pub fn manager(&self) -> &ManagerService {
        &self.manager
    }

    pub fn manager_mut(&mut self) -> &mut ManagerService {
        &mut self.manager
    }

    pub fn pointer(&self) -> (f32, f32) {
        self.pointer
    }

    /// Registers a mod from its descriptor bytes, with no callbacks. Its config file, the descriptor's `config_path`
    /// in the mod's own `config_dir`, is read, checked, and written back at once when the check changed it.
    /// `config_dir` must be an absolute local path with no `..` part, not a network, device or verbatim path, inside
    /// the AMML mods folder that holds the manager, not the manager's own config folder or a folder inside it, and
    /// not the folder of another live mod, else `InvalidArgument`.
    pub fn register(&mut self, descriptor: &[u8], config_dir: &Path) -> Result<AmmHandle, AmmStatus> {
        let mod_dir = self.checked_config_dir(config_dir)?;
        let text = std::str::from_utf8(descriptor).map_err(|_| AmmStatus::InvalidDescriptor)?;
        let parsed = self.checker.parse(text).map_err(|error| {
            curia::warn!("mod descriptor refused", { error: error.to_string() });
            AmmStatus::from(&error)
        })?;
        let registered = match Self::read_document(&mod_dir.join(&parsed.config_path)) {
            ReadOutcome::Parsed(document) => self.manager.register(text, Some(document), &mod_dir),
            ReadOutcome::Missing | ReadOutcome::Invalid => self.manager.register(text, None, &mod_dir),
            ReadOutcome::Unreadable => self.manager.register_unwritten(text, &mod_dir),
        };
        let (index, checked) = registered.map_err(|error| {
            curia::warn!("mod registration refused", { mod_id: parsed.id().as_str(), error: error.to_string() });
            AmmStatus::from(&error)
        })?;
        if checked.changed() {
            self.flush_writes(self.now_ms);
        }
        let Some(slot) = self.slots.get_mut(usize::from(index.0)) else {
            self.manager.unregister(index);
            return Err(AmmStatus::TooManyMods);
        };
        let generation = slot.occupy();
        if let Some(grant) = self.manager.texture_grant(index) {
            match self.compositor.as_mut() {
                Some(compositor) => compositor.grant_textures(index.0, grant),
                // a Present holds the compositor while its frame callbacks run; `end_frame` gives the grant
                None => {
                    if let Some(pending) = self.pending_grants.get_mut(usize::from(index.0)) {
                        *pending = Some(grant);
                    }
                }
            }
        }
        self.keep_packaged_icon(index, &mod_dir, parsed.id().as_str());
        if let Some(dir) = self.mod_dirs.get_mut(usize::from(index.0)) {
            *dir = Some(mod_dir);
        }
        let handle = AmmHandle { slot: u16::from(index.0), generation };
        self.shared.set_generation(handle.slot, Some(generation));
        let id = parsed.id();
        self.logs.open(index.0, &parsed.namespace, &parsed.name, self.manager.config().log_level_for(&id));
        curia::info!("mod registered", { mod_id: id.as_str(), slot: index.0 });
        for keybind in ControlBook::unusable(&parsed) {
            curia::warn!("keybind gets no control button: its name is not 1 to 32 of a-z, 0-9 and _", {
                mod_id: id.as_str(),
                keybind: keybind.action.as_str()
            });
        }
        Ok(handle)
    }

    /// Sets the frame and `textures_lost` callbacks of `handle`, replacing the ones it had.
    pub fn set_callbacks(&mut self, handle: AmmHandle, callbacks: AmmCallbacks) -> Result<(), AmmStatus> {
        let index = self.index(handle)?;
        let slot = self.slots.get_mut(usize::from(index.0)).ok_or(AmmStatus::UnknownHandle)?;
        slot.set_callbacks(callbacks);
        Ok(())
    }

    /// Removes a mod: its leases, cursor request, layer, log file and textures.
    pub fn unregister(&mut self, handle: AmmHandle) -> Result<(), AmmStatus> {
        let index = self.index(handle)?;
        self.shared.set_generation(handle.slot, None);
        self.manager.unregister(index);
        if let Some(slot) = self.slots.get_mut(usize::from(index.0)) {
            slot.vacate();
        }
        if let Some(dir) = self.mod_dirs.get_mut(usize::from(index.0)) {
            *dir = None;
        }
        self.logs.close(index.0);
        if let Some(compositor) = self.compositor.as_mut() {
            compositor.free_owner(index.0);
            self.manager.telemetry().record_retained_bytes(index, compositor.retained_bytes(index.0));
        }
        self.shared.mark_freed(handle.slot);
        Ok(())
    }

    /// The mod's checked config text, kept in its slot until the next call.
    pub fn config_document(&mut self, handle: AmmHandle) -> Result<(*const u8, usize), AmmStatus> {
        let index = self.index(handle)?;
        let text = self.manager.document(index).map(HclDocument::text).unwrap_or_default();
        let slot = self.slots.get_mut(usize::from(index.0)).ok_or(AmmStatus::UnknownHandle)?;
        let kept = slot.set_document(text);
        Ok((kept.as_ptr(), kept.len()))
    }

    pub fn acquire(&mut self, handle: AmmHandle, cap: Capability) -> Result<AcquireOutcome, AmmStatus> {
        let index = self.index(handle)?;
        self.manager.acquire(index, cap, self.now_ms).map_err(|error| AmmStatus::from(&error))
    }

    /// The mod of `handle` holds (`held`) or no longer holds the loader's game input lease.
    pub fn set_input_lease(&mut self, handle: AmmHandle, held: bool) -> Result<(), AmmStatus> {
        let index = self.index(handle)?;
        self.manager.set_input_lease(index, held);
        Ok(())
    }

    pub fn held_by_other(&self, handle: AmmHandle, cap: Capability) -> Result<bool, AmmStatus> {
        let index = self.index(handle)?;
        Ok(self.manager.held_by_other(index, cap))
    }

    /// The game picture `handle` may draw: the back buffer size of the last Present. `NotPermitted` while the mod
    /// does not hold `Overlay`.
    pub fn game_picture(&self, handle: AmmHandle) -> Result<GamePicture, AmmStatus> {
        let index = self.index(handle)?;
        if !self.manager.arbiter().holds(index, Capability::Overlay) {
            return Err(AmmStatus::NotPermitted);
        }
        Ok(self.back_buffer)
    }

    /// Sets or clears where `handle` draws the game picture.
    pub fn set_game_viewport(&mut self, handle: AmmHandle, viewport: Option<GameViewport>) -> Result<(), AmmStatus> {
        let index = self.index(handle)?;
        self.manager.set_game_viewport(index, viewport);
        Ok(())
    }

    /// Where the game's mouse feed must put the real cursor at back-buffer `point`, for a window with the `client`
    /// size, or `None` to leave the game's own point. See `RenderSizeBook::game_point`.
    pub fn game_point(&self, point: (f32, f32), client: RenderSize) -> Option<(f32, f32)> {
        let back_buffer = RenderSize::new(self.back_buffer.width, self.back_buffer.height);
        let size = (back_buffer.width as f32, back_buffer.height as f32);
        let mapped = self.manager.game_viewport_at(point).and_then(|viewport| viewport.map(point, size));
        self.manager.render_size().game_point(point, mapped, back_buffer, client)
    }

    /// The manager stops: the size message that gives the game its `client` size back, if one is due.
    pub fn render_size_shutdown(&mut self, client: RenderSize) -> Option<RenderSize> {
        let message = self.manager.render_size_shutdown(client);
        if let Some(size) = message {
            curia::info!("render size given back at shutdown", { width: size.width, height: size.height });
        }
        message
    }

    /// The manager starts again on a host that stayed alive: the render size book forces sizes again.
    pub fn render_size_open(&mut self) {
        self.manager.render_size_open();
    }

    /// Forces the render size of `handle`, or ends it with `None`. See `ManagerService::set_render_size`.
    pub fn set_render_size(&mut self, handle: AmmHandle, size: Option<RenderSize>) -> Result<(), AmmStatus> {
        let index = self.index(handle)?;
        self.manager.set_render_size(index, size).map_err(|error| AmmStatus::from(&error))
    }

    /// The forced size of `handle` and the back buffer of the last Present.
    pub fn render_size_state(&self, handle: AmmHandle) -> Result<RenderSizeState, AmmStatus> {
        let index = self.index(handle)?;
        let (actual, format) = self.shared.back_buffer();
        self.manager.render_size_state(index, actual, format).map_err(|error| AmmStatus::from(&error))
    }

    pub fn texture_budget(&self, handle: AmmHandle) -> Result<TextureGrant, AmmStatus> {
        let index = self.index(handle)?;
        self.manager.texture_grant(index).ok_or(AmmStatus::UnknownHandle)
    }

    pub fn release(&mut self, handle: AmmHandle, cap: Capability) -> Result<(), AmmStatus> {
        let index = self.index(handle)?;
        self.manager.release(index, cap);
        Ok(())
    }

    /// Moves up to `capacity` queued events of the mod, oldest first, to `write(position, event)`.
    pub fn poll_events(
        &mut self,
        handle: AmmHandle,
        capacity: usize,
        mut write: impl FnMut(usize, AmmEvent),
    ) -> Result<usize, AmmStatus> {
        let index = self.index(handle)?;
        let mut written = 0;
        while written < capacity {
            let wanted = (capacity - written).min(self.poll_buffer.len());
            let got = self.manager.poll_events(index, &mut self.poll_buffer[..wanted]);
            // The manager queues only events with an ABI kind; one without is skipped, not written as a gap
            for event in self.poll_buffer[..got].iter().filter_map(|event| AmmEvent::try_from(*event).ok()) {
                write(written, event);
                written += 1;
            }
            if got < wanted {
                break;
            }
        }
        Ok(written)
    }

    /// Whether the manager panel is open.
    pub fn panel_open(&self) -> bool {
        self.manager.snapshot().panel_open
    }

    /// Where the last frame drew the panel's close button, `[min_x, min_y, max_x, max_y]` in back-buffer pixels;
    /// `None` while the panel is closed or before its first frame.
    pub fn panel_close_rect(&self) -> Option<[f32; 4]> {
        if !self.panel_open() {
            return None;
        }
        self.panel.close_button_rect()
    }

    /// Where the last frame drew the panel's search field, as `panel_close_rect` gives the close button; `None` also
    /// on a page with no search.
    pub fn panel_search_rect(&self) -> Option<[f32; 4]> {
        if !self.panel_open() {
            return None;
        }
        self.panel.search_field_rect()
    }

    /// The chord keybind `action` of `handle` uses now, as text. `None` for an action past its descriptor's list.
    pub fn chord_text(&self, handle: AmmHandle, action: u16) -> Result<Option<String>, AmmStatus> {
        let index = self.index(handle)?;
        Ok(self.manager.keybind_chord(index, action).map(ChordText::format))
    }

    /// Whether keybind `action` of `handle` is held down.
    pub fn bind_down(&self, handle: AmmHandle, action: u16) -> Result<bool, AmmStatus> {
        let index = self.index(handle)?;
        Ok(self.manager.keybind_down(index, action))
    }

    pub fn set_setting(&mut self, handle: AmmHandle, path: &str, value_hcl: &str) -> Result<(), AmmStatus> {
        let index = self.index(handle)?;
        self.manager.set_setting(index, path, value_hcl, self.now_ms).map_err(|error| AmmStatus::from(&error))
    }

    pub fn register_menu_entry(
        &mut self,
        handle: AmmHandle,
        label: &str,
        mark: &str,
        screens: MenuScreens,
    ) -> Result<u16, AmmStatus> {
        let index = self.index(handle)?;
        let id =
            self.manager.register_menu_entry(index, label, mark, screens).map_err(|error| AmmStatus::from(&error))?;
        Ok(id.0)
    }

    /// Sets the detail line and the badge of entry `id` of the mod with `handle`.
    pub fn update_menu_entry(
        &mut self,
        handle: AmmHandle,
        id: u16,
        detail: &str,
        badge: Option<MenuBadge>,
    ) -> Result<(), AmmStatus> {
        let index = self.index(handle)?;
        self.manager.update_menu_entry(index, MenuEntryId(id), detail, badge).map_err(|error| AmmStatus::from(&error))
    }

    /// The language code, read by the mod with `handle`. That mod now gets `LocaleChanged`.
    pub fn read_locale(&mut self, handle: AmmHandle) -> Result<String, AmmStatus> {
        let index = self.index(handle)?;
        Ok(self.manager.read_locale(index))
    }

    /// The person picked another language in the panel.
    pub fn set_locale(&mut self, code: &str) {
        self.manager.set_locale(code);
        self.panel.set_locale(code);
    }

    /// Sets or clears the icon of a mod: the decoded `icon` for the panel and its PNG file `png` for the hub. A handle
    /// that names no live registration is `UnknownHandle`.
    pub fn set_icon(&mut self, handle: AmmHandle, icon: Option<ModIcon>, png: &[u8]) -> Result<(), AmmStatus> {
        let index = self.index(handle)?;
        let file = icon.is_some().then_some(png);
        self.manager.set_icon(index, icon).map_err(|error| AmmStatus::from(&error))?;
        self.manager.set_icon_file(index, file).map_err(|error| AmmStatus::from(&error))
    }

    /// Publishes a control of the mod with `handle` and gives its number.
    pub fn publish_control(&mut self, handle: AmmHandle, spec: ControlSpec) -> Result<u16, AmmStatus> {
        let index = self.index(handle)?;
        self.manager.publish_control(index, spec).map_err(|error| AmmStatus::from(&error))
    }

    /// Sets the state of control `number` of the mod with `handle`. The same state again allocates nothing.
    pub fn set_control_state(&mut self, handle: AmmHandle, number: u16, value: ControlValue) -> Result<(), AmmStatus> {
        let index = self.index(handle)?;
        self.manager.set_control_state(index, number, value).map(|_| ()).map_err(|error| AmmStatus::from(&error))
    }

    pub fn set_cursor_mode(&mut self, handle: AmmHandle, on: bool) -> Result<(), AmmStatus> {
        let index = self.index(handle)?;
        self.manager.set_cursor_mode(index, on).map_err(|error| AmmStatus::from(&error))
    }

    /// Places one input event: the manager decides, the panel toggles, and the event is kept for the next egui
    /// pass of the panel or of each mod it reaches.
    pub fn route(&mut self, ev: InputEvent, now_ms: u64) -> AmmHostRoute {
        self.now_ms = now_ms.max(self.now_ms);
        self.track(&ev);
        let decision = self.manager.route(&ev, self.now_ms);
        self.note_toggle_key(&ev, &decision);
        if decision.toggle_panel {
            self.toggle_panel();
        }
        self.keep_ui_event(&ev, &decision);
        AmmHostRoute { consume: decision.consume_from_game }
    }

    /// Starts one Present under the host lock: takes the size message for the game, then the compositor, which
    /// takes the frame callbacks of the drawn layers out (`FrameCompositor::begin`). The caller runs them without the
    /// lock (`FrameCompositor::run_callbacks`) and gives the compositor back to `end_frame`. `None` when a compose
    /// already holds the compositor.
    pub fn begin_frame(&mut self, input: &AmmHostFrameInput) -> FrameStart {
        self.route_pending();
        self.now_ms = input.now_ms.max(self.now_ms);
        self.back_buffer = GamePicture::new(input.width, input.height);
        if self.shared.take_window_changed() {
            self.manager.render_size_window_changed();
        }
        let client = RenderSize::new(input.client_width, input.client_height);
        let message = self.manager.render_size_frame(client, self.now_ms);
        if let Some(size) = message {
            if self.last_size_message.replace(size) == Some(size) {
                // the keep-alive resend, once per second while a size is forced
                curia::debug!("render size message", { width: size.width, height: size.height });
            } else {
                curia::info!("render size message", { width: size.width, height: size.height });
            }
        }
        let Some(mut compositor) = self.compositor.take() else {
            return FrameStart { compositor: None, message, callbacks: false };
        };
        let begun = PanicGuard::run(
            || compositor.begin(self, input),
            |_| curia::error!("frame compose panicked, nothing drawn this frame"),
        );
        FrameStart { callbacks: begun.unwrap_or(false), compositor: Some(compositor), message }
    }

    /// Ends the Present `begin_frame` started, under the host lock: the compositor records what the callbacks gave
    /// back and builds the layers, and is kept for the next Present.
    pub fn end_frame(&mut self, start: FrameStart, input: &AmmHostFrameInput) -> AmmHostFrame {
        let FrameStart { compositor, message, .. } = start;
        let Some(mut compositor) = compositor else {
            return AmmHostFrame::empty().with_size_message(message);
        };
        for (slot, pending) in self.pending_grants.iter_mut().enumerate() {
            if let (Some(grant), Ok(owner)) = (pending.take(), u8::try_from(slot)) {
                compositor.grant_textures(owner, grant);
            }
        }
        let composed = PanicGuard::run(
            || compositor.end(self, input),
            |_| curia::error!("frame compose panicked, nothing drawn this frame"),
        );
        self.compositor = Some(compositor);
        composed.unwrap_or_else(AmmHostFrame::empty).with_size_message(message)
    }

    /// Composes one Present in one call, frame callbacks included, under the host lock.
    pub fn frame(&mut self, input: &AmmHostFrameInput) -> AmmHostFrame {
        let mut start = self.begin_frame(input);
        if start.callbacks
            && let Some(compositor) = start.compositor.as_mut()
        {
            let _ = PanicGuard::run(
                // SAFETY: the host lock is held for the whole call, so no `unregister` or `set_callbacks` returns
                || unsafe { compositor.run_callbacks(input) },
                |_| curia::error!("frame callbacks panicked, the frame ends with what it has"),
            );
        }
        self.end_frame(start, input)
    }

    /// Moves the frame callback of the layer `entry` of the mod in `index` into `job`, with the events routed to
    /// that layer, its input flags and whether it may draw the game picture. False, with the job untouched, when the
    /// mod has no frame callback.
    pub fn take_frame_job(
        &mut self,
        index: ModIndex,
        entry: LayerEntry,
        (flags, picture): (u8, bool),
        job: &mut FrameJob,
    ) -> bool {
        let Some(slot) = self.slots.get_mut(usize::from(index.0)) else {
            return false;
        };
        let Some(callbacks) = slot.frame_callbacks() else {
            return false;
        };
        job.prepare(entry, callbacks, flags, picture);
        slot.take_events(entry.kind, job.events_mut());
        true
    }

    /// Routes the pointer move that passed without the host lock (`HostCell::route`), if one waits, so the
    /// tracked pointer and the layers' events are as if it had been routed when it came.
    pub fn route_pending(&mut self) {
        if let Some((x, y)) = self.shared.take_pending_pointer() {
            self.route(InputEvent::PointerMove { x, y }, self.now_ms);
        }
    }

    /// Drops the routed events of every slot.
    pub fn clear_ui_events(&mut self) {
        for slot in self.slots.iter_mut() {
            slot.clear_events();
        }
    }

    /// Runs the panel, toast and menu button pass into `out`, records where it drew the menu button, and copies
    /// the actions it returns into `actions`. The panel's copy and paste go through the clipboard worker: a Ctrl+V
    /// asks for the clipboard text, and a later pass gets it.
    pub fn run_panel(&mut self, input: &AmmHostFrameInput, out: &mut MeshBuffers, actions: &mut Vec<PanelAction>) {
        if let Some(text) = self.clipboard.take_paste(LayerKind::Overlay) {
            self.panel.paste(text);
        }
        let model = PanelModel::new(&self.manager, &self.manager_version, input.now_ms);
        let data = FrameInputData {
            width: input.width,
            height: input.height,
            pixels_per_point: input.pixels_per_point,
            time_secs: input.time_secs,
            events: self.panel_events.as_slice(),
            allowed_layers: FrameInputData::LAYER_OVERLAY,
            input_flags: FrameInputData::ALLOW_POINTER
                | FrameInputData::ALLOW_KEYBOARD
                | FrameInputData::ALLOW_NAV_KEYS,
        };
        actions.clear();
        actions.extend_from_slice(self.panel.run(&data, &model, out));
        if self.panel.take_paste_request() {
            self.clipboard.request_paste(LayerKind::Overlay);
        }
        if let Some(text) = self.panel.take_copied() {
            self.clipboard.copy(text);
        }
        self.manager.place_menu_button(self.panel.menu_button_rect());
        self.panel_events.clear();
    }

    /// Applies panel actions in order.
    pub fn apply_panel_actions(&mut self, actions: &[PanelAction]) {
        for action in actions {
            self.apply_panel_action(action);
        }
    }

    /// True while a toast is on screen at `now_ms`.
    pub fn toast_visible(&self, now_ms: u64) -> bool {
        self.manager.toasts().visible(now_ms, PanelModel::TOAST_TTL_MS).next().is_some()
    }

    /// The device dropped every texture: each mod and the panel send theirs again.
    pub fn textures_lost(&mut self) {
        for slot in self.slots.iter() {
            slot.textures_lost();
        }
        self.panel.textures_lost();
        if let Some(compositor) = self.compositor.as_mut() {
            compositor.textures_lost();
        }
    }

    /// A world finished loading (`true`) or was left (`false`). A load sends `WorldReloadApply` to each mod with a saved
    /// `WorldReload` change.
    pub fn world(&mut self, loaded: bool) {
        if loaded {
            self.manager.world_loaded();
        }
    }

    /// Hands the due config writes to the writer and logs telemetry each interval when it is on.
    pub fn tick(&mut self, now_ms: u64) {
        self.now_ms = now_ms.max(self.now_ms);
        self.flush_writes(self.now_ms);
        let config = self.manager.config();
        let interval_ms = u64::from(config.telemetry_interval_secs) * Self::MS_PER_SEC;
        if config.telemetry && self.now_ms.saturating_sub(self.last_telemetry_ms) >= interval_ms {
            self.last_telemetry_ms = self.now_ms;
            curia::info!("telemetry", {
                report: self.manager.telemetry().report(),
                log_files_replaced: self.logs.replaced_sinks(),
            });
        }
    }

    /// Publishes what other threads read without the lock: the holder book when a holder changed, the end of the
    /// last toast, whether the menu button is placed, and the forced render size. It allocates only when a holder
    /// changed.
    pub fn publish_shared(&mut self) {
        let indices = Capability::ALL.map(|cap| self.holder_of(cap));
        if indices != self.holders.indices() {
            let manager = &self.manager;
            let book = HolderBook::new(Capability::ALL.map(|cap| {
                let index = Self::holder_in(manager, cap)?;
                let id = manager.registry().get(index)?.descriptor.id();
                Some((index, Box::from(id)))
            }));
            self.holders = Arc::new(book);
            self.shared.holders().store(Arc::clone(&self.holders));
        }
        let last = self.manager.toasts().visible(0, u64::MAX).map(|toast| toast.created_ms).max();
        self.shared.set_toast_until(last.map_or(0, |created| created.saturating_add(PanelModel::TOAST_TTL_MS)));
        self.shared.set_menu_button_placed(self.manager.menu_button_rect().is_some());
        self.shared.set_forced_size(self.manager.render_size().forced());
        self.shared.set_render_size_busy(self.manager.render_size().busy());
    }

    /// Closes the tables, waits within a bound for the running hub calls, and releases the handlers still registered.
    /// Then it writes what is pending within a bounded time and closes every log file this host opened. The host
    /// lock is not held.
    pub fn shutdown(mut self) {
        self.disable_tables();
        if !self.hub_flight.wait_idle(Self::HUB_DRAIN) {
            curia::warn!("hub calls still running at stop", { running: self.hub_flight.running() });
        }
        if let Some(hub) = self.hub.take() {
            hub.shutdown(Self::HUB_STOP);
        }
        let released = self.hub_callbacks.release_all();
        if released > 0 {
            curia::info!("hub handlers released at stop", { released: released });
        }
        self.flush_writes(u64::MAX);
        if let Some(io) = self.io.take() {
            io.shutdown(Self::IO_FLUSH);
        }
        for (slot, client) in self.slots.iter().enumerate() {
            if client.is_live()
                && let Ok(slot) = u8::try_from(slot)
            {
                self.shared.set_generation(u16::from(slot), None);
                self.logs.close(slot);
            }
        }
        curia::info!("mod manager stopped");
        self.logs.close(ModLogRouter::MANAGER_SLOT);
    }

    // Read once, at registration: a tick reads no file.
    fn keep_packaged_icon(&mut self, index: ModIndex, config_dir: &Path, mod_id: &str) {
        let Some(path) = self.mods_root.as_deref().and_then(|root| PackagedIcon::path(config_dir, root)) else {
            return;
        };
        let kept = match PackagedIcon::read(&path) {
            Ok(Some(png)) => self.manager.set_packaged_icon(index, &png).map_err(|error| error.to_string()),
            Ok(None) => Ok(()),
            Err(error) => Err(error.to_string()),
        };
        if let Err(error) = kept {
            curia::warn!("packaged mod icon left out", { mod_id: mod_id, error: error });
        }
    }

    fn checked_config_dir(&self, config_dir: &Path) -> Result<PathBuf, AmmStatus> {
        let reason = PathRules::fault(config_dir).or_else(|| {
            let key = Self::path_key(config_dir);
            let root = self.mods_root.as_deref().map(Self::path_key);
            if root.is_none_or(|root| key.len() <= root.len() || !key.starts_with(&root)) {
                return Some("it is not inside the AMML mods folder that holds the manager");
            }
            if key.starts_with(&Self::path_key(&self.manager_dir)) {
                return Some("it is the manager's own config folder or inside it");
            }
            let taken = self.mod_dirs.iter().flatten().any(|dir| Self::path_key(dir) == key);
            taken.then_some("another live mod uses it")
        });
        if let Some(reason) = reason {
            curia::warn!("mod config folder refused", { config_dir: config_dir.display().to_string(), reason: reason });
            return Err(AmmStatus::InvalidArgument);
        }
        Ok(config_dir.to_path_buf())
    }

    // The parts of a path as compared here: separators and case do not count, as on Windows.
    fn path_key(path: &Path) -> Vec<String> {
        path.components()
            .filter(|part| *part != Component::CurDir)
            .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
            .collect()
    }

    fn index(&self, handle: AmmHandle) -> Result<ModIndex, AmmStatus> {
        let slot = self.slots.get(usize::from(handle.slot)).filter(|slot| slot.matches(handle));
        let index = u8::try_from(handle.slot).map_err(|_| AmmStatus::UnknownHandle)?;
        slot.map(|_| ModIndex(index)).ok_or(AmmStatus::UnknownHandle)
    }

    fn holder_of(&self, cap: Capability) -> Option<ModIndex> {
        Self::holder_in(&self.manager, cap)
    }

    fn holder_in(manager: &ManagerService, cap: Capability) -> Option<ModIndex> {
        let arbiter = manager.arbiter();
        arbiter.exclusive_holder(cap).or_else(|| arbiter.most_recent(cap).next())
    }

    // Saves the drafts whose window has passed and hands the due writes to the writer. A write the writer has no
    // room for goes back to the manager, which shows the save-failed toast and tries it again later.
    fn flush_writes(&mut self, now_ms: u64) {
        let Some(io) = self.io.as_ref() else {
            return;
        };
        let mut refused = Vec::new();
        for write in self.manager.due_writes(now_ms) {
            if io.free_slots() == 0 {
                refused.push(write);
                continue;
            }
            let path = write.path.display().to_string();
            if let Err(error) = io.submit(write) {
                curia::warn!("config write not queued", { path: path, error: error.to_string() });
            }
        }
        let now_ms = self.now_ms;
        for write in refused {
            self.manager.write_refused(write, now_ms);
        }
    }

    // Logs the first few key events (down and up, repeats included) of the toggle key with the modifiers seen and whether the chord matched.
    fn note_toggle_key(&mut self, ev: &InputEvent, decision: &RouteDecision) {
        let InputEvent::Key { vk, down, repeat, mods } = *ev else {
            return;
        };
        if vk != self.manager.config().toggle_chord.key || self.toggle_seen >= Self::TOGGLE_SEEN_LIMIT {
            return;
        }
        self.toggle_seen += 1;
        curia::debug!("toggle key seen", {
            vk: vk,
            down: down,
            repeat: repeat,
            ctrl: mods.ctrl,
            shift: mods.shift,
            alt: mods.alt,
            toggle_matched: decision.toggle_panel,
        });
    }

    // The toggle chord opens the panel at once. Closing goes through the controller, which drops a waiting rebind.
    fn toggle_panel(&mut self) {
        self.apply_toggle();
        curia::info!("panel toggled", { open: self.manager.snapshot().panel_open });
    }

    fn apply_toggle(&mut self) {
        if !self.manager.snapshot().panel_open {
            self.manager.set_panel_open(true);
            return;
        }
        let controller = self.panel.controller_mut();
        let mut actions = std::mem::take(&mut self.panel_actions);
        actions.clear();
        actions.extend(controller.on_action(&PanelAction::Close));
        self.apply_panel_actions(&actions);
        self.panel_actions = actions;
    }

    fn apply_panel_action(&mut self, action: &PanelAction) {
        let result = match action {
            PanelAction::Open => {
                self.manager.set_panel_open(true);
                curia::info!("panel opened from the menu button");
                Ok(())
            }
            PanelAction::MenuEntry { owner, id } => {
                self.manager.menu_entry_clicked(*owner, *id);
                Ok(())
            }
            PanelAction::Close => {
                self.manager.set_panel_open(false);
                self.panel.controller_mut().reset();
                Ok(())
            }
            PanelAction::SetEnabled(index, enabled) => {
                self.manager.set_enabled(*index, *enabled);
                Ok(())
            }
            PanelAction::Edit { mod_index, path, value } => {
                self.manager.edit_draft(*mod_index, path, value.clone(), self.now_ms)
            }
            PanelAction::Rebind { mod_index, action, chord } => {
                self.rebind(*mod_index, *action, ChordText::format(*chord))
            }
            PanelAction::RebindToggle(chord) => {
                self.manager.set_toggle_chord(*chord);
                Ok(())
            }
            PanelAction::SetExclusive(key, resolution) => {
                self.manager.set_exclusive_resolution(key.clone(), resolution.clone());
                Ok(())
            }
            PanelAction::SetSuspension(key, resolution) => {
                self.manager.set_suspension_resolution(key.clone(), *resolution);
                Ok(())
            }
            PanelAction::SetLanguage(code) => {
                self.set_locale(code);
                Ok(())
            }
            // the panel's controller keeps a pick: it opens the file dialog and later gives an `Edit`
            PanelAction::Select(_) | PanelAction::SelectTab(_) | PanelAction::PickImage(_) => Ok(()),
        };
        if let Err(error) = result {
            curia::warn!("panel action refused", { error: error.to_string() });
        }
    }

    fn rebind(&mut self, index: ModIndex, action: u16, chord: String) -> Result<(), ManagerError> {
        let registered = self.manager.registry().get(index).ok_or(ManagerError::UnknownMod)?;
        let bind = registered.descriptor.keybinds.get(usize::from(action)).ok_or(ManagerError::UnknownMod)?;
        let path = bind.config_path.clone();
        self.manager.edit_draft(index, &path, hcl::Value::String(chord), self.now_ms)
    }

    fn track(&mut self, ev: &InputEvent) {
        match *ev {
            InputEvent::PointerMove { x, y } | InputEvent::PointerButton { x, y, .. } => self.pointer = (x, y),
            InputEvent::Key { mods, .. } => self.modifiers = Self::modifier_mask(mods),
            _ => {}
        }
    }

    // Keeps the event for the panel when the panel takes it, and for each drawn mod it reaches. Pointer moves and
    // focus loss reach every drawn mod while the panel does not take them, so egui knows where the pointer is
    // before the mod asks for it. While the menu button shows, every move and focus loss reaches the manager's
    // pass too, so the button's hover ends when the pointer leaves it.
    fn keep_ui_event(&mut self, ev: &InputEvent, decision: &RouteDecision) {
        let Some(ui) = self.ui_event(ev) else {
            return;
        };
        let panel_open = self.manager.snapshot().panel_open;
        let button = self.manager.menu_button_rect().is_some()
            && matches!(ev, InputEvent::PointerMove { .. } | InputEvent::FocusLost);
        // one press of Escape takes one step in the panel, so the repeats of a held Escape do not reach it
        let held_escape = matches!(*ev, InputEvent::Key { vk: Self::ESCAPE, repeat: true, .. });
        if (decision.to_panel && !held_escape) || button || (panel_open && *ev == InputEvent::FocusLost) {
            self.panel_events.push(ui);
        }
        let pointer = self.manager.pointer_layer();
        let snapshot = self.manager.snapshot();
        for entry in snapshot.layers.iter() {
            if self.layer_gets(entry, &ui, decision, pointer)
                && let Some(slot) = self.slots.get_mut(usize::from(entry.mod_index.0))
            {
                slot.events_mut(entry.kind).push(ui);
            }
        }
    }

    // True when the UI event goes to the layer `entry`. Pointer moves and focus loss reach every layer. A press and
    // a wheel step reach only the layer that owns the pointer, and a key down or a character only the mod's key
    // layer. A release reaches every layer of a mod it names: a release while the panel is open still names the
    // mods that got the press, so the egui of whichever layer got it lets go too.
    fn layer_gets(
        &self,
        entry: &LayerEntry,
        ui: &UiEvent,
        decision: &RouteDecision,
        pointer: Option<LayerEntry>,
    ) -> bool {
        let broadcast = matches!(ui.kind, UiEventKind::PointerMove | UiEventKind::FocusLost);
        if broadcast && !decision.to_panel {
            return true;
        }
        if !decision.raw_targets.contains(entry.mod_index) {
            return false;
        }
        match ui.kind {
            UiEventKind::PointerMove | UiEventKind::FocusLost => true,
            UiEventKind::PointerButton | UiEventKind::Key if !ui.down => true,
            UiEventKind::PointerButton | UiEventKind::Wheel => pointer == Some(*entry),
            _ => self.manager.key_layer(entry.mod_index) == Some(entry.kind),
        }
    }

    fn ui_event(&self, ev: &InputEvent) -> Option<UiEvent> {
        let (x, y) = self.pointer;
        let base =
            UiEvent { kind: UiEventKind::PointerMove, x, y, key: 0, modifiers: self.modifiers, down: false, ch: 0 };
        let event = match *ev {
            InputEvent::Key { vk, down, .. } => UiEvent { kind: UiEventKind::Key, key: vk, down, ..base },
            InputEvent::PointerMove { x, y } => UiEvent { x, y, ..base },
            InputEvent::PointerButton { button, down, x, y } => {
                UiEvent { kind: UiEventKind::PointerButton, key: u32::from(button), down, x, y, ..base }
            }
            InputEvent::Wheel { delta } => UiEvent { kind: UiEventKind::Wheel, x: 0.0, y: delta, ..base },
            InputEvent::Char(ch) => UiEvent { kind: UiEventKind::Char, ch, ..base },
            InputEvent::FocusLost => UiEvent { kind: UiEventKind::FocusLost, ..base },
            InputEvent::PointerDelta { .. } => return None,
        };
        Some(event)
    }

    fn modifier_mask(mods: Modifiers) -> u8 {
        let mut mask = 0;
        if mods.ctrl {
            mask |= UiEvent::MOD_CTRL;
        }
        if mods.shift {
            mask |= UiEvent::MOD_SHIFT;
        }
        if mods.alt {
            mask |= UiEvent::MOD_ALT;
        }
        mask
    }

    // The manager config, its file for later writes, and the reason it could not be read, if any. A missing file
    // gives the defaults silently and is created on the first change; a file that does not read is never written,
    // so a hand edit with a mistake is not lost.
    fn read_config(config_dir: &Path) -> (ManagerConfig, Option<(PathBuf, HclDocument)>, Option<String>) {
        let path = config_dir.join(Self::CONFIG_FILE);
        match fs::read_to_string(&path) {
            Ok(text) => match ManagerConfigFile::read(&text) {
                Ok((config, document)) => (config, Some((path, document)), None),
                Err(error) => (ManagerConfig::default(), None, Some(error)),
            },
            Err(error) if error.kind() == ErrorKind::NotFound => {
                (ManagerConfig::default(), Some((path, HclDocument::empty())), None)
            }
            Err(error) => (ManagerConfig::default(), None, Some(error.to_string())),
        }
    }

    // Reads the mod's config file and logs a file that is replaced by defaults.
    fn read_document(path: &Path) -> ReadOutcome {
        let outcome = ConfigFile::read(path);
        match outcome {
            ReadOutcome::Invalid => {
                curia::warn!("mod config is not valid HCL, kept as .invalid and replaced by defaults", {
                    path: path.display().to_string(),
                })
            }
            ReadOutcome::Unreadable => {
                curia::warn!("mod config could not be read or kept, defaults used and the file is not written", {
                    path: path.display().to_string(),
                })
            }
            ReadOutcome::Parsed(_) | ReadOutcome::Missing => {}
        }
        outcome
    }
}
