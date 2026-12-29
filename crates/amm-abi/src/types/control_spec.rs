use std::mem::offset_of;

use amm_core::traits::AbiSized;

/// One control a mod publishes. `size` is `size_of` the struct the mod was built with; the manager reads only that
/// many bytes, and fields a later minor version adds go after `accent_len`. `kind` is an `AmmControlKind` value. Every
/// text is UTF-8 of its length in bytes, valid only for the call; a length of 0 means none, and the pointer may then be
/// null. `id` is 1 to 32 characters of a-z, 0-9 and _, and `label` is 1 to 40 characters. `icon` and `icon_on` are SVG
/// text of at most 8 KiB each; a stepper uses `icon` for step down and `icon_on` for step up. `accent` is `#RRGGBB`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AmmControlSpec {
    pub size: u32,
    pub kind: u32,
    pub id: *const u8,
    pub id_len: usize,
    pub label: *const u8,
    pub label_len: usize,
    pub icon: *const u8,
    pub icon_len: usize,
    pub icon_on: *const u8,
    pub icon_on_len: usize,
    pub accent: *const u8,
    pub accent_len: usize,
}

impl AbiSized for AmmControlSpec {
    // the last field of the first version, so a field added later refuses no mod built before it
    const BASE_SIZE: usize = offset_of!(Self, accent_len) + size_of::<usize>();

    fn blank() -> Self {
        Self {
            size: size_of::<Self>() as u32,
            kind: 0,
            id: std::ptr::null(),
            id_len: 0,
            label: std::ptr::null(),
            label_len: 0,
            icon: std::ptr::null(),
            icon_len: 0,
            icon_on: std::ptr::null(),
            icon_on_len: 0,
            accent: std::ptr::null(),
            accent_len: 0,
        }
    }
}
