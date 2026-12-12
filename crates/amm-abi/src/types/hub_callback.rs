use std::ffi::c_void;

use super::{AmmHubReply, AmmStatus};

/// A tool or route handler. `request` is `request_len` bytes of UTF-8 JSON. The handler fills `reply` and returns a
/// status.
pub type AmmHubCallback = unsafe extern "C" fn(
    user_data: *const c_void,
    request: *const u8,
    request_len: usize,
    reply: *mut AmmHubReply,
) -> AmmStatus;

/// Takes (retain) or drops (release) one reference on a callback's `user_data`.
pub type AmmHubRetain = unsafe extern "C" fn(user_data: *const c_void);
