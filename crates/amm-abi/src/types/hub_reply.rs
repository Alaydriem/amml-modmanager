/// The reply a hub callback fills in. `data` holds `len` bytes the callback allocated; the hub reads them, then calls
/// `free` with the same pointer and length. A null `free` means there is nothing to free.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AmmHubReply {
    pub data: *mut u8,
    pub len: usize,
    pub free: Option<unsafe extern "C" fn(data: *mut u8, len: usize)>,
}
