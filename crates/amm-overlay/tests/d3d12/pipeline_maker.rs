use std::time::{Duration, Instant};

use amm_overlay::PipelineMaker;
use windows::Win32::Graphics::Direct3D12::{ID3D12Device, ID3D12Device5};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_R8G8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R10G10B10A2_UNORM,
    DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R16G16B16A16_UNORM, DXGI_FORMAT_R32G32B32A32_FLOAT,
};
use windows::core::Interface;

use super::super::support::pipeline_gate::PipelineGate;
use super::super::support::ref_count::RefCount;
use super::super::support::warp_d3d12_target::WarpD3d12Target;

const RGBA: u32 = DXGI_FORMAT_R8G8B8A8_UNORM.0 as u32;
const BGRA: u32 = DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32;

/// Asks each frame, as a renderer does, until `done` or 20 s passed.
fn until(maker: &mut PipelineMaker, device: &ID3D12Device, format: u32, done: impl Fn(&mut PipelineMaker) -> bool) {
    let started = Instant::now();
    while !done(maker) {
        assert!(started.elapsed() < Duration::from_secs(20), "the maker did not finish");
        maker.ask(device, format);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn pipelines_are_made_on_another_thread() {
    let target = WarpD3d12Target::new();
    let gate = PipelineGate::new();
    gate.close();
    let mut maker = gate.maker();

    let asked = Instant::now();
    maker.ask(&target.device, RGBA);
    let waited = asked.elapsed();

    // an ask that makes them itself takes as long as the gate holds it
    assert!(waited < Duration::from_secs(1), "{waited:?}");
    assert!(maker.ready(RGBA).is_none());
    gate.open();
    until(&mut maker, &target.device, RGBA, |maker| maker.ready(RGBA).is_some());
    assert_eq!(maker.ready(RGBA).unwrap().format(), RGBA);
    assert!(!maker.failed());
    target.assert_no_debug_errors();
}

#[test]
fn pipelines_of_another_format_are_not_given() {
    let target = WarpD3d12Target::new();
    let mut maker = PipelineMaker::new();
    until(&mut maker, &target.device, RGBA, |maker| maker.ready(RGBA).is_some());

    assert!(maker.ready(BGRA).is_none());
    until(&mut maker, &target.device, BGRA, |maker| maker.ready(BGRA).is_some());
    assert_eq!(maker.ready(BGRA).unwrap().format(), BGRA);
    assert_eq!(maker.ready(RGBA).unwrap().format(), RGBA);
    target.assert_no_debug_errors();
}

#[test]
fn a_ninth_format_is_not_made() {
    let target = WarpD3d12Target::new();
    let mut maker = PipelineMaker::new();
    let formats: [DXGI_FORMAT; 9] = [
        DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
        DXGI_FORMAT_B8G8R8A8_UNORM,
        DXGI_FORMAT_B8G8R8A8_UNORM_SRGB,
        DXGI_FORMAT_R10G10B10A2_UNORM,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R16G16B16A16_UNORM,
        DXGI_FORMAT_R32G32B32A32_FLOAT,
        DXGI_FORMAT_R8G8_UNORM,
    ];
    for format in &formats[..PipelineMaker::MAX_FORMATS] {
        let format = format.0 as u32;
        until(&mut maker, &target.device, format, |maker| maker.ready(format).is_some());
    }
    let ninth = formats[8].0 as u32;

    for _ in 0..200 {
        maker.ask(&target.device, ninth);
        std::thread::sleep(Duration::from_millis(1));
    }

    assert!(maker.ready(ninth).is_none());
    assert!(maker.ready(RGBA).is_some());
    assert!(!maker.failed());
    target.assert_no_debug_errors();
}

#[test]
fn a_device_that_cannot_make_pipelines_marks_the_maker_failed() {
    let target = WarpD3d12Target::new();
    // SAFETY: the device is live; after this every creation on it fails
    unsafe { target.device.cast::<ID3D12Device5>().unwrap().RemoveDevice() };
    let mut maker = PipelineMaker::new();

    until(&mut maker, &target.device, RGBA, |maker| {
        maker.ready(RGBA);
        maker.failed()
    });

    assert!(maker.ready(RGBA).is_none());
    target.assert_no_debug_errors();
}

#[test]
fn released_pipelines_are_gone_until_asked_for_again() {
    let target = WarpD3d12Target::new();
    let mut maker = PipelineMaker::new();
    until(&mut maker, &target.device, RGBA, |maker| maker.ready(RGBA).is_some());
    maker.ask(&target.device, BGRA);

    maker.release();

    assert!(maker.ready(RGBA).is_none());
    // what was asked for before the release never shows up
    std::thread::sleep(Duration::from_millis(100));
    assert!(maker.ready(BGRA).is_none());
    until(&mut maker, &target.device, RGBA, |maker| maker.ready(RGBA).is_some());
    target.assert_no_debug_errors();
}

#[test]
fn a_dropped_maker_ends_its_thread() {
    let target = WarpD3d12Target::new();
    let held = RefCount::of(&target.device);
    let mut maker = PipelineMaker::new();
    maker.ask(&target.device, RGBA);
    maker.ask(&target.device, BGRA);

    drop(maker);

    // the thread held the device and what it made on it: all of it is gone when the drop returns
    assert_eq!(RefCount::of(&target.device), held);
    target.assert_no_debug_errors();
}
