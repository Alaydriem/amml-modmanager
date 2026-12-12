/// What a route handler gets: the decoded body (`()` for a `GET`) and the raw query text.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteInput<T> {
    pub body: T,
    pub query: String,
}
