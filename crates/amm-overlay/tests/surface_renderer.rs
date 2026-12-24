use std::time::{Duration, Instant};

use amm_overlay::DrawReport;
use amml_abi::{AmmlD3d12Surface, AmmlStatus, AmmlSurfaceLoss};
use windows::Win32::Graphics::Direct3D12::ID3D12Device5;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::Interface;

use super::support::WarpTarget;
use super::support::log_capture::LogCapture;
use super::support::pipeline_gate::PipelineGate;
use super::support::ref_count::RefCount;
use super::support::rig_outcome::RigOutcome;
use super::support::surface_rig::SurfaceRig;
use super::support::test_host::TestHost;
use super::support::warp_d3d12_target::WarpD3d12Target;

const BLACK: [u8; 4] = [0, 0, 0, 255];
const MADE: &str = "overlay device objects made";
const PICTURE_FAILED: &str = "game picture copy failed, layers that draw it show nothing";

fn drawn(outcome: RigOutcome) -> DrawReport {
    match outcome {
        RigOutcome::Drawn(report) => report,
        other => panic!("expected a draw, got {other:?}"),
    }
}

#[test]
fn draw_makes_its_objects_once_per_device_epoch() {
    LogCapture::install();
    let rig = SurfaceRig::new();
    let target = WarpTarget::new();
    target.clear(BLACK);
    assert_eq!(rig.renderer().live_objects(), 0);

    let first = drawn(rig.draw(target.surface(1)));
    let made = rig.renderer().live_objects();
    let second = drawn(rig.draw(target.surface(1)));

    assert_eq!(first.drawn, 1);
    assert_eq!(second.drawn, 1);
    assert!(made > 0);
    assert_eq!(rig.renderer().live_objects(), made);
    assert_eq!(LogCapture::count(MADE), 1);
    assert_eq!(rig.host.textures_lost(), 0);
    assert_eq!(target.pixel(32, 32), TestHost::RED);
}

#[test]
fn surface_lost_releases_every_device_object() {
    let rig = SurfaceRig::new();
    let target = WarpTarget::new();
    drawn(rig.draw(target.surface(1)));
    assert!(rig.renderer().live_objects() > 0);

    rig.lose(1);

    assert_eq!(rig.renderer().live_objects(), 0);
    assert_eq!(rig.host.textures_lost(), 1);
    // a second loss with nothing held drops nothing the manager must send again
    rig.lose(1);
    assert_eq!(rig.host.textures_lost(), 1);
}

#[test]
fn a_new_device_epoch_rebuilds_the_objects() {
    LogCapture::install();
    let rig = SurfaceRig::new();
    let first = WarpTarget::new();
    drawn(rig.draw(first.surface(1)));
    rig.lose(1);
    let second = WarpTarget::new();
    second.clear(BLACK);

    let report = drawn(rig.draw(second.surface(2)));

    assert!(rig.renderer().live_objects() > 0);
    assert_eq!(LogCapture::count(MADE), 2);
    assert_eq!(report.drawn, 1);
    assert_eq!(report.skipped(), 0);
    assert!(!report.geometry_dropped);
    assert_eq!(second.pixel(32, 32), TestHost::RED);
}

#[test]
fn a_new_device_epoch_without_a_loss_drops_the_old_objects_first() {
    let rig = SurfaceRig::new();
    let first = WarpTarget::new();
    drawn(rig.draw(first.surface(1)));
    let second = WarpTarget::new();
    second.clear(BLACK);

    let report = drawn(rig.draw(second.surface(2)));

    assert_eq!(rig.host.textures_lost(), 1);
    assert_eq!(report.drawn, 1);
    assert_eq!(second.pixel(32, 32), TestHost::RED);
}

#[test]
fn draw_does_not_keep_a_back_buffer_reference() {
    let rig = SurfaceRig::new();
    let target = WarpTarget::new();
    let view_before = RefCount::of(&target.view);
    let buffer_before = RefCount::of(&target.texture);

    drawn(rig.draw(target.surface(1)));
    drawn(rig.draw(target.surface(1)));

    assert_eq!(RefCount::of(&target.view), view_before);
    assert_eq!(RefCount::of(&target.texture), buffer_before);
}

#[test]
fn game_picture_copy_needs_the_same_size_and_format() {
    let rig = SurfaceRig::new();
    let target = WarpTarget::new();
    let mut smaller = target.surface(1);
    smaller.width = WarpTarget::SIZE / 2;
    let mut unknown_format = target.surface(1);
    unknown_format.format = 0;

    let mismatched = rig.refresh_picture(smaller);
    let made = rig.renderer().live_objects();
    let unknown = rig.refresh_picture(unknown_format);

    assert!(matches!(mismatched, RigOutcome::Picture(Err(_))), "{mismatched:?}");
    assert!(matches!(unknown, RigOutcome::Picture(Err(_))), "{unknown:?}");
    // the unknown format made no texture
    assert_eq!(rig.renderer().live_objects(), made);
    // no panic: the mod still draws
    assert_eq!(drawn(rig.draw(target.surface(1))).drawn, 1);
}

#[test]
fn a_refused_picture_copy_leaves_its_commands_undrawn() {
    let rig = SurfaceRig::new();
    let target = WarpTarget::new();
    target.clear(BLACK);
    rig.host.set_picture(true);

    let report = drawn(rig.draw(target.surface(1)));

    assert_eq!(report.drawn, 0);
    assert_eq!(report.skipped_texture, 1);
    assert_eq!(target.pixel(32, 32), BLACK);
}

#[test]
fn a_frame_before_the_game_is_ready_makes_nothing() {
    let rig = SurfaceRig::new();
    let target = WarpTarget::new();
    rig.host.set_ready(false);

    let report = drawn(rig.draw(target.surface(1)));

    assert_eq!(report, DrawReport::default());
    assert_eq!(rig.renderer().live_objects(), 0);
    assert_eq!(rig.host.frames(), 0);
    assert_eq!(rig.host.skipped(), 1);
}

#[test]
fn the_manager_layers_wait_for_the_manager_pass() {
    let rig = SurfaceRig::new();
    let target = WarpTarget::new();
    target.clear(BLACK);
    rig.host.set_split(true);

    let mods = drawn(rig.draw_mods(target.surface(1)));
    let after_mods = (target.pixel(16, 32), target.pixel(48, 32));
    let manager = drawn(rig.draw_manager(target.surface(1)));

    assert_eq!(mods.drawn, 1);
    assert_eq!(after_mods, (TestHost::RED, BLACK));
    assert_eq!(manager.drawn, 1);
    assert_eq!((target.pixel(16, 32), target.pixel(48, 32)), (TestHost::RED, TestHost::BLUE));
    assert_eq!(rig.host.frames(), 1);
}

#[test]
fn a_manager_pass_without_a_mod_pass_draws_nothing() {
    let rig = SurfaceRig::new();
    let target = WarpTarget::new();
    target.clear(BLACK);
    rig.host.set_split(true);
    drawn(rig.draw_mods(target.surface(1)));
    drawn(rig.draw_manager(target.surface(1)));
    target.clear(BLACK);

    // the frame was drawn once; a second manager pass in the same present has nothing to draw
    let again = drawn(rig.draw_manager(target.surface(1)));
    rig.lose(1);
    let after_loss = drawn(rig.draw_manager(target.surface(1)));

    assert_eq!(again, DrawReport::default());
    assert_eq!(after_loss, DrawReport::default());
    assert_eq!(target.pixel(48, 32), BLACK);
    assert_eq!(rig.host.frames(), 1);
}

#[test]
fn a_host_without_a_frame_skips_it() {
    let rig = SurfaceRig::new();
    let target = WarpTarget::new();
    target.clear(BLACK);
    rig.host.set_no_frame(true);

    let report = drawn(rig.draw(target.surface(1)));

    assert_eq!(report, DrawReport::default());
    assert_eq!(rig.host.skipped(), 1);
    assert_eq!(target.pixel(32, 32), BLACK);
}

#[test]
fn a_frame_with_no_layer_never_asks_for_the_surface() {
    let target = WarpTarget::new();
    let rig = SurfaceRig::on_demand(target.surface(1));
    target.clear(BLACK);
    rig.host.set_empty(true);

    let report = drawn(rig.draw(SurfaceRig::waiting(target.surface(1))));
    drawn(rig.draw_mods(SurfaceRig::waiting(target.surface(1))));
    drawn(rig.draw_manager(SurfaceRig::waiting(target.surface(1))));

    assert_eq!(report, DrawReport::default());
    assert_eq!(rig.fake.prepare_surface_calls(), 0);
    assert_eq!(rig.host.frames(), 2);
    assert_eq!(rig.host.skipped(), 0);
    assert!(rig.renderer().live_objects() > 0);
    assert_eq!(target.pixel(32, 32), BLACK);
}

#[test]
fn a_frame_with_a_layer_asks_for_the_surface_once_and_draws() {
    let target = WarpTarget::new();
    let rig = SurfaceRig::on_demand(target.surface(1));
    target.clear(BLACK);

    let report = drawn(rig.draw(SurfaceRig::waiting(target.surface(1))));

    assert_eq!(report.drawn, 1);
    assert_eq!(rig.fake.prepare_surface_calls(), 1);
    assert_eq!(target.pixel(32, 32), TestHost::RED);
}

#[test]
fn a_frame_with_only_a_manager_layer_asks_for_the_surface_in_the_manager_pass_only() {
    let target = WarpTarget::new();
    let rig = SurfaceRig::on_demand(target.surface(1));
    rig.host.set_manager_only(true);

    drawn(rig.draw_mods(SurfaceRig::waiting(target.surface(1))));
    let after_mods = rig.fake.prepare_surface_calls();
    let manager = drawn(rig.draw_manager(SurfaceRig::waiting(target.surface(1))));

    assert_eq!(after_mods, 0);
    assert_eq!(manager.drawn, 1);
    assert_eq!(rig.fake.prepare_surface_calls(), 1);
    assert_eq!(target.pixel(48, 32), TestHost::BLUE);
}

#[test]
fn a_frame_whose_layers_draw_nothing_never_asks_for_the_surface() {
    let target = WarpTarget::new();
    let rig = SurfaceRig::on_demand(target.surface(1));
    target.clear(BLACK);
    rig.host.set_blank_layer(true);

    let report = drawn(rig.draw(SurfaceRig::waiting(target.surface(1))));

    assert_eq!(report, DrawReport::default());
    assert_eq!(rig.fake.prepare_surface_calls(), 0);
    assert_eq!(target.pixel(32, 32), BLACK);
}

const PIPELINE_ERROR: &str = "overlay pipelines could not be made, no layers are drawn";

/// A D3D12 loader over one WARP target: each `present` is the next frame, whose list is run before the call returns,
/// so the GPU has finished every frame before the next one.
struct D3d12Loader {
    // before `rig`: a failed test opens it before the drop of the renderer joins the pipeline thread
    gate: PipelineGate,
    target: WarpD3d12Target,
    rig: SurfaceRig,
    frame: u64,
    // off for a removed device, which runs no list
    runs: bool,
}

impl D3d12Loader {
    fn new() -> Self {
        let target = WarpD3d12Target::new();
        let gate = PipelineGate::new();
        let rig = SurfaceRig::d3d12(target.lent(1, 1, 0), gate.maker());
        Self { gate, target, rig, frame: 0, runs: true }
    }

    fn present(&mut self) -> DrawReport {
        self.frame += 1;
        self.present_as(self.target.lent(1, self.frame, self.frame - 1))
    }

    fn present_as(&mut self, lent: AmmlD3d12Surface) -> DrawReport {
        self.rig.fake.set_prepared_d3d12(lent);
        let report = drawn(self.rig.draw(SurfaceRig::d3d12_frame(lent)));
        if self.runs {
            self.target.submit();
        }
        report
    }

    /// A present while the loader gives no list.
    fn present_refused(&mut self) -> DrawReport {
        self.frame += 1;
        let lent = self.target.lent(1, self.frame, self.frame - 1);
        self.rig.fake.refuse_d3d12(AmmlStatus::NOT_READY);
        drawn(self.rig.draw(SurfaceRig::d3d12_frame(lent)))
    }

    /// Presents until the pipelines are ready and the host was asked for a frame.
    fn until_asked(&mut self) -> DrawReport {
        let asked = self.rig.host.frames();
        let started = Instant::now();
        loop {
            let report = self.present();
            if self.rig.host.frames() > asked {
                return report;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "the pipelines did not come");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn lists(&self) -> u32 {
        self.rig.fake.prepare_d3d12_calls()
    }
}

#[test]
fn a_d3d12_surface_is_drawn_with_d3d12() {
    let mut loader = D3d12Loader::new();
    loader.target.clear(BLACK);

    let report = loader.until_asked();

    assert_eq!(report.drawn, 1);
    assert_eq!(report.skipped(), 0);
    assert!(loader.rig.renderer().live_objects() > 0);
    assert_eq!(loader.rig.host.textures_lost(), 0);
    assert_eq!(loader.target.pixel(32, 32), TestHost::RED);
    loader.target.assert_no_debug_errors();
}

#[test]
fn the_next_epoch_can_have_the_other_path() {
    let mut loader = D3d12Loader::new();
    loader.target.clear(BLACK);
    loader.until_asked();
    assert_eq!(loader.target.pixel(32, 32), TestHost::RED);
    loader.rig.lose(1);
    let second = WarpTarget::new();
    second.clear(BLACK);

    let lists = loader.lists();
    let on_d3d11 = drawn(loader.rig.draw(second.surface(2)));

    assert_eq!(on_d3d11.drawn, 1);
    assert_eq!(loader.lists(), lists);
    assert_eq!(second.pixel(32, 32), TestHost::RED);

    loader.rig.lose(2);
    loader.target.clear(BLACK);
    let third = loader.target.lent(3, 100, 99);
    let asked = loader.rig.host.frames();
    let started = Instant::now();
    while loader.rig.host.frames() == asked {
        loader.present_as(third);
        assert!(started.elapsed() < Duration::from_secs(20), "the pipelines did not come");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(loader.target.pixel(32, 32), TestHost::RED);
    loader.target.assert_no_debug_errors();
}

#[test]
fn frames_are_skipped_before_the_host_until_the_pipelines_are_ready() {
    let mut loader = D3d12Loader::new();
    loader.gate.close();

    let report = loader.present();

    assert_eq!(report, DrawReport::default());
    assert_eq!(loader.rig.host.frames(), 0);
    assert_eq!(loader.rig.host.skipped(), 1);
    assert_eq!(loader.rig.host.textures_lost(), 0);
}

#[test]
fn an_idle_d3d12_frame_asks_for_no_list() {
    let mut loader = D3d12Loader::new();
    loader.until_asked();
    let lists = loader.lists();
    let skipped = loader.rig.host.skipped();

    loader.rig.host.set_empty(true);
    loader.present();
    loader.rig.host.set_empty(false);
    loader.rig.host.set_blank_layer(true);
    loader.present();

    assert_eq!(loader.lists(), lists);
    assert_eq!(loader.rig.host.skipped(), skipped);
    loader.target.assert_no_debug_errors();
}

#[test]
fn a_frame_that_only_frees_an_owner_asks_for_a_list() {
    let mut loader = D3d12Loader::new();
    loader.until_asked();
    let lists = loader.lists();
    loader.rig.host.set_freed_owners(true);
    loader.present();
    assert_eq!(loader.lists(), lists + 1);

    // the texture of the mod is gone
    loader.rig.host.set_freed_owners(false);
    loader.rig.host.set_steady(true);
    let report = loader.present();

    assert_eq!(report.skipped_texture, 1);
}

#[test]
fn a_refused_list_with_texture_changes_loses_the_textures_once() {
    let mut loader = D3d12Loader::new();
    loader.until_asked();
    let asked = loader.rig.host.frames();

    loader.present_refused();
    loader.present_refused();
    loader.present_refused();

    assert_eq!(loader.rig.host.textures_lost(), 1);
    // nothing the host sends again goes to a frame without a list
    assert_eq!(loader.rig.host.frames(), asked + 1);

    loader.target.clear(BLACK);
    let report = loader.present();
    assert_eq!(report.drawn, 1);
    assert_eq!(loader.rig.host.textures_lost(), 1);
    assert_eq!(loader.target.pixel(32, 32), TestHost::RED);
    loader.target.assert_no_debug_errors();
}

#[test]
fn a_refused_list_with_only_freed_ids_loses_the_textures_once() {
    let mut loader = D3d12Loader::new();
    loader.until_asked();
    loader.rig.host.set_freed_ids(true);

    loader.present_refused();
    loader.present_refused();

    assert_eq!(loader.rig.host.textures_lost(), 1);
    // the texture that should have been freed does not stay
    loader.rig.host.set_freed_ids(false);
    loader.rig.host.set_steady(true);
    assert_eq!(loader.present().skipped_texture, 1);
}

#[test]
fn a_refused_list_without_changes_loses_nothing() {
    let mut loader = D3d12Loader::new();
    loader.until_asked();
    loader.rig.host.set_steady(true);
    let asked = loader.rig.host.frames();

    let refused = loader.present_refused();
    loader.present_refused();

    assert_eq!(refused, DrawReport::default());
    assert_eq!(loader.rig.host.textures_lost(), 0);
    assert_eq!(loader.rig.host.frames(), asked + 2);
    assert_eq!(loader.present().drawn, 1);
}

#[test]
fn an_upload_that_fails_loses_the_textures() {
    let mut loader = D3d12Loader::new();
    loader.until_asked();

    // the GPU finishes nothing more, so every upload buffer stays in use
    for frame in 100..107 {
        let lent = loader.target.lent(1, frame, 0);
        loader.present_as(lent);
    }
    assert_eq!(loader.rig.host.textures_lost(), 0);
    let lent = loader.target.lent(1, 107, 0);
    loader.present_as(lent);

    assert_eq!(loader.rig.host.textures_lost(), 1);
}

#[test]
fn a_new_format_waits_for_its_own_pipelines() {
    let mut loader = D3d12Loader::new();
    loader.until_asked();
    let asked = loader.rig.host.frames();
    let skipped = loader.rig.host.skipped();
    let mut other = loader.target.lent(1, 50, 49);
    other.format = DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32;
    loader.gate.close();

    let report = loader.present_as(other);

    assert_eq!(report, DrawReport::default());
    assert_eq!(loader.rig.host.frames(), asked);
    assert_eq!(loader.rig.host.skipped(), skipped + 1);
}

#[test]
fn surface_lost_releases_every_d3d12_object() {
    let mut loader = D3d12Loader::new();
    let held = RefCount::of(&loader.target.device);
    loader.until_asked();
    loader.target.submit();
    assert!(RefCount::of(&loader.target.device) > held);

    loader.rig.lose(1);

    assert_eq!(loader.rig.renderer().live_objects(), 0);
    assert_eq!(RefCount::of(&loader.target.device), held);
    assert_eq!(loader.rig.host.textures_lost(), 1);
}

#[test]
fn failed_pipelines_give_one_error_and_no_overlay() {
    LogCapture::install();
    let mut loader = D3d12Loader::new();
    // SAFETY: the device is live; after this every creation on it fails
    unsafe { loader.target.device.cast::<ID3D12Device5>().unwrap().RemoveDevice() };
    loader.runs = false;
    let started = Instant::now();
    while LogCapture::count(PIPELINE_ERROR) == 0 {
        loader.present();
        assert!(started.elapsed() < Duration::from_secs(20), "no error came");
        std::thread::sleep(Duration::from_millis(1));
    }
    let lists = loader.lists();
    let skipped = loader.rig.host.skipped();

    for _ in 0..5 {
        loader.present();
    }

    assert_eq!(LogCapture::count(PIPELINE_ERROR), 1);
    assert_eq!(loader.lists(), lists);
    assert_eq!(loader.rig.host.skipped(), skipped + 5);
    assert_eq!(loader.rig.host.frames(), 0);
}

#[test]
fn a_dropped_frame_keeps_the_pipelines_and_skips_no_frame() {
    let mut loader = D3d12Loader::new();
    loader.until_asked();
    let asked = loader.rig.host.frames();
    let skipped = loader.rig.host.skipped();

    loader.rig.lose_as(AmmlSurfaceLoss::FRAME_DROPPED, 1);
    loader.target.clear(BLACK);
    let next = loader.target.lent(2, 50, 49);
    let report = loader.present_as(next);

    assert_eq!(report.drawn, 1);
    assert_eq!(loader.rig.host.frames(), asked + 1);
    assert_eq!(loader.rig.host.skipped(), skipped);
    assert_eq!(loader.rig.host.textures_lost(), 1);
    assert_eq!(loader.target.pixel(32, 32), TestHost::RED);
    loader.target.assert_no_debug_errors();
}

#[test]
fn a_dropped_frame_followed_by_another_device_releases_the_pipelines_first() {
    let mut loader = D3d12Loader::new();
    let held = RefCount::of(&loader.target.device);
    loader.until_asked();
    loader.rig.lose_as(AmmlSurfaceLoss::FRAME_DROPPED, 1);
    let mut other = WarpD3d12Target::on_default_adapter();
    assert_ne!(other.device, loader.target.device, "this test needs a D3D12 adapter besides WARP");
    other.clear(BLACK);
    let asked = loader.rig.host.frames();
    let lent = other.lent(2, 1, 0);
    loader.gate.close();

    loader.present_as(lent);

    // the pipelines of the first device are not used on the second
    assert_eq!(loader.rig.host.frames(), asked);
    assert_eq!(RefCount::of(&loader.target.device), held);
    loader.gate.open();
    let started = Instant::now();
    while loader.rig.host.frames() == asked {
        loader.present_as(lent);
        assert!(started.elapsed() < Duration::from_secs(20), "the pipelines did not come");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(other.pixel(32, 32), TestHost::RED);
    other.assert_no_debug_errors();
}

#[test]
fn a_loss_while_pipelines_are_made_does_not_wait_and_lets_the_device_go() {
    let mut loader = D3d12Loader::new();
    let held = RefCount::of(&loader.target.device);
    // asks for the pipelines, which are still being made at the loss
    loader.runs = false;
    loader.gate.close();
    loader.present();
    assert_eq!(loader.rig.host.frames(), 0);

    let lost = Instant::now();
    loader.rig.lose(1);
    let waited = lost.elapsed();

    // a loss that waits for the thread takes as long as the gate holds it
    assert!(waited < Duration::from_secs(1), "{waited:?}");
    assert_eq!(loader.rig.renderer().live_objects(), 0);
    loader.gate.open();
    // the thread finishes what it makes; the frames of the next surface take and drop it
    let other = WarpTarget::new();
    let started = Instant::now();
    while RefCount::of(&loader.target.device) != held {
        drawn(loader.rig.draw(other.surface(2)));
        assert!(started.elapsed() < Duration::from_secs(20), "the old device is still held");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_refused_list_on_a_picture_frame_keeps_the_picture_warning() {
    LogCapture::install();
    let mut loader = D3d12Loader::new();
    loader.until_asked();
    loader.rig.host.set_picture(true);

    loader.present_refused();
    loader.present_refused();

    assert_eq!(LogCapture::count(PICTURE_FAILED), 0);
    // the fake loader has no back buffer, so the copy of a frame with a list is refused
    loader.present();
    loader.present();
    assert_eq!(LogCapture::count(PICTURE_FAILED), 1);
}

#[test]
fn a_d3d12_game_picture_without_a_copy_leaves_its_commands_undrawn() {
    let mut loader = D3d12Loader::new();
    loader.until_asked();
    loader.rig.host.set_picture(true);
    loader.target.clear(BLACK);

    let report = loader.present();

    assert_eq!(report.drawn, 0);
    assert_eq!(report.skipped_texture, 1);
    assert_eq!(loader.target.pixel(32, 32), BLACK);
    loader.target.assert_no_debug_errors();
}

#[test]
fn a_refused_list_with_only_freed_owners_loses_the_textures_once() {
    let mut loader = D3d12Loader::new();
    loader.until_asked();
    loader.rig.host.set_freed_owners(true);

    loader.present_refused();
    loader.present_refused();

    assert_eq!(loader.rig.host.textures_lost(), 1);
}

#[test]
fn the_manager_pass_draws_its_layer_on_d3d12() {
    let mut loader = D3d12Loader::new();
    loader.until_asked();
    loader.rig.host.set_split(true);
    loader.target.clear(BLACK);
    let lent = loader.target.lent(1, 50, 49);
    loader.rig.fake.set_prepared_d3d12(lent);

    let mods = drawn(loader.rig.draw_mods(SurfaceRig::d3d12_frame(lent)));
    loader.target.submit();
    let after_mods = (loader.target.pixel(16, 32), loader.target.pixel(48, 32));
    let manager = drawn(loader.rig.draw_manager(SurfaceRig::d3d12_frame(lent)));

    assert_eq!((mods.drawn, manager.drawn), (1, 1));
    assert_eq!(after_mods, (TestHost::RED, BLACK));
    assert_eq!(loader.target.pixel(16, 32), TestHost::RED);
    assert_eq!(loader.target.pixel(48, 32), TestHost::BLUE);
    loader.target.assert_no_debug_errors();
}

#[test]
fn a_refused_list_in_the_manager_pass_loses_only_what_it_would_free() {
    let mut loader = D3d12Loader::new();
    loader.until_asked();
    let refuse_manager = |loader: &mut D3d12Loader, frame: u64| {
        let lent = loader.target.lent(1, frame, frame - 1);
        loader.rig.fake.set_prepared_d3d12(lent);
        drawn(loader.rig.draw_mods(SurfaceRig::d3d12_frame(lent)));
        loader.target.submit();
        loader.rig.fake.refuse_d3d12(AmmlStatus::NOT_READY);
        drawn(loader.rig.draw_manager(SurfaceRig::d3d12_frame(lent)))
    };

    // the manager layer only draws: the first pass applied every texture change
    loader.rig.host.set_split(true);
    let report = refuse_manager(&mut loader, 50);
    assert_eq!(report, DrawReport::default());
    assert_eq!(loader.rig.host.textures_lost(), 0);

    loader.rig.host.set_manager_frees(true);
    refuse_manager(&mut loader, 51);
    assert_eq!(loader.rig.host.textures_lost(), 1);
}
