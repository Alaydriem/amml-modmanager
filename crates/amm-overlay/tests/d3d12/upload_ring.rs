use amm_overlay::UploadRing;
use windows::core::Interface;

use super::super::support::ref_count::RefCount;
use super::super::support::warp_d3d12_target::WarpD3d12Target;

#[test]
fn an_upload_buffer_is_not_written_while_the_gpu_uses_it() {
    let target = WarpD3d12Target::new();
    let mut ring = UploadRing::new();

    assert!(ring.begin(1, 0));
    let first = ring.write(&target.device, &[1; 16], 16).unwrap();
    assert!(ring.begin(2, 0));
    let second = ring.write(&target.device, &[2; 16], 16).unwrap();

    assert_ne!(first.buffer.as_raw(), second.buffer.as_raw());
    assert_eq!(WarpD3d12Target::bytes_of(&first.buffer, first.offset, 16), [1; 16]);

    // frame 1 is finished, frame 2 is not
    assert!(ring.begin(3, 1));
    let third = ring.write(&target.device, &[3; 16], 16).unwrap();

    assert_eq!(third.buffer.as_raw(), first.buffer.as_raw());
    assert_eq!(WarpD3d12Target::bytes_of(&second.buffer, second.offset, 16), [2; 16]);
    target.assert_no_debug_errors();
}

#[test]
fn the_buffer_of_a_dropped_frame_is_not_written_when_its_number_comes_again() {
    let target = WarpD3d12Target::new();
    let mut ring = UploadRing::new();
    assert!(ring.begin(5, 4));
    let dropped = ring.write(&target.device, &[1; 16], 16).unwrap();

    assert!(ring.begin(5, 4));
    let again = ring.write(&target.device, &[2; 16], 16).unwrap();

    assert_ne!(dropped.buffer.as_raw(), again.buffer.as_raw());
    assert_eq!(WarpD3d12Target::bytes_of(&dropped.buffer, dropped.offset, 16), [1; 16]);
    target.assert_no_debug_errors();
}

#[test]
fn writes_of_one_frame_share_a_buffer_at_aligned_places() {
    let target = WarpD3d12Target::new();
    let mut ring = UploadRing::new();
    assert!(ring.begin(1, 0));

    let short = ring.write(&target.device, &[1; 3], 16).unwrap();
    let aligned = ring.write(&target.device, &[2; 8], 512).unwrap();

    assert_eq!(short.buffer.as_raw(), aligned.buffer.as_raw());
    assert_eq!(aligned.offset, 512);
    assert_eq!(aligned.address, short.address + 512);
    target.assert_no_debug_errors();
}

#[test]
fn a_large_frame_grows_its_buffer_and_keeps_the_old_one() {
    let target = WarpD3d12Target::new();
    let mut ring = UploadRing::new();
    assert!(ring.begin(1, 0));
    let small: Vec<_> = (1..=4u8).map(|i| ring.write(&target.device, &[i; 1024], 512).unwrap()).collect();
    let pixels = vec![9u8; 4096 * 4096 * 4];

    let large = ring.write(&target.device, &pixels, 512).unwrap();

    let old = &small[0].buffer;
    assert_ne!(large.buffer.as_raw(), old.as_raw());
    for (i, span) in small.iter().enumerate() {
        assert_eq!(WarpD3d12Target::bytes_of(&span.buffer, span.offset, 1024), [i as u8 + 1; 1024]);
    }
    assert_eq!(WarpD3d12Target::bytes_of(&large.buffer, large.offset, pixels.len()), pixels);
    let held = RefCount::of(old);

    // frame 1 is still in flight: the ring keeps the old buffer
    assert!(ring.begin(2, 0));
    assert_eq!(RefCount::of(old), held);
    // and lets it go once the GPU has finished the frame
    assert!(ring.begin(3, 1));
    assert_eq!(RefCount::of(old), held - 1);

    // the buffer keeps its new size
    let again = ring.write(&target.device, &pixels, 512).unwrap();
    assert_eq!(again.buffer.as_raw(), large.buffer.as_raw());
    target.assert_no_debug_errors();
}

#[test]
fn a_grown_buffer_holds_the_same_frame_again_with_its_alignment_gaps() {
    let target = WarpD3d12Target::new();
    let mut ring = UploadRing::new();
    // with the 512 bytes the second write starts at, the two end past the third 64 KiB granule after 3 MiB
    let large = vec![7u8; (3 << 20) - 1];
    assert!(ring.begin(1, 0));
    ring.write(&target.device, &[1], 1).unwrap();
    let first = ring.write(&target.device, &large, 512).unwrap();

    assert!(ring.begin(2, 1));
    ring.write(&target.device, &[1], 1).unwrap();
    let second = ring.write(&target.device, &large, 512).unwrap();

    assert_eq!(second.buffer.as_raw(), first.buffer.as_raw());
    target.assert_no_debug_errors();
}

#[test]
fn eight_busy_buffers_give_no_ninth() {
    let target = WarpD3d12Target::new();
    let mut ring = UploadRing::new();
    for frame in 1..=UploadRing::MAX_BUFFERS as u64 {
        assert!(ring.begin(frame, 0));
        ring.write(&target.device, &[0; 16], 16).unwrap();
    }

    assert!(!ring.begin(9, 0));
    assert!(ring.write(&target.device, &[0; 16], 16).is_err());

    assert!(ring.begin(9, 1));
    assert!(ring.write(&target.device, &[0; 16], 16).is_ok());
    target.assert_no_debug_errors();
}
