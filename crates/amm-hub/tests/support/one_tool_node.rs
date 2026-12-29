use amml_hub::LocalNode;
use amml_hub_protocol::{CallReply, CallRequest, ModCatalog, NodeCatalog, ToolContent, ToolReply, ToolSpec};
use serde_json::json;

// A local node with the one tool `local_ping`, which answers `pong`.
pub struct OneToolNode;

impl OneToolNode {
    pub const TOOL: &'static str = "local_ping";
}

impl LocalNode for OneToolNode {
    fn catalog(&self) -> NodeCatalog {
        let tool = ToolSpec {
            name: Self::TOOL.to_owned(),
            description: "Answers pong".to_owned(),
            input_schema: json!({"type": "object"}),
            default_timeout_ms: 5_000,
            max_timeout_ms: 10_000,
            timeout_field: None,
        };
        NodeCatalog {
            mods: vec![ModCatalog { module: "local".to_owned(), tools: vec![tool], routes: Vec::new() }],
            controls: Vec::new(),
        }
    }

    fn catalog_version(&self) -> u64 {
        1
    }

    fn call(&self, _request: CallRequest) -> CallReply {
        CallReply::Tool(ToolReply { content: vec![ToolContent::Text { text: "pong".to_owned() }], is_error: false })
    }
}
