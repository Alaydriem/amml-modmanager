use amml_api::amml_abi::{AmmlD3d12Surface, AmmlDrawSurface};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory4};
use windows::core::Interface;

/// A WARP D3D12 device, an open command list and an offscreen R8G8B8A8 target, lent to the manager as the D3D12
/// surface of a `FramePresent`. The list is never run.
pub struct WarpD3d12Surface {
    pub device: ID3D12Device,
    list: ID3D12GraphicsCommandList,
    _allocator: ID3D12CommandAllocator,
    _texture: ID3D12Resource,
    views: ID3D12DescriptorHeap,
}

impl WarpD3d12Surface {
    pub const SIDE: u32 = 256;

    pub fn new() -> Self {
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: plain creation calls; the out pointer is a writable local
        unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory1().unwrap();
            let adapter: IDXGIAdapter = factory.EnumWarpAdapter().unwrap();
            D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device).unwrap();
        }
        let device = device.unwrap();
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(Self::SIDE),
            Height: Self::SIDE,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };
        // SAFETY: the descriptions and out pointers live for their calls, and each object is made on this device
        unsafe {
            let allocator: ID3D12CommandAllocator =
                device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
            let mut texture: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(
                    &heap,
                    D3D12_HEAP_FLAG_NONE,
                    &desc,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                    None,
                    &mut texture,
                )
                .unwrap();
            let texture = texture.unwrap();
            let views: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                    NumDescriptors: 1,
                    ..Default::default()
                })
                .unwrap();
            device.CreateRenderTargetView(&texture, None, views.GetCPUDescriptorHandleForHeapStart());
            Self { device, list, _allocator: allocator, _texture: texture, views }
        }
    }

    /// What the loader's `prepare_d3d12` gives for this target.
    pub fn lent(&self, epoch: u64) -> AmmlD3d12Surface {
        AmmlD3d12Surface {
            size: AmmlD3d12Surface::SIZE_V1,
            version: 1,
            width: Self::SIDE,
            height: Self::SIDE,
            format: DXGI_FORMAT_R8G8B8A8_UNORM.0 as u32,
            _reserved: 0,
            device_epoch: epoch,
            device: self.device.as_raw(),
            list: self.list.as_raw(),
            // SAFETY: the heap is live
            target: unsafe { self.views.GetCPUDescriptorHandleForHeapStart() }.ptr,
            frame: 1,
            completed: 0,
        }
    }

    /// The draw surface a `FramePresent` carries on the D3D12 path: the size and format, and no object.
    pub fn surface(&self, epoch: u64) -> AmmlDrawSurface {
        AmmlDrawSurface {
            size: AmmlDrawSurface::SIZE_V1,
            version: 1,
            width: Self::SIDE,
            height: Self::SIDE,
            format: DXGI_FORMAT_R8G8B8A8_UNORM.0 as u32,
            wrapped: 1,
            _reserved: [0; 3],
            device_epoch: epoch,
            device: std::ptr::null_mut(),
            context: std::ptr::null_mut(),
            target: std::ptr::null_mut(),
            back_buffer: std::ptr::null_mut(),
        }
    }
}
