#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HubError {
    #[error("name refused: {0}")]
    BadName(String),
    #[error("already registered: {0}")]
    Duplicate(String),
    #[error("catalog is full")]
    Full,
    #[error("module is already open: {0}")]
    ModuleTaken(String),
    #[error("owner is not open")]
    UnknownOwner,
}
