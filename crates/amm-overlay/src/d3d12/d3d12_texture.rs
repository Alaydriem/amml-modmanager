use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

/// One texture of `D3d12Textures`, in the pixel shader resource state between frames, with its descriptor place.
pub(crate) struct D3d12Texture {
    pub resource: ID3D12Resource,
    pub slot: u32,
    pub width: u32,
    pub height: u32,
}
