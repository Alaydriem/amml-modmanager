use amml_hub_protocol::{RouteSpec, ToolSpec};

use super::HubKind;

/// One registered tool or route. A tool is keyed by its full name (`module_tool`); a route is keyed by its
/// upper-case method, a space and its path. `tool` is set for a tool and `route` for a route.
#[derive(Debug, Clone, PartialEq)]
pub struct HubEntry {
    pub kind: HubKind,
    pub name: String,
    pub tool: Option<ToolSpec>,
    pub route: Option<RouteSpec>,
}
