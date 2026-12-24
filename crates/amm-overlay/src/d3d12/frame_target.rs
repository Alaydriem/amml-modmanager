use amml_api::D3d12Surface;
use windows::Win32::Graphics::Direct3D12::{D3D12_CPU_DESCRIPTOR_HANDLE, ID3D12Device, ID3D12GraphicsCommandList};

/// What one frame of the D3D12 renderer draws with and on: the parts of a `D3d12Surface`, or of a device and list of
/// a test.
pub struct FrameTarget<'a> {
    pub device: &'a ID3D12Device,
    /// Open for recording.
    pub list: &'a ID3D12GraphicsCommandList,
    /// The render target view of the back buffer.
    pub target: D3D12_CPU_DESCRIPTOR_HANDLE,
    pub width: u32,
    pub height: u32,
    /// The `DXGI_FORMAT` of the back buffer.
    pub format: u32,
    /// The number of this frame. The number of a frame that was dropped is used again by the next one.
    pub frame: u64,
    /// The last frame number the GPU has finished.
    pub completed: u64,
}

impl FrameTarget<'_> {
    /// Runs `run` with the target of `surface`, borrowed for the call. `None` when the surface lends no device or
    /// list.
    pub fn with<R>(surface: &D3d12Surface<'_>, run: impl FnOnce(FrameTarget<'_>) -> R) -> Option<R> {
        let size = surface.size();
        let ran = surface.device().with(|device| {
            surface.list().with(|list| {
                run(FrameTarget {
                    device,
                    list,
                    target: surface.target(),
                    width: size.width,
                    height: size.height,
                    format: surface.format(),
                    frame: surface.frame(),
                    completed: surface.completed(),
                })
            })
        });
        ran.flatten()
    }
}
