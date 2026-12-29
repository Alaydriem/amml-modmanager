use std::mem::offset_of;

use amm_core::traits::AbiSized;

/// The state of one control. `size` is `size_of` the struct the mod was built with. `on` and `available` are 0 or not
/// 0. `text` is UTF-8 of `text_len` bytes, at most 16 characters, valid only for the call; a length of 0 means none,
/// and the pointer may then be null.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AmmControlState {
    pub size: u32,
    pub on: u8,
    pub available: u8,
    pub reserved: [u8; 2],
    pub text: *const u8,
    pub text_len: usize,
}

impl AbiSized for AmmControlState {
    // the last field of the first version, so a field added later refuses no mod built before it
    const BASE_SIZE: usize = offset_of!(Self, text_len) + size_of::<usize>();

    fn blank() -> Self {
        Self {
            size: size_of::<Self>() as u32,
            on: 0,
            available: 1,
            reserved: [0; 2],
            text: std::ptr::null(),
            text_len: 0,
        }
    }
}
