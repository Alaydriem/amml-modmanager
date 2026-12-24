use std::ops::Range;

use amm_ffi::types::AmmHostFrame;
use amml_api::{DrawSurface, SurfaceLoss};
use windows::Win32::Graphics::Direct3D12::ID3D12Device;

use crate::d3d12::{D3d12GamePicture, D3d12LayerRenderer, FrameTarget, PipelineMaker};
use crate::draw_report::DrawReport;
use crate::mesh_slices::MeshSlices;
use crate::overlay_error::OverlayError;
use crate::overlay_host::OverlayHost;

/// What `SurfaceRenderer` keeps for the D3D12 path. The layer renderer lives as long as this value, since dropping it
/// joins its pipeline thread; a surface loss releases only what it made on the device.
pub(crate) struct D3d12Path {
    host: &'static dyn OverlayHost,
    renderer: D3d12LayerRenderer,
    picture: D3d12GamePicture,
    // the device the objects of `renderer` are of; none before the first list and after its pipelines were released
    device: Option<ID3D12Device>,
    // the back buffer format whose pipelines were seen ready
    ready_format: Option<u32>,
    // the next frame takes its list before the host is asked: after a surface loss, to check the device, and after a
    // refused list lost changes, so the host does not send them again into a frame without one
    list_first: bool,
    // a failed upload or draw was logged since the last surface loss
    record_logged: bool,
}

impl D3d12Path {
    pub(crate) fn new(host: &'static dyn OverlayHost, maker: PipelineMaker) -> Self {
        Self {
            host,
            renderer: D3d12LayerRenderer::with_maker(maker),
            picture: D3d12GamePicture::new(),
            device: None,
            ready_format: None,
            list_first: false,
            record_logged: false,
        }
    }

    /// Whether objects of a device are held.
    pub(crate) fn holds_device(&self) -> bool {
        self.device.is_some()
    }

    /// The pipelines or the texture heap could not be made on this device.
    pub(crate) fn failed(&self) -> bool {
        self.renderer.failed()
    }

    /// Releases what the lost surface takes with it, without waiting for the pipeline thread. After a dropped frame
    /// the device is the same, and its pipelines stay.
    pub(crate) fn surface_lost(&mut self, reason: SurfaceLoss) {
        let keep_pipelines = reason == SurfaceLoss::FrameDropped;
        self.renderer.surface_lost(keep_pipelines);
        self.picture = D3d12GamePicture::new();
        if !keep_pipelines {
            self.device = None;
            self.ready_format = None;
        }
        self.list_first = true;
        self.record_logged = false;
    }

    /// Takes what the pipeline thread finished for a released device, which lets that device go.
    pub(crate) fn collect(&mut self) {
        self.renderer.collect();
    }

    /// Whether the host can be asked for a frame: the pipelines of the format are ready and, when asked for, there is
    /// a list. Takes the frame's list only while one of the two is open.
    pub(crate) fn list_ready(&mut self, surface: &DrawSurface<'_>) -> bool {
        let format = surface.format();
        if self.ready_format == Some(format) && !self.list_first {
            return true;
        }
        let Some(lent) = surface.d3d12() else {
            return false;
        };
        lent.device().with(|device| self.bind(device));
        if FrameTarget::with(&lent, |target| self.renderer.ready(&target)) != Some(true) {
            return false;
        }
        if self.ready_format != Some(format) {
            let size = surface.size();
            curia::info!("overlay device objects made", {
                epoch: surface.device_epoch(),
                width: size.width,
                height: size.height,
                format: format,
                wrapped: surface.wrapped()
            });
        }
        self.ready_format = Some(format);
        self.list_first = false;
        true
    }

    /// Copies the back buffer of `surface` into the game picture.
    pub(crate) fn refresh_picture(&mut self, surface: &DrawSurface<'_>) -> Result<(), OverlayError> {
        let lent = surface.d3d12().ok_or(OverlayError::NoDevice)?;
        self.picture.refresh(&lent)
    }

    /// Records one pass of a frame on the list of this listener call; `first` is the pass that applies the changes of
    /// every layer. `None` when nothing was recorded and the frame has to be given up.
    ///
    /// # Safety
    ///
    /// `frame` is as `LayerRenderer::draw` requires.
    pub(crate) unsafe fn record(
        &mut self,
        surface: &DrawSurface<'_>,
        frame: &AmmHostFrame,
        layers: Range<usize>,
        first: bool,
    ) -> Option<DrawReport> {
        let renderer = &mut self.renderer;
        let picture = &self.picture;
        let range = layers.clone();
        let recorded = surface.d3d12().and_then(|lent| {
            FrameTarget::with(&lent, |target| {
                if first {
                    // SAFETY: the caller vouches for the frame
                    unsafe { renderer.begin_frame(&target, frame) }?;
                }
                // SAFETY: the caller vouches for the frame, and the loader for the list and the view of the surface
                let drawn = unsafe { renderer.draw(&target, frame, range, Some(picture)) };
                Ok::<_, OverlayError>(drawn)
            })
        });
        let error = match recorded {
            Some(Ok(Ok(report))) => return Some(report),
            // the geometry did not reach the GPU; the textures and the freed ids did
            Some(Ok(Err(error))) => {
                self.log_record(&error);
                return Some(DrawReport { geometry_dropped: true, ..DrawReport::default() });
            }
            Some(Err(error)) => Some(error),
            None => None,
        };
        // SAFETY: the caller vouches for the frame
        let lost = error.is_some() || unsafe { Self::has_changes(frame, layers, first) };
        if lost {
            self.renderer.drop_all();
            self.host.textures_lost();
            self.list_first = true;
        }
        if let Some(error) = error {
            self.log_record(&error);
        }
        None
    }

    // the maker makes pipelines for one device between two releases
    fn bind(&mut self, device: &ID3D12Device) {
        if self.device.as_ref().is_some_and(|held| held != device) {
            self.renderer.surface_lost(false);
            self.ready_format = None;
        }
        self.device = Some(device.clone());
    }

    // whether a pass that records nothing loses a change: in the first pass the freed owners, and the texture changes
    // and freed ids of every layer; later only the freed ids of the range, as the first pass applied the rest
    //
    // # Safety
    //
    // `frame` is as `LayerRenderer::draw` requires.
    unsafe fn has_changes(frame: &AmmHostFrame, layers: Range<usize>, first: bool) -> bool {
        // SAFETY: the caller vouches for the frame's layer pointer
        let Some(all) = (unsafe { MeshSlices::layers(frame) }) else {
            return false;
        };
        let range = if first { 0..all.len() } else { layers.start..layers.end.min(all.len()) };
        let owners = first && frame.freed_owners != 0;
        owners
            || all.get(range).is_some_and(|range| {
                range.iter().any(|layer| {
                    // SAFETY: the caller vouches for the mesh pointers of every layer
                    let mesh = unsafe { MeshSlices::new(&layer.mesh) };
                    !mesh.freed.is_empty() || (first && !mesh.deltas.is_empty())
                })
            })
    }

    fn log_record(&mut self, error: &OverlayError) {
        if !self.record_logged {
            self.record_logged = true;
            curia::warn!("overlay frame could not be recorded in full", { error: error.to_string() });
        }
    }
}
