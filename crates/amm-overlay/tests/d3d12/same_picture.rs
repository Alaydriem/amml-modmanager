use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use amm_abi::types::{AmmMeshView, AmmSamplerKind};
use amm_core::services::MeshFlattener;
use amm_core::structs::mesh::MeshBuffers;
use amm_ffi::types::{AMM_HOST_GAME_PICTURE_TEXTURE, AmmHostFrame, AmmHostLayer};
use amm_overlay::{D3d12GamePicture, D3d12LayerRenderer, DrawReport, LayerRenderer, OverlayError};
use amml_abi::{AmmlD3d12Surface, AmmlDrawSurface, FramePresent};
use amml_api::testing::FakeGame;
use amml_api::{Area, FramePresentExt, HookOrder};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB};
use windows::core::Interface;

use super::super::support::picture_diff::PictureDiff;
use super::super::support::warp_d3d12_target::WarpD3d12Target;
use super::super::support::{TestFrame, TestMesh, WarpTarget};

const SIDE: u32 = 256;
const CLIP: [f32; 4] = [0.0, 0.0, 256.0, 256.0];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const TEXTURE: u64 = 1;
const SHADER_PICTURE: u8 = 2;
const LINEAR: u8 = AmmSamplerKind::Linear as u8;
const NEAREST: u8 = AmmSamplerKind::Nearest as u8;

/// Both renderers, each on its own WARP target of `SIDE` x `SIDE` pixels, given the same host frames.
struct Pair {
    old: WarpTarget,
    old_renderer: LayerRenderer,
    new: WarpD3d12Target,
    new_renderer: D3d12LayerRenderer,
    picture: D3d12GamePicture,
    frame: u64,
}

impl Pair {
    fn new() -> Self {
        let old = WarpTarget::sized(SIDE);
        let old_renderer = LayerRenderer::new(&old.device).unwrap();
        let new = WarpD3d12Target::sized(SIDE);
        let mut new_renderer = D3d12LayerRenderer::new();
        let started = Instant::now();
        while !new_renderer.ready(&new.frame(1, 0)) {
            assert!(started.elapsed() < Duration::from_secs(20), "no pipelines");
            std::thread::sleep(Duration::from_millis(1));
        }
        Self { old, old_renderer, new, new_renderer, picture: D3d12GamePicture::new(), frame: 0 }
    }

    /// Clears both targets to `clear`, draws `frame` with both renderers and gives the report, which is the same for
    /// both.
    fn draw(&mut self, clear: [u8; 4], frame: &AmmHostFrame) -> DrawReport {
        let layers = 0..frame.layer_count as usize;
        self.old.clear(clear);
        // SAFETY: the frame points into meshes that the caller keeps for the call
        let old = unsafe {
            self.old_renderer.begin_frame(frame);
            self.old_renderer.draw(&self.old.ctx, &self.old.view, self.old.size(), frame, layers.clone())
        };
        self.frame += 1;
        self.new.clear(clear);
        let target = self.new.frame(self.frame, self.frame - 1);
        // SAFETY: as above, and the target is the open list of the WARP device
        let new = unsafe {
            self.new_renderer.begin_frame(&target, frame).unwrap();
            self.new_renderer.draw(&target, frame, layers, Some(&self.picture)).unwrap()
        };
        self.new.submit();
        assert_eq!(old, new);
        new
    }

    /// Checks that both targets hold the same picture within 1 of 255, and gives it. The two pictures are written as
    /// PNG files when they differ, or when `AMM_KEEP_PICTURES` is 1.
    fn assert_same(&mut self, case: &str) -> Vec<[u8; 4]> {
        let old = self.old.pixels();
        let new = self.new.pixels();
        let diff = PictureDiff::of(&old, &new, SIDE, 1);
        println!("{case}: largest difference {}, pixels above 1: {}", diff.largest, diff.count);
        if diff.count > 0 || std::env::var("AMM_KEEP_PICTURES").is_ok_and(|keep| keep == "1") {
            let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("same_picture").join(case);
            std::fs::create_dir_all(&folder).unwrap();
            PictureDiff::write(&folder.join("d3d11.png"), &old, SIDE);
            PictureDiff::write(&folder.join("d3d12.png"), &new, SIDE);
            if diff.count > 0 {
                PictureDiff::write(&folder.join("difference.png"), &PictureDiff::picture(&old, &new), SIDE);
            }
            println!("pictures in {}", folder.display());
        }
        assert_eq!(diff.count, 0, "{case}: {diff:?}");
        self.new.assert_no_debug_errors();
        new
    }

    /// Makes the game picture of both renderers from the targets as they are, through a back buffer in `format`.
    fn copy_to_picture(&mut self, format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT) {
        let back_buffer = WarpTarget::texture(&self.old.device, SIDE, SIDE, format);
        let picture = self.old_renderer.game_picture_mut();
        let texture = picture.prepare(&self.old.device, SIDE, SIDE, format).unwrap().clone();
        // SAFETY: the textures are live, of one size and format family, on one device; this stands for the loader's
        // copy
        unsafe {
            self.old.ctx.CopyResource(&back_buffer, &self.old.texture);
            self.old.ctx.CopyResource(&texture, &back_buffer);
        }
        picture.set_copied(true);

        let back_buffer = self.new.texture_like_target(format);
        self.frame += 1;
        let mut target = self.new.frame(self.frame, self.frame - 1);
        target.format = format.0 as u32;
        let texture = self.picture.prepare(&target).unwrap().clone();
        self.new.copy(
            (&self.new.texture, D3D12_RESOURCE_STATE_RENDER_TARGET),
            (&back_buffer, D3D12_RESOURCE_STATE_COPY_DEST),
        );
        self.new.copy(
            (&back_buffer, D3D12_RESOURCE_STATE_COPY_DEST),
            (&texture, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE),
        );
        self.picture.set_copied(true);
        self.new.submit();
    }

    fn at(pixels: &[[u8; 4]], x: u32, y: u32) -> [u8; 4] {
        pixels[(y * SIDE + x) as usize]
    }
}

/// Text as egui draws it: a font atlas texture, sampled linearly, with glyph quads and a rounded box.
fn egui_text() -> MeshBuffers {
    let context = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(SIDE as f32, SIDE as f32));
    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut output = context.run_ui(input, |ui| {
        let painter = ui.painter();
        painter.rect_filled(screen.shrink(8.0), 16.0, egui::Color32::from_rgb(30, 40, 60));
        for (line, (text, size)) in [
            ("AMML overlay", 32.0),
            ("The quick brown fox", 22.0),
            ("jumps over 0123456789", 18.0),
            ("Il1 O0 {}@", 14.0),
        ]
        .into_iter()
        .enumerate()
        {
            painter.text(
                egui::pos2(20.3, 24.7 + 48.0 * line as f32),
                egui::Align2::LEFT_TOP,
                text,
                egui::FontId::proportional(size),
                egui::Color32::WHITE,
            );
        }
    });
    let primitives = context.tessellate(std::mem::take(&mut output.shapes), output.pixels_per_point);
    let mut buffers = MeshBuffers::new();
    MeshFlattener::flatten(
        &primitives,
        &output.textures_delta,
        &context.tex_manager().read(),
        output.pixels_per_point,
        &mut buffers,
    );
    output.textures_delta.clear();
    buffers
}

/// A texture of 4 x 4 pixels, no two neighbours alike.
fn checks(mesh: &mut TestMesh, id: u64) {
    let at = mesh.bytes.len();
    mesh.full(id, 4, 4, WHITE);
    for (index, pixel) in mesh.bytes[at..].as_chunks_mut::<4>().0.iter_mut().enumerate() {
        *pixel = [WHITE, RED, GREEN, BLUE][(index + index / 4) % 4];
    }
}

#[test]
fn text_with_linear_sampling() {
    let mut pair = Pair::new();
    let text = egui_text();
    assert!(text.cmds.iter().all(|cmd| cmd.sampler as u8 == LINEAR));
    let layers = TestFrame { layers: vec![AmmHostLayer { owner: 0, mesh: AmmMeshView::from(&text) }] };

    let report = pair.draw(BLACK, &layers.frame());

    assert!(report.drawn > 0);
    assert_eq!(report.skipped(), 0);
    let picture = pair.assert_same("text_with_linear_sampling");
    // white glyphs on the box
    assert!(picture.iter().filter(|pixel| pixel[0] > 200 && pixel[1] > 200).count() > 500);
}

#[test]
fn nearest_sampling() {
    let mut pair = Pair::new();
    let mut mesh = TestMesh::default();
    checks(&mut mesh, TEXTURE);
    mesh.quad_with([3.0, 5.0, 250.0, 130.0], WHITE, TEXTURE, CLIP, 0, NEAREST).quad_with(
        [3.0, 135.0, 250.0, 250.0],
        WHITE,
        TEXTURE,
        CLIP,
        1,
        LINEAR,
    );
    let layers = TestFrame::new(&[(0, &mesh)]);

    let report = pair.draw(BLACK, &layers.frame());

    assert_eq!(report.drawn, 2);
    let picture = pair.assert_same("nearest_sampling");
    assert_eq!(Pair::at(&picture, 10, 10), WHITE);
    assert_eq!(Pair::at(&picture, 70, 10), RED);
}

#[test]
fn a_rounded_clip() {
    let mut pair = Pair::new();
    let mut mesh = TestMesh::default();
    mesh.full(TEXTURE, 2, 2, WHITE)
        .quad([0.0, 0.0, 256.0, 256.0], RED, TEXTURE, [10.4, 12.6, 100.5, 90.2])
        .quad([0.0, 0.0, 256.0, 256.0], GREEN, TEXTURE, [-20.0, 100.9, 60.1, 400.0])
        .quad([0.0, 0.0, 256.0, 256.0], BLUE, TEXTURE, [200.2, 200.8, 200.9, 201.0])
        // empty once cut to the target
        .quad([0.0, 0.0, 256.0, 256.0], WHITE, TEXTURE, [300.0, 0.0, 400.0, 10.0])
        .quad([0.0, 0.0, 256.0, 256.0], WHITE, TEXTURE, [f32::NAN, 0.0, 10.0, 10.0]);
    let mut layers = TestFrame::new(&[(0, &mesh)]);
    let mut clipped = egui_text();
    for cmd in &mut clipped.cmds {
        cmd.clip = [100.5, 100.5, 230.25, 180.75];
    }
    layers.layers.push(AmmHostLayer { owner: 1, mesh: AmmMeshView::from(&clipped) });

    let report = pair.draw(BLACK, &layers.frame());

    assert_eq!(report.skipped_scissor, 2);
    let picture = pair.assert_same("a_rounded_clip");
    assert_eq!(Pair::at(&picture, 10, 12), RED);
    assert_eq!(Pair::at(&picture, 9, 12), BLACK);
    assert_eq!(Pair::at(&picture, 200, 200), BLUE);
}

#[test]
fn transparent_layers() {
    let mut pair = Pair::new();
    let mut under = TestMesh::default();
    under.full(TEXTURE, 2, 2, [200, 200, 200, 200]).quad([0.0, 0.0, 180.0, 180.0], [128, 0, 0, 128], TEXTURE, CLIP);
    let mut over = TestMesh::default();
    over.full(TEXTURE, 2, 2, WHITE)
        .quad([60.0, 60.0, 256.0, 256.0], [0, 100, 0, 90], TEXTURE, CLIP)
        // a premultiplied colour with no alpha adds light
        .quad([100.0, 0.0, 140.0, 256.0], [0, 0, 77, 0], TEXTURE, CLIP);
    let layers = TestFrame::new(&[(0, &under), (AmmHostLayer::MANAGER, &over)]);

    let report = pair.draw([0, 0, 90, 90], &layers.frame());

    assert_eq!(report.drawn, 3);
    let picture = pair.assert_same("transparent_layers");
    assert_ne!(Pair::at(&picture, 80, 80), Pair::at(&picture, 30, 30));
}

#[test]
fn a_partial_texture_update() {
    let mut pair = Pair::new();
    let mut mesh = TestMesh::default();
    checks(&mut mesh, TEXTURE);
    mesh.quad_with([0.0, 0.0, 256.0, 256.0], WHITE, TEXTURE, CLIP, 0, NEAREST);
    pair.draw(BLACK, &TestFrame::new(&[(0, &mesh)]).frame());
    let before = pair.assert_same("a_partial_texture_update_before");
    let mut update = TestMesh::default();
    update.delta(TEXTURE, 0, 1, 1, 3, 2, BLACK).quad_with([0.0, 0.0, 256.0, 256.0], WHITE, TEXTURE, CLIP, 0, NEAREST);
    for (index, pixel) in update.bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        *pixel = [index as u8 * 40, 255 - index as u8 * 40, 7, 255];
    }

    pair.draw(BLACK, &TestFrame::new(&[(0, &update)]).frame());

    let after = pair.assert_same("a_partial_texture_update");
    assert_eq!(Pair::at(&after, 96, 96), [0, 255, 7, 255]);
    assert_eq!(Pair::at(&after, 224, 160), [200, 55, 7, 255]);
    assert_eq!(Pair::at(&after, 32, 96), Pair::at(&before, 32, 96));
}

#[test]
fn a_freed_and_reused_id() {
    let mut pair = Pair::new();
    let quad = |mesh: &mut TestMesh| {
        mesh.quad([0.0, 0.0, 256.0, 256.0], WHITE, TEXTURE, CLIP);
    };
    let mut first = TestMesh::default();
    first.full(TEXTURE, 2, 2, GREEN);
    quad(&mut first);
    pair.draw(BLACK, &TestFrame::new(&[(0, &first), (1, &first)]).frame());
    // the frame that frees an id still draws with it
    let mut freeing = TestMesh { freed: vec![TEXTURE], ..TestMesh::default() };
    quad(&mut freeing);
    assert_eq!(pair.draw(BLACK, &TestFrame::new(&[(0, &freeing)]).frame()).drawn, 1);
    assert_eq!(Pair::at(&pair.assert_same("a_freed_and_reused_id_freeing"), 100, 100), GREEN);
    let mut gone = TestMesh::default();
    quad(&mut gone);

    assert_eq!(pair.draw(BLACK, &TestFrame::new(&[(0, &gone)]).frame()).skipped_texture, 1);

    let mut reused = TestMesh::default();
    reused.full(TEXTURE, 4, 4, BLUE);
    quad(&mut reused);
    assert_eq!(pair.draw(BLACK, &TestFrame::new(&[(0, &reused)]).frame()).drawn, 1);
    assert_eq!(Pair::at(&pair.assert_same("a_freed_and_reused_id"), 100, 100), BLUE);

    // the textures of a freed owner slot go too
    let layers = TestFrame::new(&[(1, &gone)]);
    let frame = AmmHostFrame { freed_owners: 1 << 1, ..layers.frame() };
    assert_eq!(pair.draw(BLACK, &frame).skipped_texture, 1);
    pair.assert_same("a_freed_owner");
}

#[test]
fn the_game_picture() {
    for (case, format) in
        [("the_game_picture", DXGI_FORMAT_R8G8B8A8_UNORM), ("the_game_picture_srgb", DXGI_FORMAT_R8G8B8A8_UNORM_SRGB)]
    {
        let mut pair = Pair::new();
        let mut game = TestMesh::default();
        checks(&mut game, TEXTURE);
        game.quad_with([0.0, 0.0, 256.0, 256.0], [180, 120, 90, 255], TEXTURE, CLIP, 0, LINEAR);
        pair.draw(BLACK, &TestFrame::new(&[(0, &game)]).frame());
        let back_buffer = pair.assert_same(case);
        pair.copy_to_picture(format);
        let mut mesh = TestMesh::default();
        for (rect, sampler) in [([0.0, 0.0, 128.0, 128.0], NEAREST), ([100.0, 100.0, 256.0, 256.0], LINEAR)] {
            mesh.quad_with(rect, WHITE, AMM_HOST_GAME_PICTURE_TEXTURE, CLIP, SHADER_PICTURE, sampler);
        }

        let report = pair.draw(BLACK, &TestFrame::new(&[(0, &mesh)]).frame());

        assert_eq!(report.drawn, 2);
        let picture = pair.assert_same(case);
        // half size: the pixel at (10, 10) shows the back buffer at (21, 21), with its bytes unchanged
        assert_eq!(Pair::at(&picture, 10, 10), Pair::at(&back_buffer, 21, 21));
    }
}

#[test]
fn unknown_texture_shader_or_sampler_skips_only_that_command() {
    let mut pair = Pair::new();
    let mut mesh = TestMesh::default();
    mesh.full(TEXTURE, 2, 2, WHITE)
        .quad_with([0.0, 0.0, 40.0, 40.0], RED, 99, CLIP, 0, LINEAR)
        .quad_with([40.0, 0.0, 80.0, 40.0], RED, TEXTURE, CLIP, 7, LINEAR)
        .quad_with([80.0, 0.0, 120.0, 40.0], RED, TEXTURE, CLIP, 0, 9)
        .quad_with([120.0, 0.0, 160.0, 40.0], RED, AMM_HOST_GAME_PICTURE_TEXTURE, CLIP, SHADER_PICTURE, LINEAR)
        .quad_with([160.0, 0.0, 200.0, 40.0], RED, TEXTURE, CLIP, 0, LINEAR)
        .quad_with([200.0, 0.0, 240.0, 40.0], RED, TEXTURE, CLIP, 0, LINEAR);
    // the last command reaches past the mesh
    mesh.cmds[5].index_count = 600;

    let report = pair.draw(BLACK, &TestFrame::new(&[(0, &mesh)]).frame());

    assert_eq!(
        report,
        DrawReport { drawn: 1, skipped_texture: 2, skipped_pipeline: 2, skipped_range: 1, ..Default::default() }
    );
    let picture = pair.assert_same("unknown_texture_shader_or_sampler");
    assert_eq!(Pair::at(&picture, 180, 20), RED);
    assert_eq!(Pair::at(&picture, 20, 20), BLACK);
}

#[test]
fn geometry_past_the_buffer_cap_is_dropped_by_both() {
    let mut pair = Pair::new();
    let mut mesh = TestMesh::default();
    mesh.full(TEXTURE, 2, 2, WHITE).quad([0.0, 0.0, 256.0, 256.0], RED, TEXTURE, CLIP);
    mesh.indices.resize(16 * 1024 * 1024 + 1, 0);

    let report = pair.draw(BLACK, &TestFrame::new(&[(0, &mesh)]).frame());

    assert!(report.geometry_dropped);
    assert_eq!(report.drawn, 0);
    let picture = pair.assert_same("geometry_past_the_buffer_cap");
    assert_eq!(Pair::at(&picture, 128, 128), BLACK);
}

// the fake loader has no back buffer and refuses the copy, after the barriers round it are recorded
#[test]
fn a_refused_back_buffer_copy_leaves_the_game_picture_undrawn() {
    let target = WarpD3d12Target::new();
    let fake = FakeGame::new();
    fake.offer::<FramePresent>();
    fake.offer_area(Area::OVERLAY_SURFACE);
    fake.offer_surface_d3d12();
    let frame = target.frame(1, 0);
    fake.set_prepared_d3d12(AmmlD3d12Surface {
        size: AmmlD3d12Surface::SIZE_V1,
        version: 1,
        width: frame.width,
        height: frame.height,
        format: frame.format,
        _reserved: 0,
        device_epoch: 1,
        device: target.device.as_raw(),
        list: target.list.as_raw(),
        target: frame.target.ptr,
        frame: 1,
        completed: 0,
    });
    // the picture outlives the call: the list names its texture until it has run
    let picture = Arc::new(Mutex::new(D3d12GamePicture::new()));
    let seen = Arc::new(Mutex::new(None));
    let (refreshing, outcome) = (picture.clone(), seen.clone());
    let _listener = fake
        .ctx()
        .events()
        .listen::<FramePresent>(HookOrder::NORMAL, move |event, _| {
            let surface = event.surface().and_then(|surface| surface.d3d12()).unwrap();
            let mut picture = refreshing.lock().unwrap();
            let refreshed = picture.refresh(&surface);
            *outcome.lock().unwrap() =
                Some((matches!(refreshed, Err(OverlayError::Copy { .. })), picture.texture().is_none()));
        })
        .unwrap();

    fake.raise(&mut FramePresent {
        header: FakeGame::header::<FramePresent>(),
        frame_id: 1,
        sync_interval: 1,
        flags: 0,
        surface: AmmlDrawSurface {
            size: AmmlDrawSurface::SIZE_V1,
            version: 1,
            width: frame.width,
            height: frame.height,
            format: frame.format,
            wrapped: 1,
            _reserved: [0; 3],
            device_epoch: 1,
            device: std::ptr::null_mut(),
            context: std::ptr::null_mut(),
            target: std::ptr::null_mut(),
            back_buffer: std::ptr::null_mut(),
        },
    });

    assert_eq!(*seen.lock().unwrap(), Some((true, true)));
    let mut target = target;
    target.submit();
    target.assert_no_debug_errors();
}
