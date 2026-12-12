use std::ffi::c_void;

use super::{AMM_ABI_MAJOR, AMM_ABI_MINOR, AmmHubCallback, AmmHubOwner, AmmHubRetain, AmmStatus};

/// The registry table `alaydriem.modmanager.hub`: a module opens an owner, registers tools and routes under it, and
/// closes it. `spec_json` is a tool or route spec as UTF-8 JSON. New functions are only added at the end, with a
/// higher minor. A null slot means the function is absent.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AmmHubTable {
    pub size: u32,
    pub version: u32,
    /// Opens an owner for the module named by `module` (UTF-8, `module_len` bytes) and writes it to `out`.
    pub open: Option<unsafe extern "C" fn(module: *const u8, module_len: usize, out: *mut AmmHubOwner) -> AmmStatus>,
    /// Registers a tool. The hub calls `retain` on `user_data` to keep it and `release` when it lets go.
    pub register_tool: Option<
        unsafe extern "C" fn(
            owner: AmmHubOwner,
            spec_json: *const u8,
            spec_len: usize,
            callback: AmmHubCallback,
            user_data: *const c_void,
            retain: AmmHubRetain,
            release: AmmHubRetain,
        ) -> AmmStatus,
    >,
    /// Registers a route. Same arguments as `register_tool`.
    pub register_route: Option<
        unsafe extern "C" fn(
            owner: AmmHubOwner,
            spec_json: *const u8,
            spec_len: usize,
            callback: AmmHubCallback,
            user_data: *const c_void,
            retain: AmmHubRetain,
            release: AmmHubRetain,
        ) -> AmmStatus,
    >,
    /// Removes every tool and route of `owner`.
    pub close: Option<unsafe extern "C" fn(owner: AmmHubOwner) -> AmmStatus>,
}

// SAFETY: `AmmHubTable` is `#[repr(C)]` and starts with `size: u32, version: u32`, and `size` is the byte size of
// the provider's table.
#[allow(unsafe_code)]
unsafe impl amml_api::Provided for AmmHubTable {
    const NAME: &'static str = "alaydriem.modmanager.hub";
    const MAJOR: u16 = AMM_ABI_MAJOR as u16;
    const MINOR: u16 = AMM_ABI_MINOR as u16;
}
