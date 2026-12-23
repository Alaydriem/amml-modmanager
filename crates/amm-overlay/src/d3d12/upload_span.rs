use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

/// Where `UploadRing` put some bytes.
pub struct UploadSpan {
    pub buffer: ID3D12Resource,
    /// The first byte, counted from the start of `buffer`.
    pub offset: u64,
    /// The GPU address of the first byte.
    pub address: u64,
}
