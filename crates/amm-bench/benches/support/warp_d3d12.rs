// Shared by the `d3d12_draw` bench and the zero-allocation test, each of which uses a part of it. It is not in `src/`:
// no crate's sources name the game's queue or make a device of their own.
#![allow(unsafe_code, dead_code)]

use amm_overlay::FrameTarget;
use amml_api::amml_abi::AmmlD3d12Surface;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory4};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
use windows::core::Interface;

/// A WARP D3D12 device, an open command list and an offscreen R8G8B8A8 render target. Each `submit` is one frame: it
/// runs the list, waits for the GPU and opens the list again.
pub struct WarpD3d12 {
    device: ID3D12Device,
    list: ID3D12GraphicsCommandList,
    queue: ID3D12CommandQueue,
    allocator: ID3D12CommandAllocator,
    fence: ID3D12Fence,
    event: HANDLE,
    views: ID3D12DescriptorHeap,
    _texture: ID3D12Resource,
    width: u32,
    height: u32,
    submitted: u64,
}

impl WarpD3d12 {
    pub fn new(width: u32, height: u32) -> Self {
        Self::create(width, height).unwrap_or_else(|error| panic!("WARP D3D12: {error}"))
    }

    fn create(width: u32, height: u32) -> windows::core::Result<Self> {
        // SAFETY: every description and out pointer lives for its call, and the objects are of one device
        unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory1()?;
            let adapter: IDXGIAdapter = factory.EnumWarpAdapter()?;
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device)?;
            let device = device.unwrap_or_else(|| panic!("WARP D3D12: no device"));
            let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())?;
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
            let event = CreateEventW(None, false, false, None)?;
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(width),
                Height: height,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                ..Default::default()
            };
            let mut texture: Option<ID3D12Resource> = None;
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                None,
                &mut texture,
            )?;
            let texture = texture.unwrap_or_else(|| panic!("WARP D3D12: no target"));
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                NumDescriptors: 1,
                ..Default::default()
            })?;
            device.CreateRenderTargetView(&texture, None, views.GetCPUDescriptorHandleForHeapStart());
            Ok(Self {
                device,
                list,
                queue,
                allocator,
                fence,
                event,
                views,
                _texture: texture,
                width,
                height,
                submitted: 0,
            })
        }
    }

    /// The open list as the frame a renderer draws with, after the frames submitted so far.
    pub fn target(&self) -> FrameTarget<'_> {
        FrameTarget {
            device: &self.device,
            list: &self.list,
            // SAFETY: the heap is live
            target: unsafe { self.views.GetCPUDescriptorHandleForHeapStart() },
            width: self.width,
            height: self.height,
            format: DXGI_FORMAT_R8G8B8A8_UNORM.0 as u32,
            frame: self.submitted + 1,
            completed: self.submitted,
        }
    }

    /// The same frame as the loader lends it to a `FramePresent` listener.
    pub fn lent(&self) -> AmmlD3d12Surface {
        let target = self.target();
        AmmlD3d12Surface {
            size: AmmlD3d12Surface::SIZE_V1,
            version: 1,
            width: target.width,
            height: target.height,
            format: target.format,
            _reserved: 0,
            device_epoch: 1,
            device: self.device.as_raw(),
            list: self.list.as_raw(),
            target: target.target.ptr,
            frame: target.frame,
            completed: target.completed,
        }
    }

    /// Runs what the list holds, waits until the GPU is done and opens the list again.
    pub fn submit(&mut self) {
        self.submitted += 1;
        self.run().unwrap_or_else(|error| panic!("WARP D3D12 submit: {error}"));
    }

    fn run(&self) -> windows::core::Result<()> {
        // SAFETY: the list is open and recorded on this device; the wait ends before the allocator is reset
        unsafe {
            self.list.Close()?;
            self.queue.ExecuteCommandLists(&[Some(self.list.cast::<ID3D12CommandList>()?)]);
            self.queue.Signal(&self.fence, self.submitted)?;
            self.fence.SetEventOnCompletion(self.submitted, self.event)?;
            WaitForSingleObject(self.event, INFINITE);
            self.allocator.Reset()?;
            self.list.Reset(&self.allocator, None)
        }
    }
}

impl Drop for WarpD3d12 {
    fn drop(&mut self) {
        // SAFETY: the event was made in `create` and is closed once
        let _ = unsafe { CloseHandle(self.event) };
    }
}
