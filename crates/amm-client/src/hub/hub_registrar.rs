use std::any::Any;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, PoisonError};

use amm_abi::types::{AmmHubOwner, AmmHubTable, AmmStatus};
use amml_api::Registry;
use amml_hub_protocol::{RoutePath, RouteSpec, ToolName, ToolSpec};

use super::{HubRoute, HubSchema, HubSdkError, HubTool, Trampoline};

/// One module's tools and routes in the manager's hub. `open` takes the hub table from the registry; `tool` and
/// `route` register handlers; `close` removes them all and returns at once. The registrar keeps one `Arc` per
/// handler and passes its pointer to the hub, which takes its own references; `close` ends the hub's and drops
/// the registrar's. After the manager's `ProviderGone`, call `forget` instead: the hub table is not called then.
pub struct HubRegistrar {
    table: &'static AmmHubTable,
    owner: AmmHubOwner,
    module: &'static str,
    // The handlers kept alive for the hub; one per registration, refused past `CAPACITY`
    kept: Mutex<Vec<Arc<dyn Any + Send + Sync>>>,
}

impl HubRegistrar {
    /// The most registrations one registrar takes. The hub has limits of its own and refuses first.
    pub const CAPACITY: usize = 256;

    pub fn open(registry: &Registry, module: &'static str) -> Result<HubRegistrar, HubSdkError> {
        let table = registry.require::<AmmHubTable>().ok_or(HubSdkError::TableMissing)?;
        let open = table.open.ok_or(HubSdkError::Unsupported)?;
        let mut owner = AmmHubOwner(0);
        // SAFETY: the module text is `module.len()` readable bytes and the owner is writable, for the call
        let status = unsafe { open(module.as_ptr(), module.len(), &mut owner) };
        if status != AmmStatus::Ok {
            return Err(HubSdkError::Refused(status));
        }
        Ok(HubRegistrar { table, owner, module, kept: Mutex::new(Vec::new()) })
    }

    pub fn tool<T: HubTool>(&self, tool: Arc<T>) -> Result<(), HubSdkError> {
        ToolName::full(self.module, T::NAME)?;
        let spec = ToolSpec {
            name: T::NAME.to_owned(),
            description: T::DESCRIPTION.to_owned(),
            input_schema: HubSchema::of::<T::Args>()?,
            default_timeout_ms: T::DEFAULT_TIMEOUT_MS,
            max_timeout_ms: T::MAX_TIMEOUT_MS,
            timeout_field: T::TIMEOUT_FIELD.map(str::to_owned),
        };
        let json = serde_json::to_vec(&spec).map_err(|error| HubSdkError::Schema(error.to_string()))?;
        let register = self.table.register_tool.ok_or(HubSdkError::Unsupported)?;
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        Self::room(&kept)?;
        let data = Arc::as_ptr(&tool) as *const c_void;
        // SAFETY: the spec is `json.len()` readable bytes; `data` is the pointer of `tool`, which the registrar keeps
        // until close, and the trampolines are those of `T`
        let status = unsafe {
            register(
                self.owner,
                json.as_ptr(),
                json.len(),
                Trampoline::tool::<T>,
                data,
                Trampoline::retain::<T>,
                Trampoline::release::<T>,
            )
        };
        Self::keep(&mut kept, status, tool)
    }

    pub fn route<R: HubRoute>(&self, route: Arc<R>) -> Result<(), HubSdkError> {
        RoutePath::check(R::PATH)?;
        let has_body = R::METHOD != amml_hub_protocol::RouteMethod::Get;
        let spec = RouteSpec {
            method: R::METHOD,
            path: R::PATH.to_owned(),
            tag: self.module.to_owned(),
            operation_id: self.operation_id::<R>(),
            summary: R::SUMMARY.to_owned(),
            timeout_ms: R::DEFAULT_TIMEOUT_MS,
            request_schema: if has_body { Some(HubSchema::of::<R::Request>()?) } else { None },
            response_schema: Some(HubSchema::of::<R::Response>()?),
        };
        let json = serde_json::to_vec(&spec).map_err(|error| HubSdkError::Schema(error.to_string()))?;
        let register = self.table.register_route.ok_or(HubSdkError::Unsupported)?;
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        Self::room(&kept)?;
        let data = Arc::as_ptr(&route) as *const c_void;
        // SAFETY: the spec is `json.len()` readable bytes; `data` is the pointer of `route`, which the registrar
        // keeps until close, and the trampolines are those of `R`
        let status = unsafe {
            register(
                self.owner,
                json.as_ptr(),
                json.len(),
                Trampoline::route::<R>,
                data,
                Trampoline::retain::<R>,
                Trampoline::release::<R>,
            )
        };
        Self::keep(&mut kept, status, route)
    }

    /// Removes every tool and route of the module. The hub gives back its references before this returns, then the
    /// registrar drops its own.
    pub fn close(self) {
        if let Some(close) = self.table.close {
            // SAFETY: the owner is the one `open` gave; it closes once, as `self` is consumed
            unsafe { close(self.owner) };
        }
    }

    /// Drops the registrar without calling the table, for use after the manager's `ProviderGone`.
    pub fn forget(self) {}

    fn room(kept: &[Arc<dyn Any + Send + Sync>]) -> Result<(), HubSdkError> {
        if kept.len() >= Self::CAPACITY {
            return Err(HubSdkError::Full(kept.len()));
        }
        Ok(())
    }

    fn keep<H: Send + Sync + 'static>(
        kept: &mut Vec<Arc<dyn Any + Send + Sync>>,
        status: AmmStatus,
        handler: Arc<H>,
    ) -> Result<(), HubSdkError> {
        if status != AmmStatus::Ok {
            return Err(HubSdkError::Refused(status));
        }
        kept.push(handler);
        Ok(())
    }

    fn operation_id<R: HubRoute>(&self) -> String {
        let path: String = R::PATH.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        format!("{}_{}{}", self.module, format!("{:?}", R::METHOD).to_lowercase(), path)
    }
}
