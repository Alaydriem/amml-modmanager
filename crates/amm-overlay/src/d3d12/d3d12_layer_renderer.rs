use std::ops::Range;

use amm_abi::types::AmmVertex;
use amm_ffi::types::{AMM_HOST_GAME_PICTURE_TEXTURE, AmmHostFrame, AmmHostLayer};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_INDEX_BUFFER_VIEW, D3D12_VERTEX_BUFFER_VIEW, D3D12_VIEWPORT, ID3D12Device,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_UINT;

use crate::d3d12::d3d12_game_picture::D3d12GamePicture;
use crate::d3d12::d3d12_pipelines::D3d12Pipelines;
use crate::d3d12::d3d12_textures::D3d12Textures;
use crate::d3d12::frame_target::FrameTarget;
use crate::d3d12::pipeline_maker::PipelineMaker;
use crate::d3d12::upload_ring::UploadRing;
use crate::draw_log::DrawLog;
use crate::draw_report::DrawReport;
use crate::draw_rules::DrawRules;
use crate::layer_renderer::LayerRenderer;
use crate::mesh_slices::MeshSlices;
use crate::overlay_error::OverlayError;

/// The D3D12 twin of `LayerRenderer`: it draws the layers of one `AmmHostFrame` on the list of a `FrameTarget`, bottom
/// to top, with the same picture. Render thread only, one instance for each device. Its pipelines are made on a thread
/// of their own, so nothing draws until `ready`.
///
/// For each frame with a list, call `begin_frame` once, then `draw` for one or more ranges. Dropping it releases
/// every object at once and joins the pipeline thread: only when the GPU has finished every frame, and not on the
/// render thread in a game.
pub struct D3d12LayerRenderer {
    maker: PipelineMaker,
    // made at the first call that names a device
    textures: Option<D3d12Textures>,
    // tried and failed: not tried again on this device
    textures_failed: bool,
    uploads: UploadRing,
    log: DrawLog,
}

impl D3d12LayerRenderer {
    pub fn new() -> Self {
        Self::with_maker(PipelineMaker::new())
    }

    /// A renderer that takes its pipelines from `maker`.
    pub fn with_maker(maker: PipelineMaker) -> Self {
        Self { maker, textures: None, textures_failed: false, uploads: UploadRing::new(), log: DrawLog::default() }
    }

    /// Whether a frame on `target` can be drawn: asks for the pipelines of its format and returns at once.
    pub fn ready(&mut self, target: &FrameTarget<'_>) -> bool {
        self.maker.ask(target.device, target.format);
        self.maker.ready(target.format).is_some() && self.ensure_textures(target.device).is_ok()
    }

    // releases what was made on the device, without waiting for the pipeline thread; the GPU has finished with all of
    // it. With `keep_pipelines` the device stays, and so do its pipelines.
    pub(crate) fn surface_lost(&mut self, keep_pipelines: bool) {
        self.textures = None;
        self.textures_failed = false;
        self.uploads = UploadRing::new();
        if !keep_pipelines {
            self.maker.release();
        }
    }

    // takes what the pipeline thread finished for a released device
    pub(crate) fn collect(&mut self) {
        self.maker.collect();
    }

    // the pipelines or the texture heap could not be made: `ready` stays false for this device
    pub(crate) fn failed(&self) -> bool {
        self.maker.failed() || self.textures_failed
    }

    /// The once-per-frame part of drawing `frame`: the freed owners and the texture changes of every layer, recorded
    /// on the list of `target`. An error means pixels did not reach a texture and are lost: the owners have to send
    /// their textures again.
    ///
    /// # Safety
    ///
    /// `frame` is a host frame as `amm_host_frame` fills it: its layer pointer and every pointer of each layer's
    /// mesh are null or point to their counts of live elements for the call.
    pub unsafe fn begin_frame(&mut self, target: &FrameTarget<'_>, frame: &AmmHostFrame) -> Result<(), OverlayError> {
        self.ensure_textures(target.device)?;
        let Some(textures) = self.textures.as_mut() else {
            return Err(OverlayError::NoDevice);
        };
        // a busy ring fails the writes of this frame, which report it
        self.uploads.begin(target.frame, target.completed);
        textures.begin(target.frame, target.completed);
        // SAFETY: the caller vouches for the frame's layer pointer
        let Some(layers) = (unsafe { MeshSlices::layers(frame) }) else {
            return Ok(());
        };
        match layers.iter().find(|layer| layer.owner == AmmHostLayer::MANAGER) {
            Some(layer) => {
                // SAFETY: the caller vouches for the mesh pointers
                let usable = unsafe { MeshSlices::new(&layer.mesh) }.usable();
                self.log.manager_drawn(layer, usable);
            }
            None => {
                self.log.manager_closed();
                textures.manager_closed();
            }
        }
        textures.free_owners(frame.freed_owners);
        let mut outcome = Ok(());
        for layer in layers {
            // SAFETY: the caller vouches for the mesh pointers of every layer
            let mesh = unsafe { MeshSlices::new(&layer.mesh) };
            outcome = outcome.and(textures.apply(target, &mut self.uploads, layer.owner, mesh.deltas, mesh.bytes));
        }
        outcome
    }

    /// Draws `layers` of `frame` on `target`, then frees the textures each of them lists. It sets every state it
    /// uses, the descriptor heaps among them. A command that names the game picture draws `picture`, and is skipped
    /// without one. A range past the frame's layers is cut to it.
    ///
    /// # Errors
    ///
    /// `NoDevice` before `ready`; the upload error when the geometry could not be sent to the GPU.
    ///
    /// # Safety
    ///
    /// As for `begin_frame`, and `target` names a live render target view and an open list of its device.
    pub unsafe fn draw(
        &mut self,
        target: &FrameTarget<'_>,
        frame: &AmmHostFrame,
        layers: Range<usize>,
        picture: Option<&D3d12GamePicture>,
    ) -> Result<DrawReport, OverlayError> {
        let mut report = DrawReport::default();
        // SAFETY: the caller vouches for the frame's layer pointer
        let Some(all) = (unsafe { MeshSlices::layers(frame) }) else {
            return Ok(report);
        };
        let end = layers.end.min(all.len());
        if layers.start >= end {
            return Ok(report);
        }
        let range = &all[layers.start..end];
        // SAFETY: the caller vouches for the mesh pointers and the target
        let drawn = unsafe { self.draw_geometry(target, range, picture, &mut report) };
        if let Some(textures) = self.textures.as_mut() {
            for layer in range {
                // SAFETY: as above
                let mesh = unsafe { MeshSlices::new(&layer.mesh) };
                textures.free(layer.owner, mesh.freed);
            }
        }
        drawn.map(|()| report)
    }

    /// Drops every layer texture, for lost uploads; the GPU objects still wait for the frames that may use them. The
    /// caller then tells the manager its textures are lost, so they come again.
    pub fn drop_all(&mut self) {
        if let Some(textures) = self.textures.as_mut() {
            textures.drop_all();
        }
    }

    fn ensure_textures(&mut self, device: &ID3D12Device) -> Result<(), OverlayError> {
        if self.textures.is_some() {
            return Ok(());
        }
        if self.textures_failed {
            return Err(OverlayError::NoDevice);
        }
        match D3d12Textures::new(device) {
            Ok(textures) => {
                self.textures = Some(textures);
                Ok(())
            }
            Err(error) => {
                self.textures_failed = true;
                curia::error!("overlay texture heap could not be made, no layers are drawn", {
                    error: error.to_string()
                });
                Err(error)
            }
        }
    }

    unsafe fn draw_geometry(
        &mut self,
        target: &FrameTarget<'_>,
        layers: &[AmmHostLayer],
        picture: Option<&D3d12GamePicture>,
        report: &mut DrawReport,
    ) -> Result<(), OverlayError> {
        if target.width == 0 || target.height == 0 {
            return Ok(());
        }
        let (mut vertex_count, mut index_count) = (0usize, 0usize);
        for layer in layers {
            // SAFETY: the caller of draw vouches for the mesh pointers
            let mesh = unsafe { MeshSlices::new(&layer.mesh) };
            if mesh.usable() {
                vertex_count += mesh.vertices.len();
                index_count += mesh.indices.len();
            }
        }
        if vertex_count == 0 || index_count == 0 {
            return Ok(());
        }
        let cap = LayerRenderer::MAX_BUFFER_ELEMENTS as usize;
        if vertex_count > cap || index_count > cap {
            self.log.oversize(vertex_count, index_count);
            report.geometry_dropped = true;
            return Ok(());
        }
        let (Some(pipelines), Some(textures)) = (self.maker.ready(target.format), self.textures.as_mut()) else {
            return Err(OverlayError::NoDevice);
        };
        Self::bind_pipeline(target, pipelines, textures);
        for layer in layers {
            // SAFETY: the caller of draw vouches for the mesh pointers
            let mesh = unsafe { MeshSlices::new(&layer.mesh) };
            if !mesh.usable() {
                continue;
            }
            // SAFETY: `AmmVertex` is 20 bytes of plain data without padding
            let vertices = unsafe { Self::bytes_of(mesh.vertices) };
            // SAFETY: `u32` is plain data
            let indices = unsafe { Self::bytes_of(mesh.indices) };
            let vertices = self.uploads.write(target.device, vertices, 4)?;
            let indices = self.uploads.write(target.device, indices, 4)?;
            let vertex_view = D3D12_VERTEX_BUFFER_VIEW {
                BufferLocation: vertices.address,
                SizeInBytes: size_of_val(mesh.vertices) as u32,
                StrideInBytes: size_of::<AmmVertex>() as u32,
            };
            let index_view = D3D12_INDEX_BUFFER_VIEW {
                BufferLocation: indices.address,
                SizeInBytes: size_of_val(mesh.indices) as u32,
                Format: DXGI_FORMAT_R32_UINT,
            };
            // SAFETY: the views name bytes written above, which the ring keeps until the GPU has run the list
            unsafe {
                target.list.IASetVertexBuffers(0, Some(&[vertex_view]));
                target.list.IASetIndexBuffer(Some(&index_view));
            }
            Self::draw_layer(&mut self.log, target, pipelines, textures, picture, layer.owner, &mesh, report);
        }
        Ok(())
    }

    fn bind_pipeline(target: &FrameTarget<'_>, pipelines: &D3d12Pipelines, textures: &D3d12Textures) {
        let viewport = D3D12_VIEWPORT {
            Width: target.width as f32,
            Height: target.height as f32,
            MaxDepth: 1.0,
            ..Default::default()
        };
        let constants = [target.width as f32, target.height as f32, 0.0, 0.0];
        let heaps = [Some(textures.heap().clone()), Some(pipelines.sampler_heap().clone())];
        // SAFETY: the list is open, every object bound is live, and each pointer passed lives for its call
        unsafe {
            target.list.OMSetRenderTargets(1, Some(&target.target), false, None);
            target.list.RSSetViewports(&[viewport]);
            target.list.SetDescriptorHeaps(&heaps);
            target.list.SetGraphicsRootSignature(pipelines.root_signature());
            target.list.SetGraphicsRoot32BitConstants(
                D3d12Pipelines::CONSTANTS,
                constants.len() as u32,
                constants.as_ptr().cast(),
                0,
            );
            target.list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_layer(
        log: &mut DrawLog,
        target: &FrameTarget<'_>,
        pipelines: &D3d12Pipelines,
        textures: &mut D3d12Textures,
        picture: Option<&D3d12GamePicture>,
        owner: u8,
        mesh: &MeshSlices<'_>,
        report: &mut DrawReport,
    ) {
        for cmd in mesh.cmds {
            let Some(indices) = DrawRules::command_range(cmd, mesh.indices.len()) else {
                report.skipped_range += 1;
                log.skipped(owner, "command index range outside the mesh");
                continue;
            };
            let (state, sampler) = (pipelines.state(cmd.shader), pipelines.sampler(cmd.sampler));
            if state.is_none() {
                log.unknown_shader(cmd.shader);
            }
            if sampler.is_none() {
                log.unknown_sampler(cmd.sampler);
            }
            let (Some(state), Some(sampler)) = (state, sampler) else {
                report.skipped_pipeline += 1;
                log.skipped(owner, "unknown shader or sampler");
                continue;
            };
            let texture = match cmd.texture {
                // the manager keeps a game picture command only in a layer of the Overlay holder
                AMM_HOST_GAME_PICTURE_TEXTURE => picture
                    .and_then(D3d12GamePicture::texture)
                    .and_then(|resource| textures.picture_descriptor(target.device, resource)),
                id => textures.find(owner, id),
            };
            let Some(texture) = texture else {
                report.skipped_texture += 1;
                log.skipped(owner, "texture missing from the registry");
                continue;
            };
            let Some(clip) = DrawRules::clip(cmd.clip, target.width, target.height) else {
                report.skipped_scissor += 1;
                log.skipped(owner, "scissor empty after clamp");
                continue;
            };
            let rect = RECT {
                left: clip.left as i32,
                top: clip.top as i32,
                right: clip.right as i32,
                bottom: clip.bottom as i32,
            };
            // SAFETY: the pipeline and both descriptors are live and in the bound heaps and root signature; the index
            // range was checked against the mesh, whose indices are the bound buffer
            unsafe {
                target.list.RSSetScissorRects(&[rect]);
                target.list.SetPipelineState(state);
                target.list.SetGraphicsRootDescriptorTable(D3d12Pipelines::TEXTURE, texture);
                target.list.SetGraphicsRootDescriptorTable(D3d12Pipelines::SAMPLER, sampler);
                target.list.DrawIndexedInstanced(indices.end - indices.start, 1, indices.start, 0, 0);
            }
            report.drawn += 1;
        }
    }

    // `T` must have no padding
    unsafe fn bytes_of<T>(items: &[T]) -> &[u8] {
        // SAFETY: the slice is live and, without padding, every byte of it is initialised
        unsafe { std::slice::from_raw_parts(items.as_ptr().cast(), size_of_val(items)) }
    }
}

impl Default for D3d12LayerRenderer {
    fn default() -> Self {
        Self::new()
    }
}
