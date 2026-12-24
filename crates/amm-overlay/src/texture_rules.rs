use amm_abi::types::AmmTextureDelta;
use amm_ffi::types::AmmHostLayer;

/// What a renderer of any graphics API accepts as a layer texture and its pixels.
pub struct TextureRules;

impl TextureRules {
    pub const MAX_TEXTURES: usize = 8192;
    pub const MANAGER_RESERVED: usize = 64;
    pub const BYTES_PER_PIXEL: u32 = 4;

    /// True when `owner` may add one more texture: the manager up to `MAX_TEXTURES`, the mods together up to
    /// `MAX_TEXTURES - MANAGER_RESERVED`, so the manager's panel can always create its own. `held` is the count the
    /// limit of `owner` is on: every texture for the manager, the textures of all mods for a mod.
    pub fn has_room(owner: u8, held: usize) -> bool {
        if owner == AmmHostLayer::MANAGER {
            return held < Self::MAX_TEXTURES;
        }
        held < Self::MAX_TEXTURES - Self::MANAGER_RESERVED
    }

    /// The pixels of `delta` in `bytes`, rows of `width * 4` bytes. `None` when the delta is empty, is too short for
    /// its size or does not lie inside `bytes`.
    pub fn pixels_of<'a>(delta: &AmmTextureDelta, bytes: &'a [u8]) -> Option<&'a [u8]> {
        if delta.width == 0 || delta.height == 0 {
            return None;
        }
        let needed =
            (u64::from(delta.width) * u64::from(delta.height)).checked_mul(u64::from(Self::BYTES_PER_PIXEL))?;
        let end = u64::from(delta.byte_offset) + u64::from(delta.byte_len);
        if u64::from(delta.byte_len) < needed || end > bytes.len() as u64 {
            return None;
        }
        let start = delta.byte_offset as usize;
        bytes.get(start..start + needed as usize)
    }

    /// True when the rectangle of a partial `delta` is inside a texture of `width` x `height`.
    pub fn fits(delta: &AmmTextureDelta, width: u32, height: u32) -> bool {
        u64::from(delta.x) + u64::from(delta.width) <= u64::from(width)
            && u64::from(delta.y) + u64::from(delta.height) <= u64::from(height)
    }
}
