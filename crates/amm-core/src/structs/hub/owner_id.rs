/// The handle of one open module in the hub catalog. Ids are not reused within one catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OwnerId(pub u64);
