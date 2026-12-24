//! The steady-state frame path of the host, counted with a global allocator that counts the frame thread only, so
//! the host's own background threads (I/O, log writers) cannot add to a measurement. This target is its own binary,
//! so the allocator does not touch any other test.
#![allow(unsafe_code)]

#[path = "../benches/support/warp_d3d12.rs"]
mod warp_d3d12;
mod zero_alloc_support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use amm_bench::fixtures::{BenchHost, DrawFrames, EguiProbe, PanelRig};
use amm_ffi::types::AmmHostFrameInput;
use amm_overlay::SurfaceRenderer;
use amml_api::amml_abi::{AmmlDrawSurface, FramePresent};
use amml_api::testing::FakeGame;
use amml_api::{Area, FramePresentExt, HookOrder};
use warp_d3d12::WarpD3d12;
use zero_alloc_support::ThreadAlloc;

#[global_allocator]
static GLOBAL: ThreadAlloc = ThreadAlloc;

const CLIENTS: usize = 4;
const TWO_LAYER_CLIENTS: usize = 2;
const VERTICES_PER_CLIENT: usize = 10_000;
const WARMUP_FRAMES: u64 = 16;
const MEASURED_FRAMES: u64 = 1_000;
const FRAME_STEP_MS: u64 = 16;

#[test]
fn four_clients_of_ten_thousand_vertices_allocate_nothing_in_a_steady_frame() {
    let host = BenchHost::with_overlay_clients(CLIENTS, VERTICES_PER_CLIENT);
    let mut now_ms = 0;
    for _ in 0..WARMUP_FRAMES {
        now_ms += FRAME_STEP_MS;
        host.frame(now_ms);
    }

    let start = ThreadAlloc::current();
    let mut layers = 0;
    for _ in 0..MEASURED_FRAMES {
        now_ms += FRAME_STEP_MS;
        layers = host.frame(now_ms).layer_count;
    }
    let change = ThreadAlloc::since(start);

    assert_eq!(layers as usize, CLIENTS);
    assert_eq!(host.vertices_per_frame(), CLIENTS * VERTICES_PER_CLIENT);
    assert_eq!(
        (change.allocations, change.reallocations, change.bytes_allocated),
        (0, 0, 0),
        "{MEASURED_FRAMES} steady frames allocated"
    );
}

#[test]
fn two_clients_with_hud_and_overlay_layers_allocate_nothing_in_a_steady_frame() {
    let host = BenchHost::with_two_layer_clients(TWO_LAYER_CLIENTS, VERTICES_PER_CLIENT);
    let mut now_ms = 0;
    for _ in 0..WARMUP_FRAMES {
        now_ms += FRAME_STEP_MS;
        host.frame(now_ms);
    }

    let start = ThreadAlloc::current();
    let mut layers = 0;
    for _ in 0..MEASURED_FRAMES {
        now_ms += FRAME_STEP_MS;
        layers = host.frame(now_ms).layer_count;
    }
    let change = ThreadAlloc::since(start);

    assert_eq!(layers as usize, 2 * TWO_LAYER_CLIENTS);
    assert_eq!(
        (change.allocations, change.reallocations, change.bytes_allocated),
        (0, 0, 0),
        "{MEASURED_FRAMES} steady two-layer frames allocated"
    );
}

#[test]
fn one_egui_client_pass_allocation_count_is_reported() {
    let probe = EguiProbe::new();
    let mut now_ms = 0;
    for _ in 0..WARMUP_FRAMES {
        now_ms += FRAME_STEP_MS;
        probe.host().frame(now_ms);
    }

    let start = ThreadAlloc::current();
    for _ in 0..MEASURED_FRAMES {
        now_ms += FRAME_STEP_MS;
        probe.host().frame(now_ms);
    }
    let change = ThreadAlloc::since(start);

    let per_frame = change.allocations as f64 / MEASURED_FRAMES as f64;
    eprintln!(
        "egui pass, trivial handler: {} allocations, {} reallocations, {} bytes over {MEASURED_FRAMES} frames \
         ({per_frame:.1} allocations per frame)",
        change.allocations, change.reallocations, change.bytes_allocated
    );
    assert!(change.allocations > 0, "the egui client pass is expected to allocate, the probe measured nothing");
}

#[test]
fn a_world_draw_client_without_a_frame_callback_allocates_nothing_in_a_steady_frame() {
    let host = BenchHost::with_world_draw_client_without_frame();
    let mut now_ms = 0;
    for _ in 0..WARMUP_FRAMES {
        now_ms += FRAME_STEP_MS;
        host.frame(now_ms);
    }

    let start = ThreadAlloc::current();
    let mut layers = u32::MAX;
    for _ in 0..MEASURED_FRAMES {
        now_ms += FRAME_STEP_MS;
        layers = host.frame(now_ms).layer_count;
    }
    let change = ThreadAlloc::since(start);

    assert_eq!(layers, 0);
    assert_eq!(
        (change.allocations, change.reallocations, change.bytes_allocated),
        (0, 0, 0),
        "{MEASURED_FRAMES} steady frames without a frame callback allocated"
    );
}

const PANEL_FRAMES: u64 = 200;
// Allocations a steady frame adds for four mod icons. A shape on another texture id starts its own egui mesh with
// its own vectors; the icon brush is shared, not built per frame. Measured: 274 with four icons, 264 without.
const ICON_FRAME_ALLOCATIONS: usize = 10;

// The allocations of each of `PANEL_FRAMES` passes of `rig`, after the warm-up.
struct PanelCounts;

impl PanelCounts {
    fn per_frame(rig: &mut PanelRig) -> Vec<usize> {
        rig.run(WARMUP_FRAMES);
        let mut counts = Vec::with_capacity(PANEL_FRAMES as usize);
        for _ in 0..PANEL_FRAMES {
            let start = ThreadAlloc::current();
            rig.run(1);
            counts.push(ThreadAlloc::since(start).allocations);
        }
        counts
    }
}

#[test]
fn panel_frames_with_steady_icons_allocate_a_constant_amount_per_frame() {
    let mut without = PanelRig::new();
    let mut with = PanelRig::new();
    with.set_icons();

    let a = PanelCounts::per_frame(&mut without);
    let b = PanelCounts::per_frame(&mut with);

    eprintln!("panel allocations per frame: without icons {}, with icons {}", a[0], b[0]);
    // The icon textures are synced once; a steady frame draws them with the same work every pass, so the count
    // per frame does not move and does not grow with the frames run.
    assert!(a.iter().all(|count| *count == a[0]), "panel frames without icons vary: {a:?}");
    assert!(b.iter().all(|count| *count == b[0]), "panel frames with icons vary: {b:?}");
    assert!(
        b[0] <= a[0] + ICON_FRAME_ALLOCATIONS,
        "four icons cost more allocations per frame than allowed: {} with icons, {} without, {ICON_FRAME_ALLOCATIONS} allowed",
        b[0],
        a[0]
    );
}

#[test]
fn a_steady_d3d12_frame_is_zero_alloc() {
    let mut warp = WarpD3d12::new(DrawFrames::WIDTH, DrawFrames::HEIGHT);
    let fake = FakeGame::new();
    fake.offer::<FramePresent>();
    fake.offer_area(Area::OVERLAY_SURFACE);
    fake.offer_surface_d3d12();
    let host: &'static DrawFrames = Box::leak(Box::new(DrawFrames::new()));
    let mut renderer = SurfaceRenderer::new(host);
    let measuring = Arc::new(AtomicBool::new(false));
    let drawn = Arc::new(AtomicUsize::new(0));
    let counts: Arc<[AtomicUsize; 3]> = Arc::default();
    let (on, seen, total) = (Arc::clone(&measuring), Arc::clone(&drawn), Arc::clone(&counts));
    let listener = fake.ctx().events().listen::<FramePresent>(HookOrder::NORMAL, move |event, _| {
        let Some(surface) = event.surface() else {
            return;
        };
        let size = surface.size();
        let input = AmmHostFrameInput {
            width: size.width,
            height: size.height,
            pixels_per_point: 1.0,
            time_secs: 0.0,
            now_ms: 0,
            menu_screen: 0,
            format: surface.format(),
            client_width: size.width,
            client_height: size.height,
        };
        let start = ThreadAlloc::current();
        let report = renderer.draw_mods(&surface, &input).and(renderer.draw_manager(&surface));
        let change = ThreadAlloc::since(start);
        seen.store(report.drawn as usize, Ordering::Relaxed);
        if on.load(Ordering::Relaxed) {
            total[0].fetch_add(change.allocations, Ordering::Relaxed);
            total[1].fetch_add(change.reallocations, Ordering::Relaxed);
            total[2].fetch_add(change.bytes_allocated, Ordering::Relaxed);
        }
    });
    assert!(listener.is_ok());
    let present = |warp: &mut WarpD3d12| {
        let lent = warp.lent();
        fake.set_prepared_d3d12(lent);
        fake.raise(&mut FramePresent {
            header: FakeGame::header::<FramePresent>(),
            frame_id: lent.frame,
            sync_interval: 1,
            flags: 0,
            surface: AmmlDrawSurface {
                size: AmmlDrawSurface::SIZE_V1,
                version: 1,
                width: lent.width,
                height: lent.height,
                format: lent.format,
                wrapped: 1,
                _reserved: [0; 3],
                device_epoch: lent.device_epoch,
                device: std::ptr::null_mut(),
                context: std::ptr::null_mut(),
                target: std::ptr::null_mut(),
                back_buffer: std::ptr::null_mut(),
            },
        });
        warp.submit();
    };
    let started = Instant::now();
    while drawn.load(Ordering::Relaxed) == 0 {
        assert!(started.elapsed() < Duration::from_secs(20), "the pipelines did not come");
        present(&mut warp);
        std::thread::sleep(Duration::from_millis(1));
    }
    for _ in 0..WARMUP_FRAMES {
        present(&mut warp);
    }
    let skipped = host.skipped();
    let lists = fake.prepare_d3d12_calls();

    measuring.store(true, Ordering::Relaxed);
    for _ in 0..MEASURED_FRAMES {
        drawn.store(0, Ordering::Relaxed);
        present(&mut warp);
        assert_eq!(drawn.load(Ordering::Relaxed), DrawFrames::LAYERS);
    }

    let [allocations, reallocations, bytes] = [0, 1, 2].map(|index| counts[index].load(Ordering::Relaxed));
    eprintln!(
        "d3d12 frame: {allocations} allocations, {reallocations} reallocations, {bytes} bytes over \
         {MEASURED_FRAMES} steady frames"
    );
    assert_eq!(host.skipped(), skipped);
    // each frame's two passes take the list from the loader
    assert_eq!(fake.prepare_d3d12_calls() - lists, MEASURED_FRAMES as u32);
    assert_eq!((allocations, reallocations, bytes), (0, 0, 0), "{MEASURED_FRAMES} steady D3D12 frames allocated");
}
