use amm_overlay::D3d12GamePicture;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R32_UINT, DXGI_FORMAT_UNKNOWN};

use super::super::support::ref_count::RefCount;
use super::super::support::warp_d3d12_target::WarpD3d12Target;

#[test]
fn a_replaced_picture_lives_until_the_gpu_has_finished_the_frame() {
    let target = WarpD3d12Target::new();
    let mut picture = D3d12GamePicture::new();
    let first = picture.prepare(&target.frame(1, 0)).unwrap().clone();
    picture.set_copied(true);
    assert_eq!(picture.prepare(&target.frame(2, 0)).unwrap(), &first);
    assert!(picture.texture().is_some());
    let held = RefCount::of(&first);
    let mut narrower = target.frame(2, 0);
    narrower.width = 32;

    let second = picture.prepare(&narrower).unwrap().clone();

    assert_ne!(first, second);
    // a remade texture holds no copy yet, and frame 2 is not finished
    assert!(picture.texture().is_none());
    assert_eq!(RefCount::of(&first), held);
    narrower.frame = 3;
    narrower.completed = 2;
    picture.prepare(&narrower).unwrap();
    assert_eq!(RefCount::of(&first), held - 1);
    target.assert_no_debug_errors();
}

#[test]
fn a_surface_that_cannot_be_pictured_leaves_no_picture_to_draw() {
    let target = WarpD3d12Target::new();
    let mut picture = D3d12GamePicture::new();
    picture.prepare(&target.frame(1, 0)).unwrap();
    picture.set_copied(true);

    for (width, format) in [(64, DXGI_FORMAT_UNKNOWN), (64, DXGI_FORMAT_R32_UINT), (0, DXGI_FORMAT_UNKNOWN)] {
        let mut frame = target.frame(2, 1);
        (frame.width, frame.format) = (width, format.0 as u32);
        assert!(picture.prepare(&frame).is_err());
    }

    assert!(picture.texture().is_none());
    target.assert_no_debug_errors();
}
