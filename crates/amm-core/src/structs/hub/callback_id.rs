/// The handle of one registered tool or route. Ids are not reused within one catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CallbackId(pub u64);
