use amml_hub_protocol::{ModCatalog, NodeCatalog, RoutePath, RouteSpec, ToolName, ToolSpec};

use crate::config::Budgets;
use crate::errors::HubError;
use crate::structs::hub::{CallbackId, HubEntry, HubKind, HubModule, OwnerId};

/// The tools and routes the open modules registered. At most `hub_mods` modules are open, and each holds at
/// most `hub_tools_per_mod` tools and `hub_routes_per_mod` routes; a registration past a bound is refused with
/// `HubError::Full`. `close` removes the module and every entry of it. The version changes when an entry is
/// added and when a close removes entries.
#[derive(Debug)]
pub struct HubCatalog {
    max_mods: usize,
    max_tools: usize,
    max_routes: usize,
    modules: Vec<HubModule>,
    next_owner: u64,
    next_callback: u64,
    version: u64,
}

impl HubCatalog {
    pub fn new(budgets: &Budgets) -> HubCatalog {
        HubCatalog {
            max_mods: budgets.hub_mods,
            max_tools: budgets.hub_tools_per_mod,
            max_routes: budgets.hub_routes_per_mod,
            modules: Vec::new(),
            next_owner: 1,
            next_callback: 1,
            version: 0,
        }
    }

    pub fn open(&mut self, module: &str) -> Result<OwnerId, HubError> {
        ToolName::full(module, "x").map_err(|error| HubError::BadName(error.to_string()))?;
        if self.modules.iter().any(|open| open.module == module) {
            return Err(HubError::ModuleTaken(module.to_string()));
        }
        if self.modules.len() >= self.max_mods {
            return Err(HubError::Full);
        }
        let owner = OwnerId(self.next_owner);
        self.next_owner += 1;
        self.modules.push(HubModule { owner, module: module.to_string(), entries: Vec::new() });
        Ok(owner)
    }

    pub fn add_tool(&mut self, owner: OwnerId, mut spec: ToolSpec) -> Result<CallbackId, HubError> {
        let max = self.max_tools;
        let index = self.index_of(owner)?;
        let name = ToolName::full(&self.modules[index].module, &spec.name)
            .map_err(|error| HubError::BadName(error.to_string()))?;
        self.check_room(index, HubKind::Tool, &name, max)?;
        spec.name = name.clone();
        let entry = HubEntry { kind: HubKind::Tool, name, tool: Some(spec), route: None };
        Ok(self.push(index, entry))
    }

    pub fn add_route(&mut self, owner: OwnerId, spec: RouteSpec) -> Result<CallbackId, HubError> {
        let max = self.max_routes;
        let index = self.index_of(owner)?;
        RoutePath::check(&spec.path).map_err(|error| HubError::BadName(error.to_string()))?;
        let name = format!("{} {}", format!("{:?}", spec.method).to_uppercase(), spec.path);
        self.check_room(index, HubKind::Route, &name, max)?;
        let entry = HubEntry { kind: HubKind::Route, name, tool: None, route: Some(spec) };
        Ok(self.push(index, entry))
    }

    /// Removes the module and returns the callback ids of all its entries. An owner that is not open gives an
    /// empty list.
    pub fn close(&mut self, owner: OwnerId) -> Vec<CallbackId> {
        let Some(index) = self.modules.iter().position(|open| open.owner == owner) else {
            return Vec::new();
        };
        let removed = self.modules.remove(index);
        if !removed.entries.is_empty() {
            self.version += 1;
        }
        removed.entries.into_iter().map(|(id, _)| id).collect()
    }

    pub fn find(&self, module: &str, name: &str, kind: HubKind) -> Option<(CallbackId, &HubEntry)> {
        let open = self.modules.iter().find(|open| open.module == module)?;
        open.entries.iter().find(|(_, entry)| entry.kind == kind && entry.name == name).map(|(id, entry)| (*id, entry))
    }

    /// The modules that hold at least one entry, in the order they were opened.
    pub fn snapshot(&self) -> NodeCatalog {
        let mods = self
            .modules
            .iter()
            .filter(|open| !open.entries.is_empty())
            .map(|open| ModCatalog {
                module: open.module.clone(),
                tools: open.entries.iter().filter_map(|(_, entry)| entry.tool.clone()).collect(),
                routes: open.entries.iter().filter_map(|(_, entry)| entry.route.clone()).collect(),
            })
            .collect();
        NodeCatalog { mods, controls: Vec::new() }
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    fn index_of(&self, owner: OwnerId) -> Result<usize, HubError> {
        self.modules.iter().position(|open| open.owner == owner).ok_or(HubError::UnknownOwner)
    }

    fn check_room(&self, index: usize, kind: HubKind, name: &str, max: usize) -> Result<(), HubError> {
        let entries = &self.modules[index].entries;
        // a tool is offered under its full name, so `a_b` + `c` and `a` + `b_c` meet; a route is under its module
        // path and cannot meet a route of another module
        let taken = match kind {
            HubKind::Tool => self
                .modules
                .iter()
                .any(|open| open.entries.iter().any(|(_, entry)| entry.kind == kind && entry.name == name)),
            HubKind::Route => entries.iter().any(|(_, entry)| entry.kind == kind && entry.name == name),
        };
        if taken {
            return Err(HubError::Duplicate(name.to_string()));
        }
        if entries.iter().filter(|(_, entry)| entry.kind == kind).count() >= max {
            return Err(HubError::Full);
        }
        Ok(())
    }

    fn push(&mut self, index: usize, entry: HubEntry) -> CallbackId {
        let id = CallbackId(self.next_callback);
        self.next_callback += 1;
        self.modules[index].entries.push((id, entry));
        self.version += 1;
        id
    }
}
