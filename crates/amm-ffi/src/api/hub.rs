use std::ffi::c_void;

use amm_abi::types::{AmmHubCallback, AmmHubOwner, AmmHubRetain, AmmStatus};
use amm_core::structs::hub::OwnerId;
use amml_hub_protocol::{RouteSpec, ToolSpec};

use crate::services::{Boundary, HostCell, HubCallbackEntry};

/// Hub table `open`. Writes the owner of `module` to `out`. A bad module name is `InvalidArgument`; a module that is
/// already open, `DuplicateId`; no room for another module, `QueueFull`.
///
/// # Safety
///
/// `module` is null or points at `module_len` readable bytes, and `out` is null or writable, for the call.
pub unsafe extern "C" fn amm_hub_open(module: *const u8, module_len: usize, out: *mut AmmHubOwner) -> AmmStatus {
    Boundary::status(Boundary::table(|| {
        let out = Boundary::writable(out)?;
        // SAFETY: the caller gives module_len readable bytes at module for the call
        let module = unsafe { Boundary::text(module, module_len) }?;
        let owner = HostCell::global().with(|runtime| runtime.hub_open(module))?;
        // SAFETY: out is non-null and aligned, as checked, and the caller gives it writable for the call
        unsafe { out.write(AmmHubOwner(owner.0)) };
        Ok(())
    }))
}

/// Hub table `register_tool`. `spec_json` is a tool spec as UTF-8 JSON. Bad JSON or a bad name is `InvalidArgument`,
/// a name taken `DuplicateId`, a full module `QueueFull`, an owner that is not open `UnknownHandle`. On `Ok` the hub
/// has called `retain` once on `user_data`; `close` calls `release` once.
///
/// # Safety
///
/// `spec_json` is null or points at `spec_len` readable bytes for the call. `callback`, `retain` and `release` stay
/// callable, and `user_data` valid for them, until `release` runs.
pub unsafe extern "C" fn amm_hub_register_tool(
    owner: AmmHubOwner,
    spec_json: *const u8,
    spec_len: usize,
    callback: AmmHubCallback,
    user_data: *const c_void,
    retain: AmmHubRetain,
    release: AmmHubRetain,
) -> AmmStatus {
    Boundary::status(Boundary::table(|| {
        // SAFETY: the caller gives spec_len readable bytes at spec_json for the call
        let bytes = unsafe { Boundary::bytes(spec_json, spec_len) }?;
        let spec: ToolSpec = serde_json::from_slice(bytes).map_err(|_| AmmStatus::InvalidArgument)?;
        let entry = HubCallbackEntry { callback, user_data: user_data as usize, retain, release };
        HostCell::global().with(|runtime| runtime.hub_register_tool(OwnerId(owner.0), spec, entry))
    }))
}

/// Hub table `register_route`. As `amm_hub_register_tool`, for a route spec.
///
/// # Safety
///
/// As `amm_hub_register_tool`.
pub unsafe extern "C" fn amm_hub_register_route(
    owner: AmmHubOwner,
    spec_json: *const u8,
    spec_len: usize,
    callback: AmmHubCallback,
    user_data: *const c_void,
    retain: AmmHubRetain,
    release: AmmHubRetain,
) -> AmmStatus {
    Boundary::status(Boundary::table(|| {
        // SAFETY: the caller gives spec_len readable bytes at spec_json for the call
        let bytes = unsafe { Boundary::bytes(spec_json, spec_len) }?;
        let spec: RouteSpec = serde_json::from_slice(bytes).map_err(|_| AmmStatus::InvalidArgument)?;
        let entry = HubCallbackEntry { callback, user_data: user_data as usize, retain, release };
        HostCell::global().with(|runtime| runtime.hub_register_route(OwnerId(owner.0), spec, entry))
    }))
}

/// Hub table `close`. Removes the owner's tools and routes, then calls `release` once for each, outside the host
/// lock. An owner that is not open is `Ok` and changes nothing.
pub extern "C" fn amm_hub_close(owner: AmmHubOwner) -> AmmStatus {
    Boundary::status(Boundary::table(|| {
        let entries = HostCell::global().with(|runtime| Ok(runtime.hub_close(OwnerId(owner.0))))?;
        for entry in entries {
            // SAFETY: the registration's reference on user_data is still held; `release` gives it back, once
            unsafe { (entry.release)(entry.user_data as *const c_void) };
        }
        Ok(())
    }))
}
