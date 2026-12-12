/// A route request as the host sends it, in UTF-8 text.
pub struct RouteRequestText;

impl RouteRequestText {
    pub fn of(method: &str, path: &str, query: &str, body: &str) -> String {
        serde_json::json!({
            "method": method,
            "path": path,
            "query": query,
            "headers": [],
            "body": body,
            "body_encoding": "utf8",
        })
        .to_string()
    }
}
