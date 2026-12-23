use windows::Win32::Graphics::Direct3D12::{
    D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_DESC,
    D3D12_RESOURCE_DIMENSION_BUFFER, D3D12_RESOURCE_STATE_GENERIC_READ, D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ID3D12Device,
    ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC};

use crate::overlay_error::OverlayError;

/// One buffer of an upload heap, mapped for as long as it lives.
pub(crate) struct UploadBuffer {
    pub resource: ID3D12Resource,
    // the address of the mapped first byte, kept as a number so the ring can move between threads
    mapped: usize,
    pub capacity: u64,
}

impl UploadBuffer {
    pub(crate) fn new(device: &ID3D12Device, capacity: u64) -> Result<Self, OverlayError> {
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: capacity,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_UNKNOWN,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut resource: Option<ID3D12Resource> = None;
        // SAFETY: the heap properties and the description live for the call
        let result = unsafe {
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_GENERIC_READ,
                None,
                &mut resource,
            )
        };
        let resource = OverlayError::created("upload buffer", result, resource)?;
        let mut mapped = std::ptr::null_mut();
        // SAFETY: subresource 0 of an upload buffer may stay mapped until the buffer is released
        unsafe { resource.Map(0, None, Some(&mut mapped)) }
            .map_err(|source| OverlayError::Create { object: "upload buffer mapping", source })?;
        Ok(Self { resource, mapped: mapped.expose_provenance(), capacity })
    }

    /// The mapped byte at `offset`, which is inside the capacity.
    pub(crate) fn at(&self, offset: u64) -> *mut u8 {
        std::ptr::with_exposed_provenance_mut::<u8>(self.mapped).wrapping_add(offset as usize)
    }
}
