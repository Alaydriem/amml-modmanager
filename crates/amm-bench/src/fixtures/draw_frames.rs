#![allow(unsafe_code)]

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use amm_abi::types::{AmmDrawCmd, AmmMeshView, AmmSamplerKind, AmmTextureDelta, AmmVertex};
use amm_ffi::types::{AmmHostFrame, AmmHostFrameInput, AmmHostLayer};
use amm_overlay::OverlayHost;

/// The host frames a renderer is measured on: three mod layers and the manager layer of `VERTICES` vertices each, as
/// textured quads of 2 x 2 pixels with one draw command per layer. The first frame sends the texture of each layer;
/// the steady frame after it sends none.
pub struct DrawFrames {
    first: AmmHostFrame,
    steady: AmmHostFrame,
    // the textures were sent: the next frame is the steady one
    sent: AtomicBool,
    skipped: AtomicUsize,
    // the arrays the two frames point into
    _layers: [Vec<AmmHostLayer>; 2],
    _vertices: Vec<AmmVertex>,
    _indices: Vec<u32>,
    _cmds: Vec<AmmDrawCmd>,
    _deltas: Vec<AmmTextureDelta>,
    _pixels: Vec<u8>,
}

// SAFETY: the frames and the arrays they point into are never changed after `new`; the rest are atomics
unsafe impl Sync for DrawFrames {}

// SAFETY: the frames point into the vectors of this value, which live as long as it does
unsafe impl OverlayHost for DrawFrames {
    fn game_ready(&self) -> bool {
        true
    }

    fn frame(&self, _input: &AmmHostFrameInput) -> Option<&AmmHostFrame> {
        if self.sent.swap(true, Ordering::Relaxed) { Some(&self.steady) } else { Some(&self.first) }
    }

    fn textures_lost(&self) {
        self.sent.store(false, Ordering::Relaxed);
    }

    fn frame_skipped(&self) {
        self.skipped.fetch_add(1, Ordering::Relaxed);
    }
}

impl DrawFrames {
    pub const LAYERS: usize = 4;
    pub const VERTICES: usize = 10_000;
    pub const WIDTH: u32 = 1280;
    pub const HEIGHT: u32 = 720;
    const TEXTURE: u64 = 1;
    const TEXTURE_SIDE: u32 = 16;

    pub fn new() -> Self {
        let quads = Self::VERTICES / 4;
        let mut vertices = Vec::with_capacity(Self::VERTICES);
        let mut indices = Vec::with_capacity(quads * 6);
        for quad in 0..quads {
            let (x, y) = ((quad % 64) as f32 * 4.0, (quad / 64) as f32 * 4.0);
            for (dx, dy) in [(0.0, 0.0), (2.0, 0.0), (0.0, 2.0), (2.0, 2.0)] {
                vertices.push(AmmVertex { pos: [x + dx, y + dy], uv: [0.0, 0.0], color: [255; 4] });
            }
            let base = (quad * 4) as u32;
            indices.extend([0, 1, 2, 2, 1, 3].map(|offset| base + offset));
        }
        let cmds = vec![AmmDrawCmd {
            texture: Self::TEXTURE,
            index_offset: 0,
            index_count: indices.len() as u32,
            clip: [0.0, 0.0, Self::WIDTH as f32, Self::HEIGHT as f32],
            shader: 0,
            sampler: AmmSamplerKind::Linear as u8,
        }];
        let pixels = vec![255u8; (Self::TEXTURE_SIDE * Self::TEXTURE_SIDE * 4) as usize];
        let deltas = vec![AmmTextureDelta {
            id: Self::TEXTURE,
            sampler: AmmSamplerKind::Linear as u8,
            full: 1,
            x: 0,
            y: 0,
            width: Self::TEXTURE_SIDE,
            height: Self::TEXTURE_SIDE,
            byte_offset: 0,
            byte_len: pixels.len() as u32,
        }];
        let steady_mesh = AmmMeshView {
            vertices: vertices.as_ptr(),
            vertex_count: vertices.len(),
            indices: indices.as_ptr(),
            index_count: indices.len(),
            cmds: cmds.as_ptr(),
            cmd_count: cmds.len(),
            deltas: std::ptr::null(),
            delta_count: 0,
            bytes: std::ptr::null(),
            byte_count: 0,
            freed: std::ptr::null(),
            freed_count: 0,
        };
        let first_mesh = AmmMeshView {
            deltas: deltas.as_ptr(),
            delta_count: deltas.len(),
            bytes: pixels.as_ptr(),
            byte_count: pixels.len(),
            ..steady_mesh
        };
        let layers = [first_mesh, steady_mesh]
            .map(|mesh| [0, 1, 2, AmmHostLayer::MANAGER].map(|owner| AmmHostLayer { owner, mesh }).to_vec());
        let [first, steady] = [0, 1].map(|index: usize| AmmHostFrame {
            layers: layers[index].as_ptr(),
            layer_count: Self::LAYERS as u32,
            ..AmmHostFrame::empty()
        });
        Self {
            first,
            steady,
            sent: AtomicBool::new(false),
            skipped: AtomicUsize::new(0),
            _layers: layers,
            _vertices: vertices,
            _indices: indices,
            _cmds: cmds,
            _deltas: deltas,
            _pixels: pixels,
        }
    }

    /// The frame that sends the textures.
    pub fn first(&self) -> &AmmHostFrame {
        &self.first
    }

    /// The frame that only draws.
    pub fn steady(&self) -> &AmmHostFrame {
        &self.steady
    }

    /// How many times a renderer reported a frame as not drawn.
    pub fn skipped(&self) -> usize {
        self.skipped.load(Ordering::Relaxed)
    }
}

impl Default for DrawFrames {
    fn default() -> Self {
        Self::new()
    }
}
