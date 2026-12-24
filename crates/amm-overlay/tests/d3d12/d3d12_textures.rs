use std::time::{Duration, Instant};

use amm_abi::types::{AmmSamplerKind, AmmTextureDelta};
use amm_ffi::types::AmmHostLayer;
use amm_overlay::{D3d12Pipelines, D3d12Textures, DescriptorSlots, PipelineMaker, TextureRules, UploadRing};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM;
use windows::core::Interface;

use super::super::support::TestMesh;
use super::super::support::ref_count::RefCount;
use super::super::support::warp_d3d12_target::WarpD3d12Target;

const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const RED: [u8; 4] = [255, 0, 0, 255];

/// The textures and uploads of one renderer on a WARP target, driven one frame at a time.
struct Rig {
    target: WarpD3d12Target,
    uploads: UploadRing,
    textures: D3d12Textures,
    maker: PipelineMaker,
    frame: u64,
    completed: u64,
}

impl Rig {
    fn new() -> Self {
        let target = WarpD3d12Target::new();
        let textures = D3d12Textures::new(&target.device).unwrap();
        Self { target, uploads: UploadRing::new(), textures, maker: PipelineMaker::new(), frame: 0, completed: 0 }
    }

    /// Starts frame `frame` with `completed` as the last one the GPU has finished.
    fn begin(&mut self, frame: u64, completed: u64) {
        self.frame = frame;
        self.completed = completed;
        self.uploads.begin(frame, completed);
        self.textures.begin(frame, completed);
    }

    fn apply(&mut self, owner: u8, mesh: &TestMesh) -> bool {
        let frame = self.target.frame(self.frame, self.completed);
        self.textures.apply(&frame, &mut self.uploads, owner, &mesh.deltas, &mesh.bytes).is_ok()
    }

    fn full(&mut self, id: u64, side: u32, rgba: [u8; 4]) {
        let mut mesh = TestMesh::default();
        mesh.full(id, side, side, rgba);
        assert!(self.apply(0, &mesh));
    }

    /// Draws `owner`'s texture `id` over the target and gives the pixel at `x`, `y`.
    fn drawn(&mut self, owner: u8, id: u64, x: u32, y: u32) -> [u8; 4] {
        let format = DXGI_FORMAT_R8G8B8A8_UNORM.0 as u32;
        let started = Instant::now();
        while self.maker.ready(format).is_none() {
            assert!(!self.maker.failed() && started.elapsed() < Duration::from_secs(20), "no pipelines");
            self.maker.ask(&self.target.device, format);
            std::thread::sleep(Duration::from_millis(1));
        }
        let pipelines: &D3d12Pipelines = self.maker.ready(format).unwrap();
        let texture = self.textures.find(owner, id).unwrap();
        self.target.draw_texture(pipelines, self.textures.heap(), texture, AmmSamplerKind::Nearest);
        self.target.pixel(x, y)
    }
}

#[test]
fn a_freed_texture_and_its_descriptor_live_until_completed() {
    let mut rig = Rig::new();
    rig.begin(1, 0);
    rig.full(1, 2, GREEN);
    rig.target.submit();
    rig.begin(2, 1);
    let descriptor = rig.textures.find(0, 1).unwrap();
    let resource = rig.textures.resource(0, 1).unwrap().clone();
    let held = RefCount::of(&resource);

    rig.textures.free(0, &[1]);

    assert!(rig.textures.find(0, 1).is_none());
    assert_eq!(RefCount::of(&resource), held);
    rig.begin(3, 1);
    assert_eq!(RefCount::of(&resource), held);
    rig.full(2, 2, BLUE);
    assert_ne!(rig.textures.find(0, 2).unwrap().ptr, descriptor.ptr);

    rig.target.submit();
    rig.begin(4, 2);
    assert_eq!(RefCount::of(&resource), held - 1);
    rig.full(3, 2, BLUE);
    assert_eq!(rig.textures.find(0, 3).unwrap().ptr, descriptor.ptr);
    rig.target.submit();
    rig.target.assert_no_debug_errors();
}

#[test]
fn a_texture_freed_in_a_dropped_frame_waits_for_the_frame_that_takes_its_number() {
    let mut rig = Rig::new();
    rig.begin(1, 0);
    rig.full(1, 2, GREEN);
    rig.target.submit();
    rig.begin(2, 1);
    let resource = rig.textures.resource(0, 1).unwrap().clone();
    let held = RefCount::of(&resource);
    rig.textures.free(0, &[1]);

    rig.begin(2, 1);

    assert_eq!(RefCount::of(&resource), held);
    rig.begin(3, 2);
    assert_eq!(RefCount::of(&resource), held - 1);
    rig.target.assert_no_debug_errors();
}

#[test]
fn a_reused_id_shows_the_new_pixels() {
    let mut rig = Rig::new();
    rig.begin(1, 0);
    rig.full(1, 2, GREEN);
    assert_eq!(rig.drawn(0, 1, 32, 32), GREEN);

    rig.begin(2, 1);
    rig.textures.free(0, &[1]);
    rig.full(1, 2, BLUE);
    assert_eq!(rig.drawn(0, 1, 32, 32), BLUE);

    // a full delta for an id that is held replaces the texture, also with another size
    rig.begin(3, 2);
    rig.full(1, 4, RED);
    assert_eq!(rig.drawn(0, 1, 32, 32), RED);
    assert_eq!(rig.textures.len(), 1);
    rig.target.assert_no_debug_errors();
}

#[test]
fn a_full_update_of_the_same_size_keeps_the_resource() {
    let mut rig = Rig::new();
    rig.begin(1, 0);
    rig.full(1, 2, GREEN);
    rig.target.submit();
    rig.begin(2, 1);
    let resource = rig.textures.resource(0, 1).unwrap().clone();
    let descriptor = rig.textures.find(0, 1).unwrap();

    rig.full(1, 2, BLUE);

    assert_eq!(rig.textures.resource(0, 1).unwrap().as_raw(), resource.as_raw());
    assert_eq!(rig.textures.find(0, 1).unwrap().ptr, descriptor.ptr);
    assert_eq!(rig.textures.len(), 1);
    rig.target.submit();
    rig.target.assert_no_debug_errors();
}

#[test]
fn a_second_full_update_of_the_same_size_replaces_every_pixel() {
    // 16 texels on a side: a row is shorter than the pitch of a copy, and each texel covers 4 x 4 pixels
    const SIDE: u32 = 16;
    let texel = |x: u32, y: u32| [(x * 16) as u8, (y * 16) as u8, 200, 255];
    let mut rig = Rig::new();
    rig.begin(1, 0);
    rig.full(1, SIDE, GREEN);
    assert_eq!(rig.drawn(0, 1, 32, 32), GREEN);
    rig.begin(2, 1);
    let mut mesh = TestMesh::default();
    mesh.full(1, SIDE, SIDE, RED);
    for (index, pixel) in (0u32..).zip(mesh.bytes.as_chunks_mut::<4>().0) {
        *pixel = texel(index % SIDE, index / SIDE);
    }

    assert!(rig.apply(0, &mesh));

    rig.drawn(0, 1, 0, 0);
    let scale = WarpD3d12Target::SIZE / SIDE;
    let expected: Vec<[u8; 4]> = (0..WarpD3d12Target::SIZE)
        .flat_map(|y| (0..WarpD3d12Target::SIZE).map(move |x| texel(x / scale, y / scale)))
        .collect();
    // `drawn` has submitted the draw, so the target still holds it
    assert_eq!(rig.target.pixels(), expected);
    rig.target.assert_no_debug_errors();
}

#[test]
fn a_full_update_of_another_size_makes_a_new_resource() {
    let mut rig = Rig::new();
    rig.begin(1, 0);
    rig.full(1, 2, GREEN);
    rig.target.submit();
    rig.begin(2, 1);
    let resource = rig.textures.resource(0, 1).unwrap().clone();
    let descriptor = rig.textures.find(0, 1).unwrap();
    let held = RefCount::of(&resource);

    rig.full(1, 4, BLUE);

    assert_ne!(rig.textures.resource(0, 1).unwrap().as_raw(), resource.as_raw());
    assert_ne!(rig.textures.find(0, 1).unwrap().ptr, descriptor.ptr);
    assert_eq!(rig.textures.len(), 1);
    assert_eq!(RefCount::of(&resource), held);
    rig.target.submit();
    rig.begin(3, 2);
    assert_eq!(RefCount::of(&resource), held - 1);
    rig.target.assert_no_debug_errors();
}

#[test]
fn the_last_of_two_full_updates_in_one_list_wins() {
    let mut rig = Rig::new();
    rig.begin(1, 0);
    rig.full(1, 2, GREEN);
    rig.target.submit();
    rig.begin(2, 1);

    rig.full(1, 2, BLUE);
    rig.full(1, 2, RED);

    assert_eq!(rig.drawn(0, 1, 32, 32), RED);
    rig.target.assert_no_debug_errors();
}

#[test]
fn a_partial_update_changes_only_its_rectangle() {
    let mut rig = Rig::new();
    rig.begin(1, 0);
    rig.full(1, 4, GREEN);
    assert_eq!(rig.drawn(0, 1, 40, 8), GREEN);

    rig.begin(2, 1);
    let mut mesh = TestMesh::default();
    mesh.delta(1, 0, 2, 0, 2, 1, RED).delta(1, 0, 3, 3, 2, 2, BLUE).delta(9, 0, 0, 0, 1, 1, BLUE);
    // two rows below the top, each of its own colour, so a lost row offset or a wrong row pitch shows
    let rows = mesh.bytes.len();
    mesh.delta(1, 0, 0, 1, 2, 2, BLUE);
    for pixel in mesh.bytes[rows + 8..].as_chunks_mut::<4>().0 {
        *pixel = RED;
    }
    assert!(rig.apply(0, &mesh));

    // texel (2, 0) and (3, 0) cover the pixels from column 32 of the first 16 rows
    assert_eq!(rig.drawn(0, 1, 40, 8), RED);
    assert_eq!(rig.drawn(0, 1, 56, 8), RED);
    assert_eq!(rig.drawn(0, 1, 24, 8), GREEN);
    assert_eq!(rig.drawn(0, 1, 40, 24), GREEN);
    assert_eq!(rig.drawn(0, 1, 56, 56), GREEN);
    assert_eq!(rig.drawn(0, 1, 8, 24), BLUE);
    assert_eq!(rig.drawn(0, 1, 24, 24), BLUE);
    assert_eq!(rig.drawn(0, 1, 8, 40), RED);
    assert_eq!(rig.drawn(0, 1, 24, 40), RED);
    assert_eq!(rig.drawn(0, 1, 8, 8), GREEN);
    assert_eq!(rig.drawn(0, 1, 8, 56), GREEN);
    assert_eq!(rig.textures.len(), 1);
    rig.target.assert_no_debug_errors();
}

#[test]
fn a_very_large_texture_after_small_ones_is_drawn_in_that_frame() {
    let mut rig = Rig::new();
    rig.begin(1, 0);
    for id in 1..=8 {
        rig.full(id, 2, GREEN);
    }
    rig.full(9, 4096, BLUE);

    assert_eq!(rig.drawn(0, 9, 32, 32), BLUE);
    assert_eq!(rig.drawn(0, 1, 32, 32), GREEN);
    rig.target.assert_no_debug_errors();
}

#[test]
fn a_frame_without_an_upload_buffer_reports_its_lost_texture() {
    let mut rig = Rig::new();
    for frame in 1..=UploadRing::MAX_BUFFERS as u64 {
        rig.begin(frame, 0);
        rig.full(frame, 1, GREEN);
    }
    rig.begin(9, 0);
    let mut mesh = TestMesh::default();
    mesh.full(20, 1, 1, GREEN);

    assert!(!rig.apply(0, &mesh));

    assert!(rig.textures.find(0, 20).is_none());
    assert_eq!(rig.textures.len(), UploadRing::MAX_BUFFERS);
    rig.target.submit();
    rig.target.assert_no_debug_errors();
}

#[test]
fn a_replacement_without_a_free_descriptor_reports_its_lost_pixels() {
    let mut rig = Rig::new();
    let delta = |id: u64, width: u32| AmmTextureDelta {
        id,
        sampler: AmmSamplerKind::Linear as u8,
        full: 1,
        x: 0,
        y: 0,
        width,
        height: 1,
        byte_offset: 0,
        byte_len: 4 * width,
    };
    let mesh = |deltas| TestMesh { deltas, bytes: vec![255; 8], ..TestMesh::default() };
    let all = TextureRules::MAX_TEXTURES as u64;
    rig.begin(1, 0);
    // every texture, then every texture again with another size while the GPU has finished nothing: no descriptor is left
    assert!(rig.apply(AmmHostLayer::MANAGER, &mesh((0..all).map(|id| delta(id, 1)).collect())));
    assert!(rig.apply(AmmHostLayer::MANAGER, &mesh((0..all).map(|id| delta(id, 2)).collect())));
    let kept = rig.textures.find(AmmHostLayer::MANAGER, 0).unwrap().ptr;

    assert!(!rig.apply(AmmHostLayer::MANAGER, &mesh(vec![delta(0, 1)])));

    assert_eq!(rig.textures.find(AmmHostLayer::MANAGER, 0).unwrap().ptr, kept);
    rig.target.submit();
    rig.target.assert_no_debug_errors();
}

#[test]
fn freed_owners_and_dropped_textures_wait_for_the_gpu() {
    let mut rig = Rig::new();
    rig.begin(1, 0);
    let mut mesh = TestMesh::default();
    mesh.full(1, 1, 1, GREEN).full(2, 1, 1, GREEN);
    assert!(rig.apply(0, &mesh));
    assert!(rig.apply(3, &mesh));
    rig.target.submit();
    rig.begin(2, 1);
    let first = rig.textures.resource(0, 1).unwrap().clone();
    let other = rig.textures.resource(3, 1).unwrap().clone();
    let held = (RefCount::of(&first), RefCount::of(&other));
    assert_ne!(first.as_raw(), other.as_raw());

    rig.textures.free_owners(1 << 0);
    assert_eq!(rig.textures.len(), 2);
    assert!(rig.textures.find(0, 1).is_none());
    assert!(rig.textures.find(3, 1).is_some());
    rig.textures.drop_all();

    assert!(rig.textures.is_empty());
    assert_eq!((RefCount::of(&first), RefCount::of(&other)), held);
    rig.begin(3, 2);
    assert_eq!((RefCount::of(&first), RefCount::of(&other)), (held.0 - 1, held.1 - 1));
    rig.target.assert_no_debug_errors();
}

#[test]
fn mods_stop_at_the_cap_and_the_manager_keeps_its_reserve() {
    let mut rig = Rig::new();
    let mod_cap = TextureRules::MAX_TEXTURES - TextureRules::MANAGER_RESERVED;
    let delta = |id: u64| AmmTextureDelta {
        id,
        sampler: AmmSamplerKind::Linear as u8,
        full: 1,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        byte_offset: 0,
        byte_len: 4,
    };
    let mesh = |deltas| TestMesh { deltas, bytes: vec![255; 4], ..TestMesh::default() };
    rig.begin(1, 0);

    assert!(rig.apply(0, &mesh((0..mod_cap as u64).map(delta).collect())));
    assert_eq!(rig.textures.len(), mod_cap);
    assert!(rig.apply(1, &mesh(vec![delta(1)])));
    assert!(rig.textures.find(1, 1).is_none());

    // a full delta for an id the owner already holds needs no room
    assert!(rig.apply(0, &mesh(vec![delta(0)])));
    assert_eq!(rig.textures.len(), mod_cap);

    assert!(rig.apply(AmmHostLayer::MANAGER, &mesh(vec![delta(0)])));
    assert_eq!(rig.textures.len(), mod_cap + 1);
    assert!(rig.textures.find(AmmHostLayer::MANAGER, 0).is_some());
    rig.target.submit();
    rig.target.assert_no_debug_errors();
}

#[test]
fn a_full_descriptor_heap_gives_no_slot_until_one_comes_back() {
    let target = WarpD3d12Target::new();
    let mut slots = DescriptorSlots::new(&target.device, 2).unwrap();
    let first = slots.take().unwrap();
    let second = slots.take().unwrap();

    assert_ne!(first, second);
    assert_eq!(slots.take(), None);
    slots.put(first);
    assert_eq!(slots.take(), Some(first));
    target.assert_no_debug_errors();
}
