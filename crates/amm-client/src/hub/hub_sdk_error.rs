use amm_abi::types::AmmStatus;
use amml_hub_protocol::NameError;

/// Why the SDK could not open or register. None of these panics; the mod logs it and goes on.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum HubSdkError {
    #[error("the manager hub table is not in the registry")]
    TableMissing,
    #[error("the manager hub table has no such function")]
    Unsupported,
    #[error("bad name: {0}")]
    Name(#[from] NameError),
    #[error("the schema could not be made: {0}")]
    Schema(String),
    #[error("the registrar holds {0} registrations already")]
    Full(usize),
    #[error("the hub refused with {0:?}")]
    Refused(AmmStatus),
}
