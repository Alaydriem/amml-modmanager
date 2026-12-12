/// A handler's refusal: an HTTP status, a short title and a detail. A tool shows it as an `isError` reply, a route as
/// a problem document.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{title}: {detail}")]
pub struct HubError {
    pub status: u16,
    pub title: String,
    pub detail: String,
}

impl HubError {
    pub fn new(status: u16, title: &str, detail: impl Into<String>) -> HubError {
        HubError { status, title: title.to_owned(), detail: detail.into() }
    }

    pub fn bad_request(detail: impl Into<String>) -> HubError {
        Self::new(400, "Bad Request", detail)
    }

    pub fn not_found(detail: impl Into<String>) -> HubError {
        Self::new(404, "Not Found", detail)
    }

    pub fn conflict(detail: impl Into<String>) -> HubError {
        Self::new(409, "Conflict", detail)
    }

    pub fn busy(detail: impl Into<String>) -> HubError {
        Self::new(503, "Busy", detail)
    }

    pub fn timeout(detail: impl Into<String>) -> HubError {
        Self::new(504, "Timeout", detail)
    }

    pub fn internal(detail: impl Into<String>) -> HubError {
        Self::new(500, "Internal Error", detail)
    }
}
