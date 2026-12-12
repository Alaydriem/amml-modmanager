use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr;

use amm_abi::types::{AMM_ABI_MINOR, AmmHubCallback, AmmHubOwner, AmmHubReply, AmmHubRetain, AmmHubTable, AmmStatus};
use amml_api::{ApiError, Ctx};
use amml_hub_protocol::{RouteSpec, ToolName, ToolSpec};

use super::{FakeHubEntry, FakeHubState};

thread_local! {
    static STATE: RefCell<FakeHubState> = RefCell::new(FakeHubState::new());
}

/// The manager's hub table for a client's tests, as a static, the way the manager provides it. It keeps the
/// registrations of the calling thread and, like the host, takes one reference on a handler when it registers and
/// gives it back at `close`. A test calls a registered handler the way the host's invoker does.
pub struct FakeHubTable;

impl FakeHubTable {
    pub const TABLE: AmmHubTable = AmmHubTable {
        size: size_of::<AmmHubTable>() as u32,
        version: AMM_ABI_MINOR,
        open: Some(Self::open),
        register_tool: Some(Self::register_tool),
        register_route: Some(Self::register_route),
        close: Some(Self::close),
    };

    /// Provides the hub table into the registry of `ctx`.
    pub fn provide(ctx: &Ctx) -> Result<(), ApiError> {
        static TABLE: AmmHubTable = FakeHubTable::TABLE;
        ctx.registry().provide(&TABLE)
    }

    /// Runs `f` over this thread's fake hub state.
    pub fn with<R>(f: impl FnOnce(&mut FakeHubState) -> R) -> R {
        STATE.with(|state| f(&mut state.borrow_mut()))
    }

    /// The table functions called so far, in order.
    pub fn calls() -> Vec<&'static str> {
        Self::with(|state| state.calls.clone())
    }

    /// Makes the register functions answer `status` instead of registering.
    pub fn refuse_registrations(status: AmmStatus) {
        Self::with(|state| state.register_status = status);
    }

    /// The tools held now, each with the full name the host gives it.
    pub fn tool_specs() -> Vec<ToolSpec> {
        Self::with(|state| {
            state
                .entries
                .iter()
                .filter(|entry| !entry.is_route)
                .filter_map(|entry| serde_json::from_str::<ToolSpec>(&entry.spec_json).ok())
                .collect()
        })
    }

    /// The routes held now.
    pub fn route_specs() -> Vec<RouteSpec> {
        Self::with(|state| {
            state
                .entries
                .iter()
                .filter(|entry| entry.is_route)
                .filter_map(|entry| serde_json::from_str::<RouteSpec>(&entry.spec_json).ok())
                .collect()
        })
    }

    /// Closes every open owner as the host does when it stops: gives back the reference taken at registration, once
    /// per handler.
    pub fn host_close() {
        let owners = Self::with(|state| state.owners.iter().map(|(id, _)| *id).collect::<Vec<_>>());
        for owner in owners {
            // SAFETY: `close` takes a plain owner value
            unsafe { Self::close(AmmHubOwner(owner)) };
        }
    }

    /// How many handlers the hub holds now.
    pub fn held() -> usize {
        Self::with(|state| state.entries.len())
    }

    /// Calls the tool `name` (the full name) as the host does: retains, calls, copies the reply, frees it, releases.
    pub fn call_tool(name: &str, args: &str) -> (AmmStatus, Vec<u8>) {
        Self::call(name, false, args)
    }

    /// Calls the route `key` (`METHOD /path`) with `request` as a route request text, as `call_tool` does.
    pub fn call_route(key: &str, request: &str) -> (AmmStatus, Vec<u8>) {
        Self::call(key, true, request)
    }

    fn call(key: &str, is_route: bool, request: &str) -> (AmmStatus, Vec<u8>) {
        let Some(entry) = Self::with(|state| {
            state.entries.iter().find(|entry| entry.is_route == is_route && entry.key == key).cloned()
        }) else {
            panic!("no handler named {key}")
        };
        let mut reply = AmmHubReply { data: ptr::null_mut(), len: 0, free: None };
        // SAFETY: the registration's reference keeps the handler alive until `close`
        unsafe { (entry.retain)(entry.data()) };
        // SAFETY: the data holds the reference taken above; the request is readable and the reply writable, for the call
        let status = unsafe { (entry.callback)(entry.data(), request.as_ptr(), request.len(), &mut reply) };
        let bytes = if reply.data.is_null() || reply.len == 0 {
            Vec::new()
        } else {
            // SAFETY: the handler gave `len` readable bytes at `data`, valid until `free` runs
            unsafe { std::slice::from_raw_parts(reply.data, reply.len) }.to_vec()
        };
        if let Some(free) = reply.free
            && !reply.data.is_null()
        {
            // SAFETY: `free` is the handler's own, given with this pointer and length, and runs once
            unsafe { free(reply.data, reply.len) };
        }
        // SAFETY: gives back the reference taken above, once
        unsafe { (entry.release)(entry.data()) };
        (status, bytes)
    }

    fn record(name: &'static str) {
        Self::with(|state| state.calls.push(name));
    }

    unsafe fn text(ptr: *const u8, len: usize) -> String {
        if ptr.is_null() || len == 0 {
            return String::new();
        }
        // SAFETY: the client passes a pointer to len bytes that live for the call
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
        String::from_utf8_lossy(bytes).into_owned()
    }

    unsafe extern "C" fn open(module: *const u8, module_len: usize, out: *mut AmmHubOwner) -> AmmStatus {
        Self::record("open");
        // SAFETY: the client passes its module name for the call
        let module = unsafe { Self::text(module, module_len) };
        if module.is_empty() {
            return AmmStatus::InvalidArgument;
        }
        let owner = Self::with(|state| {
            let id = state.next_owner;
            state.next_owner += 1;
            state.owners.push((id, module));
            id
        });
        // SAFETY: the client passes a writable owner for the call
        unsafe { out.write(AmmHubOwner(owner)) };
        AmmStatus::Ok
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn register(
        is_route: bool,
        owner: AmmHubOwner,
        spec_json: *const u8,
        spec_len: usize,
        callback: AmmHubCallback,
        user_data: *const c_void,
        retain: AmmHubRetain,
        release: AmmHubRetain,
    ) -> AmmStatus {
        // SAFETY: the client passes the spec text for the call
        let spec_json = unsafe { Self::text(spec_json, spec_len) };
        let refused = Self::with(|state| state.register_status);
        if refused != AmmStatus::Ok {
            return refused;
        }
        let Some(module) =
            Self::with(|state| state.owners.iter().find(|(id, _)| *id == owner.0).map(|(_, module)| module.clone()))
        else {
            return AmmStatus::UnknownHandle;
        };
        let mut spec_json = spec_json;
        let key = if is_route {
            let Ok(spec) = serde_json::from_str::<RouteSpec>(&spec_json) else { return AmmStatus::InvalidArgument };
            format!("{} {}", format!("{:?}", spec.method).to_uppercase(), spec.path)
        } else {
            let Ok(mut spec) = serde_json::from_str::<ToolSpec>(&spec_json) else { return AmmStatus::InvalidArgument };
            let Ok(full) = ToolName::full(&module, &spec.name) else { return AmmStatus::InvalidArgument };
            spec.name = full.clone();
            if let Ok(text) = serde_json::to_string(&spec) {
                spec_json = text;
            }
            full
        };
        // SAFETY: the client passes a `retain` that takes a reference on its own `user_data`
        unsafe { retain(user_data) };
        Self::with(|state| {
            state.entries.push(FakeHubEntry {
                owner: owner.0,
                module,
                key,
                is_route,
                spec_json,
                callback,
                user_data: user_data as usize,
                retain,
                release,
            });
        });
        AmmStatus::Ok
    }

    unsafe extern "C" fn register_tool(
        owner: AmmHubOwner,
        spec_json: *const u8,
        spec_len: usize,
        callback: AmmHubCallback,
        user_data: *const c_void,
        retain: AmmHubRetain,
        release: AmmHubRetain,
    ) -> AmmStatus {
        Self::record("register_tool");
        // SAFETY: the arguments are the client's, valid for the call
        unsafe { Self::register(false, owner, spec_json, spec_len, callback, user_data, retain, release) }
    }

    unsafe extern "C" fn register_route(
        owner: AmmHubOwner,
        spec_json: *const u8,
        spec_len: usize,
        callback: AmmHubCallback,
        user_data: *const c_void,
        retain: AmmHubRetain,
        release: AmmHubRetain,
    ) -> AmmStatus {
        Self::record("register_route");
        // SAFETY: the arguments are the client's, valid for the call
        unsafe { Self::register(true, owner, spec_json, spec_len, callback, user_data, retain, release) }
    }

    unsafe extern "C" fn close(owner: AmmHubOwner) -> AmmStatus {
        Self::record("close");
        let released = Self::with(|state| {
            state.owners.retain(|(id, _)| *id != owner.0);
            let (gone, kept): (Vec<_>, Vec<_>) = state.entries.drain(..).partition(|entry| entry.owner == owner.0);
            state.entries = kept;
            gone
        });
        for entry in released {
            // SAFETY: gives back the reference `register` took, once
            unsafe { (entry.release)(entry.data()) };
        }
        AmmStatus::Ok
    }
}
