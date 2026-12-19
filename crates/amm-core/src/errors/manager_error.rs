use crate::errors::{DescriptorError, RegistryError, StoreError};
use crate::services::MenuEntries;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ManagerError {
    #[error(transparent)]
    Descriptor(#[from] DescriptorError),
    #[error(transparent)]
    Registry(#[from] RegistryError),
    #[error("no mod is registered in that slot")]
    UnknownMod,
    #[error("the mod does not hold what the call needs")]
    NotPermitted,
    #[error("setting {path} is not in the schema, or the value does not fit it")]
    Setting { path: String },
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("a menu entry needs a 1 to 24 character label, a 1 to 3 character mark and at least one screen")]
    MenuEntry,
    #[error("the mod or the manager already has the most menu entries it may hold")]
    MenuEntryLimit,
    #[error("a menu entry's detail is at most {DETAIL_MAX} characters, and its badge text is 1 to {BADGE_MAX} characters", DETAIL_MAX = MenuEntries::DETAIL_MAX, BADGE_MAX = MenuEntries::BADGE_MAX)]
    MenuEntryStyle,
    #[error("the mod has no menu entry with that id")]
    MenuEntryUnknown,
    #[error("a forced render size needs both sides 1 to 16384")]
    RenderSizeOutOfRange,
    #[error("the mod manager is shutting down, so it forces no render size")]
    RenderSizeClosed,
}
