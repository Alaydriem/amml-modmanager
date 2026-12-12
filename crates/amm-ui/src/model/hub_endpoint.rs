/// Where the local API listens, for the one row of the manager settings page.
pub struct HubEndpoint {
    port: u16,
}

impl HubEndpoint {
    pub fn new(port: u16) -> Self {
        Self { port }
    }

    /// The address of the MCP endpoint.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/mcp", self.port)
    }

    /// The MCP client configuration the Copy button puts on the clipboard.
    pub fn snippet(&self) -> String {
        format!("{{\"mcpServers\":{{\"amml\":{{\"type\":\"http\",\"url\":\"{}\"}}}}}}", self.url())
    }
}
