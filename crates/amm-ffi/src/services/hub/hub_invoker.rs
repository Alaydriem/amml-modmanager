use std::ffi::c_void;
use std::ptr;
use std::sync::Arc;

use amm_abi::types::{AmmHubReply, AmmStatus};
use amm_core::errors::ManagerError;
use amm_core::structs::hub::HubKind;
use amml_hub::LocalNode;
use amml_hub_protocol::{
    CallBody, CallFailure, CallReply, CallRequest, ControlPress, ControlState, Limits, NodeCatalog, RouteReply,
    ToolReply,
};

use super::{HubCallbackEntry, HubSlot};
use crate::services::HostCell;

/// Calls the handlers mods registered in the hub. A call blocks until the handler returns, so it never runs on the
/// game thread. The host lock is held only to find the handler and take a slot; the handler runs without it. Each call
/// takes one reference on the handler's data before it runs and gives it back after, and copies the reply into
/// memory of its own before it frees the handler's buffer, once. At most `hub_calls_in_flight` calls run at once.
pub struct HubInvoker {
    cell: &'static HostCell,
}

impl HubInvoker {
    pub fn new() -> HubInvoker {
        HubInvoker { cell: HostCell::global() }
    }

    pub fn new_shared() -> Arc<HubInvoker> {
        Arc::new(Self::new())
    }

    /// The tools and routes registered now, and the controls of the mods; empty without a host.
    pub fn catalog(&self) -> NodeCatalog {
        let catalog = self.cell.with(|runtime| {
            let controls = runtime.manager().control_groups();
            Ok(NodeCatalog { controls, ..runtime.hub_catalog().snapshot() })
        });
        catalog.unwrap_or_default()
    }

    /// Changes whenever the tools, routes or controls of the catalog change; 0 without a host.
    pub fn catalog_version(&self) -> u64 {
        let version = self
            .cell
            .with(|runtime| Ok(runtime.hub_catalog().version() + runtime.manager().control_versions().catalog()));
        version.unwrap_or(0)
    }

    /// The state of each control now; empty without a host.
    pub fn control_states(&self) -> Vec<ControlState> {
        self.cell.with(|runtime| Ok(runtime.manager().control_states())).unwrap_or_default()
    }

    /// Changes whenever `control_states` would answer differently; 0 without a host. It does not take the host lock.
    pub fn control_version(&self) -> u64 {
        self.cell.shared().map_or(0, |shared| shared.control_versions().state())
    }

    /// Calls the tool or route of `request` and waits for the reply. For a tool, `name` is the full tool name; for a
    /// route it is the registered path, and the method comes from the route request. A control press queues its event
    /// for the mod and does not wait for the mod.
    pub fn call(&self, request: CallRequest) -> CallReply {
        if let CallBody::Control(press) = &request.body {
            return self.press(press);
        }
        match self.run(&request) {
            Ok(reply) => reply,
            Err(failure) => CallReply::Failed(failure),
        }
    }

    fn press(&self, press: &ControlPress) -> CallReply {
        let pressed = self.cell.with(|runtime| {
            if runtime.table_gate().is_closed() {
                return Ok(Err(CallFailure::Closed));
            }
            Ok(runtime.manager_mut().press_control(press).map_err(|error| match error {
                ManagerError::ControlUnknown => CallFailure::NotFound,
                other => CallFailure::Bad(other.to_string()),
            }))
        });
        match pressed {
            Ok(Ok(())) => CallReply::Done,
            Ok(Err(failure)) => CallReply::Failed(failure),
            Err(AmmStatus::ManagerMissing) => CallReply::Failed(CallFailure::Closed),
            Err(status) => CallReply::Failed(CallFailure::Bad(format!("{status:?}"))),
        }
    }

    fn run(&self, request: &CallRequest) -> Result<CallReply, CallFailure> {
        let (kind, key, body) = Self::prepare(request)?;
        let (entry, slot) = self.take(&request.module, kind, &key)?;
        let reply = Self::invoke(entry, &request.module, &body);
        drop(slot);
        let reply = reply?;
        match kind {
            HubKind::Tool => serde_json::from_slice::<ToolReply>(&reply)
                .map(CallReply::Tool)
                .map_err(|error| Self::mod_fault(&request.module, &error.to_string())),
            HubKind::Route => serde_json::from_slice::<RouteReply>(&reply)
                .map(CallReply::Route)
                .map_err(|error| Self::mod_fault(&request.module, &error.to_string())),
        }
    }

    // A reply the hub cannot read, or a handler status that is neither Ok nor Panic, is the fault of the mod, not of
    // the caller: it is reported as a failed call and logged once.
    fn mod_fault(module: &str, reason: &str) -> CallFailure {
        curia::warn!("a hub handler of a mod failed", { module: module.to_owned(), reason: reason.to_owned() });
        CallFailure::Panicked
    }

    // The kind, the catalog key and the request bytes the handler gets.
    fn prepare(request: &CallRequest) -> Result<(HubKind, String, Vec<u8>), CallFailure> {
        let (kind, key, body) = match &request.body {
            CallBody::Tool(args) => (HubKind::Tool, request.name.clone(), serde_json::to_vec(args)),
            CallBody::Route(route) => (
                HubKind::Route,
                format!("{} {}", format!("{:?}", route.method).to_uppercase(), request.name),
                serde_json::to_vec(route),
            ),
            // a control press has no handler in the catalog; `call` takes it before this
            CallBody::Control(_) => return Err(CallFailure::NotFound),
        };
        let body = body.map_err(|error| CallFailure::Bad(error.to_string()))?;
        Ok((kind, key, body))
    }

    // Finds the handler, takes a slot and takes this call's reference on the handler's data, all under the host lock,
    // which is dropped before the handler runs. A `close` that follows cannot free the data before this call's
    // `release`.
    fn take(&self, module: &str, kind: HubKind, key: &str) -> Result<(HubCallbackEntry, HubSlot), CallFailure> {
        let found = self.cell.with(|runtime| {
            if runtime.table_gate().is_closed() {
                return Ok(Err(CallFailure::Closed));
            }
            let Some((id, _)) = runtime.hub_catalog().find(module, key, kind) else {
                return Ok(Err(CallFailure::NotFound));
            };
            let Some(entry) = runtime.hub_callbacks().get(id) else {
                return Ok(Err(CallFailure::NotFound));
            };
            let Some(slot) = runtime.hub_flight().enter() else {
                return Ok(Err(CallFailure::Busy));
            };
            // SAFETY: the registration's reference keeps `retain` and `user_data` valid while the host lock is held,
            // since `close` removes the entry under the lock before it releases; the reference taken here ends at
            // `release` in `invoke`
            unsafe { (entry.retain)(entry.user_data as *const c_void) };
            Ok(Ok((entry, slot)))
        });
        match found {
            Ok(found) => found,
            Err(AmmStatus::ManagerMissing) => Err(CallFailure::Closed),
            Err(status) => Err(CallFailure::Bad(format!("{status:?}"))),
        }
    }

    // Calls, copies, frees, releases: each once, on the reference `take` took. The reply is freed even when it is refused or the handler
    // failed.
    fn invoke(entry: HubCallbackEntry, module: &str, body: &[u8]) -> Result<Vec<u8>, CallFailure> {
        let data = entry.user_data as *const c_void;
        let mut reply = AmmHubReply { data: ptr::null_mut(), len: 0, free: None };
        // SAFETY: `data` holds the reference `take` took; the request is `body.len()` readable bytes and the reply
        // is writable, for the call
        let status = unsafe { (entry.callback)(data, body.as_ptr(), body.len(), &mut reply) };
        let copied = Self::copy(&reply);
        Self::free(&reply);
        // SAFETY: gives back the reference `take` took, once
        unsafe { (entry.release)(data) };
        match status {
            AmmStatus::Ok => copied,
            AmmStatus::Panic => Err(CallFailure::Panicked),
            other => Err(Self::mod_fault(module, &format!("handler status {other:?}"))),
        }
    }

    fn copy(reply: &AmmHubReply) -> Result<Vec<u8>, CallFailure> {
        if reply.len > Limits::MAX_BODY_BYTES {
            return Err(CallFailure::TooLarge);
        }
        if reply.data.is_null() || reply.len == 0 {
            return Ok(Vec::new());
        }
        // SAFETY: the handler gave `len` readable bytes at `data`, valid until `free` runs
        Ok(unsafe { std::slice::from_raw_parts(reply.data, reply.len) }.to_vec())
    }

    fn free(reply: &AmmHubReply) {
        if let Some(free) = reply.free
            && !reply.data.is_null()
        {
            // SAFETY: `free` is the handler's own, given with this pointer and length, and runs once
            unsafe { free(reply.data, reply.len) };
        }
    }
}

impl Default for HubInvoker {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalNode for HubInvoker {
    fn catalog(&self) -> NodeCatalog {
        HubInvoker::catalog(self)
    }

    fn catalog_version(&self) -> u64 {
        HubInvoker::catalog_version(self)
    }

    fn control_states(&self) -> Vec<ControlState> {
        HubInvoker::control_states(self)
    }

    fn control_version(&self) -> u64 {
        HubInvoker::control_version(self)
    }

    fn call(&self, request: CallRequest) -> CallReply {
        HubInvoker::call(self, request)
    }
}
