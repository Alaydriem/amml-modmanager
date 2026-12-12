#[derive(Debug, thiserror::Error)]
pub enum HubServiceError {
    #[error("the hub runtime did not start: {0}")]
    Runtime(#[from] std::io::Error),
}
