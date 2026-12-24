use std::hint::black_box;
use std::time::{Duration, Instant};

use amm_bench::fixtures::{DrawFrames, WarpD3d11};
use amm_overlay::{D3d12LayerRenderer, LayerRenderer};
use criterion::{Criterion, criterion_group, criterion_main};

#[path = "support/warp_d3d12.rs"]
mod warp_d3d12;
use warp_d3d12::WarpD3d12;

// The CPU time one steady frame of each renderer takes on the render thread: the once-per-frame part and the draw of
// every layer. The GPU runs the work outside the measured time. Both draw the same frame.

fn draw(c: &mut Criterion) {
    let frames = DrawFrames::new();
    let mut group = c.benchmark_group("draw_4_layers_x_10k_vertices");
    group.sample_size(20).warm_up_time(Duration::from_millis(200)).measurement_time(Duration::from_secs(1));
    let size = (DrawFrames::WIDTH, DrawFrames::HEIGHT);

    let warp = WarpD3d11::new(size.0, size.1);
    let mut renderer = LayerRenderer::new(warp.device()).unwrap_or_else(|error| panic!("D3D11 renderer: {error}"));
    // SAFETY: the frame and its arrays live in `frames` for the whole run
    unsafe {
        renderer.begin_frame(frames.first());
        renderer.draw(warp.context(), warp.view(), size, frames.first(), 0..DrawFrames::LAYERS);
    }
    group.bench_function("d3d11", |b| {
        b.iter_custom(|iterations| {
            let mut total = Duration::ZERO;
            for _ in 0..iterations {
                let start = Instant::now();
                // SAFETY: as above
                unsafe {
                    renderer.begin_frame(black_box(frames.steady()));
                    let report =
                        renderer.draw(warp.context(), warp.view(), size, frames.steady(), 0..DrawFrames::LAYERS);
                    black_box(report);
                }
                total += start.elapsed();
                warp.finish();
            }
            total
        })
    });

    let mut warp = WarpD3d12::new(size.0, size.1);
    let mut renderer = D3d12LayerRenderer::new();
    let started = Instant::now();
    while !renderer.ready(&warp.target()) {
        assert!(started.elapsed() < Duration::from_secs(20), "no D3D12 pipelines");
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut record = |warp: &WarpD3d12, frame| {
        let target = warp.target();
        // SAFETY: the frame and its arrays live in `frames` for the whole run, and the target is of the open list
        let report = unsafe {
            renderer
                .begin_frame(&target, frame)
                .and_then(|()| renderer.draw(&target, frame, 0..DrawFrames::LAYERS, None))
        };
        report.unwrap_or_else(|error| panic!("D3D12 draw: {error}"))
    };
    assert_eq!(record(&warp, frames.first()).drawn as usize, DrawFrames::LAYERS);
    warp.submit();
    group.bench_function("d3d12", |b| {
        b.iter_custom(|iterations| {
            let mut total = Duration::ZERO;
            for _ in 0..iterations {
                let start = Instant::now();
                black_box(record(&warp, black_box(frames.steady())));
                total += start.elapsed();
                warp.submit();
            }
            total
        })
    });
    group.finish();
}

criterion_group!(benches, draw);
criterion_main!(benches);
