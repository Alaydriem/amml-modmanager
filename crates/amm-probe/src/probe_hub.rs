use std::sync::{Arc, Mutex, PoisonError};

use amm_client::hub::{AmmHubTable, HubRegistrar, HubSdkError};
use amml_api::{Ctx, Provided};

use crate::{ProbeEcho, ProbePing, ProbeStart, ProbeStop, ProbeSwitch};

/// The probe's tools and route in the manager's hub. `provider_ready` registers them when the hub table is ready,
/// `provider_gone` drops the registrar without calling the gone table, and dropping the hub closes it.
pub struct ProbeHub {
    ctx: Ctx,
    switch: Arc<ProbeSwitch>,
    registrar: Mutex<Option<HubRegistrar>>,
}

impl ProbeHub {
    /// The module name the hub knows the probe by: tools are `probe_<name>`, routes `/mods/probe/<path>`.
    pub const MODULE: &'static str = "probe";

    pub fn new(ctx: Ctx, switch: Arc<ProbeSwitch>) -> Self {
        Self { ctx, switch, registrar: Mutex::new(None) }
    }

    pub fn new_shared(ctx: Ctx, switch: Arc<ProbeSwitch>) -> Arc<Self> {
        Arc::new(Self::new(ctx, switch))
    }

    /// Whether the tool and route are registered now.
    pub fn is_registered(&self) -> bool {
        self.registrar.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    }

    /// A provider table is ready. When it is the hub table, registers the tool and the route; a refusal is logged.
    pub fn provider_ready(&self, name: &str) {
        if name != AmmHubTable::NAME {
            return;
        }
        self.attempt();
    }

    /// Registers when the hub table is already in the registry, as it is for a mod enabled after the manager. Does
    /// nothing when it is not there yet or when the registrations exist.
    pub fn connect(&self) {
        if self.ctx.registry().require::<AmmHubTable>().is_some() {
            self.attempt();
        }
    }

    fn attempt(&self) {
        if self.is_registered() {
            return;
        }
        let log = self.ctx.log();
        match self.register() {
            Ok(registrar) => {
                *self.registrar.lock().unwrap_or_else(PoisonError::into_inner) = Some(registrar);
                log.info(
                    "probe hub registered",
                    &[("tools", "probe_echo,probe_start,probe_stop"), ("route", "/mods/probe/ping")],
                );
            }
            Err(error) => log.warn("probe hub refused", &[("error", &error.to_string())]),
        }
    }

    /// A provider table is going. When it is the hub table, forgets the registrar without calling the table.
    pub fn provider_gone(&self, name: &str) {
        if name != AmmHubTable::NAME {
            return;
        }
        let registrar = self.registrar.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(registrar) = registrar {
            registrar.forget();
        }
    }

    /// Removes the tool and route from the hub.
    pub fn close(&self) {
        let registrar = self.registrar.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(registrar) = registrar {
            registrar.close();
        }
    }

    fn register(&self) -> Result<HubRegistrar, HubSdkError> {
        let registrar = HubRegistrar::open(&self.ctx.registry(), Self::MODULE)?;
        let registered = registrar
            .tool(Arc::new(ProbeEcho))
            .and_then(|()| registrar.tool(Arc::new(ProbeStart::new(Arc::clone(&self.switch)))))
            .and_then(|()| registrar.tool(Arc::new(ProbeStop::new(Arc::clone(&self.switch)))))
            .and_then(|()| registrar.route(Arc::new(ProbePing)));
        match registered {
            Ok(()) => Ok(registrar),
            Err(error) => {
                registrar.close();
                Err(error)
            }
        }
    }
}

impl Drop for ProbeHub {
    fn drop(&mut self) {
        self.close();
    }
}
