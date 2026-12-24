use std::mem::ManuallyDrop;

use amm_abi::types::{AmmSamplerKind, AmmVertex};
use amm_overlay::{D3d12Pipelines, FrameTarget};
use amml_abi::AmmlD3d12Surface;
use windows::Win32::Foundation::{CloseHandle, HANDLE, RECT};
use windows::Win32::Graphics::Direct3D::{D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R32_UINT, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory4};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
use windows::core::Interface;

/// A WARP D3D12 device with the debug layer where Windows has it, an open command list and an offscreen
/// R8G8B8A8 target of `SIZE` x `SIZE` pixels, unless made with `sized`. The list stays open: `submit` runs it, waits and opens it again.
pub struct WarpD3d12Target {
    pub device: ID3D12Device,
    pub list: ID3D12GraphicsCommandList,
    queue: ID3D12CommandQueue,
    allocator: ID3D12CommandAllocator,
    fence: ID3D12Fence,
    event: HANDLE,
    submits: u64,
    pub side: u32,
    pub texture: ID3D12Resource,
    views: ID3D12DescriptorHeap,
    // the quad of `draw_texture`: four vertices, then six indices
    geometry: ID3D12Resource,
    readback: ID3D12Resource,
    messages: Option<ID3D12InfoQueue>,
}

impl WarpD3d12Target {
    pub const SIZE: u32 = 64;
    const VERTEX_BYTES: u64 = 4 * size_of::<AmmVertex>() as u64;
    const INDICES: [u32; 6] = [0, 1, 2, 0, 2, 3];

    pub fn new() -> Self {
        Self::sized(Self::SIZE)
    }

    /// A target of `side` x `side` pixels. `side` is a multiple of 64, so a row of it is a multiple of the 256 bytes
    /// a copy needs as its pitch.
    pub fn sized(side: u32) -> Self {
        Self::on_adapter(side, true)
    }

    /// The same target on the default adapter. A device is one object per adapter, so this is the way to a second
    /// device; it needs a D3D12 adapter besides WARP.
    pub fn on_default_adapter() -> Self {
        Self::on_adapter(Self::SIZE, false)
    }

    fn on_adapter(side: u32, warp: bool) -> Self {
        assert!(side.is_multiple_of(64));
        let mut debug: Option<ID3D12Debug> = None;
        // SAFETY: the out pointer is a writable local; the layer is turned on before the device is made
        unsafe {
            if D3D12GetDebugInterface(&mut debug).is_ok()
                && let Some(debug) = debug
            {
                debug.EnableDebugLayer();
            }
        }
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: plain creation calls; every out pointer is a writable local
        unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory1().unwrap();
            let adapter: IDXGIAdapter =
                if warp { factory.EnumWarpAdapter().unwrap() } else { factory.EnumAdapters(0).unwrap() };
            D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device).unwrap();
        }
        let device = device.unwrap();
        let messages = device.cast::<ID3D12InfoQueue>().ok();
        // SAFETY: the descriptions live for their calls, and each object is made on this device
        unsafe {
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                    Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                    ..Default::default()
                })
                .unwrap();
            let allocator: ID3D12CommandAllocator =
                device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            let event = CreateEventW(None, false, false, None).unwrap();
            let texture = Self::resource(
                &device,
                D3D12_HEAP_TYPE_DEFAULT,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Width: u64::from(side),
                    Height: side,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                    ..Default::default()
                },
                D3D12_RESOURCE_STATE_RENDER_TARGET,
            );
            let views: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                    NumDescriptors: 1,
                    ..Default::default()
                })
                .unwrap();
            device.CreateRenderTargetView(&texture, None, views.GetCPUDescriptorHandleForHeapStart());
            let geometry = Self::buffer(&device, D3D12_HEAP_TYPE_UPLOAD, 256, D3D12_RESOURCE_STATE_GENERIC_READ);
            let readback = Self::buffer(
                &device,
                D3D12_HEAP_TYPE_READBACK,
                u64::from(side * side * 4),
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            Self {
                device,
                list,
                queue,
                allocator,
                fence,
                event,
                submits: 0,
                side,
                texture,
                views,
                geometry,
                readback,
                messages,
            }
        }
    }

    /// This target as the frame `frame` of a renderer, with `completed` as the last frame the GPU has finished.
    pub fn frame(&self, frame: u64, completed: u64) -> FrameTarget<'_> {
        FrameTarget {
            device: &self.device,
            list: &self.list,
            // SAFETY: the heap is live
            target: unsafe { self.views.GetCPUDescriptorHandleForHeapStart() },
            width: self.side,
            height: self.side,
            format: DXGI_FORMAT_R8G8B8A8_UNORM.0 as u32,
            frame,
            completed,
        }
    }

    /// This target as the loader lends it to a listener on the D3D12 path: frame `frame` of device epoch `epoch`,
    /// with `completed` as the last frame the GPU has finished.
    pub fn lent(&self, epoch: u64, frame: u64, completed: u64) -> AmmlD3d12Surface {
        AmmlD3d12Surface {
            size: AmmlD3d12Surface::SIZE_V1,
            version: 1,
            width: self.side,
            height: self.side,
            format: DXGI_FORMAT_R8G8B8A8_UNORM.0 as u32,
            _reserved: 0,
            device_epoch: epoch,
            device: self.device.as_raw(),
            list: self.list.as_raw(),
            // SAFETY: the heap is live
            target: unsafe { self.views.GetCPUDescriptorHandleForHeapStart() }.ptr,
            frame,
            completed,
        }
    }

    /// Runs what the list holds, waits until the GPU is done and opens the list again.
    pub fn submit(&mut self) {
        self.submits += 1;
        // SAFETY: the list is open and recorded on this device; the wait ends before the allocator is reset
        unsafe {
            self.list.Close().unwrap();
            self.queue.ExecuteCommandLists(&[Some(self.list.cast::<ID3D12CommandList>().unwrap())]);
            self.queue.Signal(&self.fence, self.submits).unwrap();
            self.fence.SetEventOnCompletion(self.submits, self.event).unwrap();
            WaitForSingleObject(self.event, INFINITE);
            self.allocator.Reset().unwrap();
            self.list.Reset(&self.allocator, None).unwrap();
        }
    }

    /// Clears the target to black and draws `texture` over all of it, sampled with `sampler`.
    pub fn draw_texture(
        &mut self,
        pipelines: &D3d12Pipelines,
        textures: &ID3D12DescriptorHeap,
        texture: D3D12_GPU_DESCRIPTOR_HANDLE,
        sampler: AmmSamplerKind,
    ) {
        let side = self.side as f32;
        let vertices = [
            ([0.0, 0.0], [0.0, 0.0]),
            ([side, 0.0], [1.0, 0.0]),
            ([side, side], [1.0, 1.0]),
            ([0.0, side], [0.0, 1.0]),
        ]
        .map(|(pos, uv)| AmmVertex { pos, uv, color: [255; 4] });
        let constants = [side, side, 0.0f32, 0.0];
        // SAFETY: the upload buffer holds the four vertices and six indices; no GPU work is pending, since
        // `submit` waits; every bound object is live until the next `submit` returns
        unsafe {
            let mut mapped = std::ptr::null_mut();
            self.geometry.Map(0, None, Some(&mut mapped)).unwrap();
            std::ptr::copy_nonoverlapping(vertices.as_ptr(), mapped.cast::<AmmVertex>(), vertices.len());
            std::ptr::copy_nonoverlapping(
                Self::INDICES.as_ptr(),
                mapped.cast::<u8>().add(Self::VERTEX_BYTES as usize).cast::<u32>(),
                Self::INDICES.len(),
            );
            self.geometry.Unmap(0, None);
            let address = self.geometry.GetGPUVirtualAddress();
            let view = self.views.GetCPUDescriptorHandleForHeapStart();
            self.list.ClearRenderTargetView(view, &[0.0, 0.0, 0.0, 1.0], None);
            self.list.OMSetRenderTargets(1, Some(&view), false, None);
            self.list.RSSetViewports(&[D3D12_VIEWPORT {
                Width: side,
                Height: side,
                MaxDepth: 1.0,
                ..Default::default()
            }]);
            self.list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: side as i32, bottom: side as i32 }]);
            self.list.SetDescriptorHeaps(&[Some(textures.clone()), Some(pipelines.sampler_heap().clone())]);
            self.list.SetGraphicsRootSignature(pipelines.root_signature());
            self.list.SetPipelineState(pipelines.state(0).unwrap());
            self.list.SetGraphicsRoot32BitConstants(D3d12Pipelines::CONSTANTS, 4, constants.as_ptr().cast(), 0);
            self.list.SetGraphicsRootDescriptorTable(D3d12Pipelines::TEXTURE, texture);
            self.list
                .SetGraphicsRootDescriptorTable(D3d12Pipelines::SAMPLER, pipelines.sampler(sampler as u8).unwrap());
            self.list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.list.IASetVertexBuffers(
                0,
                Some(&[D3D12_VERTEX_BUFFER_VIEW {
                    BufferLocation: address,
                    SizeInBytes: Self::VERTEX_BYTES as u32,
                    StrideInBytes: size_of::<AmmVertex>() as u32,
                }]),
            );
            self.list.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW {
                BufferLocation: address + Self::VERTEX_BYTES,
                SizeInBytes: size_of_val(&Self::INDICES) as u32,
                Format: DXGI_FORMAT_R32_UINT,
            }));
            self.list.DrawIndexedInstanced(6, 1, 0, 0, 0);
        }
    }

    /// The pixel at `x`, `y` of the target. Runs what the list holds first.
    pub fn pixel(&mut self, x: u32, y: u32) -> [u8; 4] {
        self.pixels()[(y * self.side + x) as usize]
    }

    /// Every pixel of the target, row by row. Runs what the list holds first.
    pub fn pixels(&mut self) -> Vec<[u8; 4]> {
        let location = |resource: &ID3D12Resource, anchor| D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer that is never released; the resource outlives the call
            pResource: ManuallyDrop::new(Some(unsafe { ID3D12Resource::from_raw(resource.as_raw()) })),
            Type: anchor,
            ..Default::default()
        };
        let source = location(&self.texture, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX);
        let mut destination = location(&self.readback, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT);
        destination.Anonymous.PlacedFootprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
            Offset: 0,
            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                Width: self.side,
                Height: self.side,
                Depth: 1,
                RowPitch: self.side * 4,
            },
        };
        self.transition(&self.texture, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_SOURCE);
        // SAFETY: both resources are live and the footprint fits the readback buffer
        unsafe { self.list.CopyTextureRegion(&destination, 0, 0, 0, &source, None) };
        self.transition(&self.texture, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET);
        self.submit();
        let mut mapped = std::ptr::null_mut();
        let mut pixels = vec![[0u8; 4]; (self.side * self.side) as usize];
        // SAFETY: the copy is done; the buffer holds `side` rows of `side` pixels, without padding
        unsafe {
            self.readback.Map(0, None, Some(&mut mapped)).unwrap();
            std::ptr::copy_nonoverlapping(mapped.cast::<[u8; 4]>(), pixels.as_mut_ptr(), pixels.len());
            self.readback.Unmap(0, None);
        }
        pixels
    }

    /// Records a clear of the target.
    pub fn clear(&self, rgba: [u8; 4]) {
        let color = rgba.map(|channel| f32::from(channel) / 255.0);
        // SAFETY: the view is live and its texture is a render target
        unsafe { self.list.ClearRenderTargetView(self.views.GetCPUDescriptorHandleForHeapStart(), &color, None) };
    }

    /// A texture of the target's size in `format`, in the copy destination state.
    pub fn texture_like_target(&self, format: DXGI_FORMAT) -> ID3D12Resource {
        Self::resource(
            &self.device,
            D3D12_HEAP_TYPE_DEFAULT,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(self.side),
                Height: self.side,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            },
            D3D12_RESOURCE_STATE_COPY_DEST,
        )
    }

    /// Records a copy of `source` into `dest`, each given with the state it is in and is left in.
    pub fn copy(
        &self,
        (source, source_state): (&ID3D12Resource, D3D12_RESOURCE_STATES),
        (dest, dest_state): (&ID3D12Resource, D3D12_RESOURCE_STATES),
    ) {
        if source_state != D3D12_RESOURCE_STATE_COPY_SOURCE {
            self.transition(source, source_state, D3D12_RESOURCE_STATE_COPY_SOURCE);
        }
        if dest_state != D3D12_RESOURCE_STATE_COPY_DEST {
            self.transition(dest, dest_state, D3D12_RESOURCE_STATE_COPY_DEST);
        }
        // SAFETY: both textures are live, of one size and format family, in the copy states
        unsafe { self.list.CopyResource(dest, source) };
        if source_state != D3D12_RESOURCE_STATE_COPY_SOURCE {
            self.transition(source, D3D12_RESOURCE_STATE_COPY_SOURCE, source_state);
        }
        if dest_state != D3D12_RESOURCE_STATE_COPY_DEST {
            self.transition(dest, D3D12_RESOURCE_STATE_COPY_DEST, dest_state);
        }
    }

    /// The first `len` bytes at `offset` of an upload buffer.
    pub fn bytes_of(buffer: &ID3D12Resource, offset: u64, len: usize) -> Vec<u8> {
        let mut mapped = std::ptr::null_mut();
        // SAFETY: the buffer is a live upload buffer of at least `offset + len` bytes
        unsafe {
            buffer.Map(0, None, Some(&mut mapped)).unwrap();
            let bytes = std::slice::from_raw_parts(mapped.cast::<u8>().add(offset as usize), len).to_vec();
            buffer.Unmap(0, None);
            bytes
        }
    }

    /// Panics with every error the debug layer has stored.
    pub fn assert_no_debug_errors(&self) {
        let Some(messages) = &self.messages else {
            return;
        };
        let mut errors = Vec::new();
        // SAFETY: each message is read into a buffer of the length the first call gives, aligned for it
        unsafe {
            for index in 0..messages.GetNumStoredMessages() {
                let mut length = 0usize;
                messages.GetMessage(index, None, &mut length).unwrap();
                let mut buffer = vec![0u64; length.div_ceil(8)];
                let message = buffer.as_mut_ptr().cast::<D3D12_MESSAGE>();
                messages.GetMessage(index, Some(message), &mut length).unwrap();
                let severity = (*message).Severity;
                if severity == D3D12_MESSAGE_SEVERITY_ERROR || severity == D3D12_MESSAGE_SEVERITY_CORRUPTION {
                    let text = std::slice::from_raw_parts((*message).pDescription, (*message).DescriptionByteLength);
                    errors.push(String::from_utf8_lossy(text).into_owned());
                }
            }
        }
        assert!(errors.is_empty(), "{errors:#?}");
    }

    fn transition(&self, resource: &ID3D12Resource, before: D3D12_RESOURCE_STATES, after: D3D12_RESOURCE_STATES) {
        let barrier = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    // SAFETY: a borrowed pointer that is never released; the resource outlives the call
                    pResource: ManuallyDrop::new(Some(unsafe { ID3D12Resource::from_raw(resource.as_raw()) })),
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    StateBefore: before,
                    StateAfter: after,
                }),
            },
        };
        // SAFETY: the barrier names a live resource of this device
        unsafe { self.list.ResourceBarrier(&[barrier]) };
    }

    fn buffer(
        device: &ID3D12Device,
        heap: D3D12_HEAP_TYPE,
        bytes: u64,
        state: D3D12_RESOURCE_STATES,
    ) -> ID3D12Resource {
        Self::resource(
            device,
            heap,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: bytes,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_UNKNOWN,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            },
            state,
        )
    }

    fn resource(
        device: &ID3D12Device,
        heap: D3D12_HEAP_TYPE,
        desc: &D3D12_RESOURCE_DESC,
        state: D3D12_RESOURCE_STATES,
    ) -> ID3D12Resource {
        let properties = D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() };
        let mut resource: Option<ID3D12Resource> = None;
        // SAFETY: the properties and the description live for the call
        unsafe {
            device
                .CreateCommittedResource(&properties, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut resource)
                .unwrap();
        }
        resource.unwrap()
    }
}

impl Drop for WarpD3d12Target {
    fn drop(&mut self) {
        // SAFETY: the event was made in `new` and is closed once
        let _ = unsafe { CloseHandle(self.event) };
    }
}
