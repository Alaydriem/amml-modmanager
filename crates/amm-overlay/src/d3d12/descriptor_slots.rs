use windows::Win32::Graphics::Direct3D12::{
    D3D12_CPU_DESCRIPTOR_HANDLE, D3D12_DESCRIPTOR_HEAP_DESC, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
    D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, D3D12_GPU_DESCRIPTOR_HANDLE, ID3D12DescriptorHeap, ID3D12Device,
};

use crate::overlay_error::OverlayError;

/// A shader visible descriptor heap for texture views, and which of its places are free. A place is given back only
/// once the GPU no longer reads it.
pub struct DescriptorSlots {
    heap: ID3D12DescriptorHeap,
    // never longer than the capacity it was made with, so `put` allocates nothing
    free: Vec<u32>,
    step: u32,
}

impl DescriptorSlots {
    pub fn new(device: &ID3D12Device, capacity: u32) -> Result<Self, OverlayError> {
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: capacity,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        };
        // SAFETY: the description lives for the call
        let heap = unsafe { device.CreateDescriptorHeap(&desc) }
            .map_err(|source| OverlayError::Create { object: "texture descriptor heap", source })?;
        // SAFETY: a plain query of the device
        let step = unsafe { device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) };
        Ok(Self { heap, free: (0..capacity).rev().collect(), step })
    }

    /// A free place, or `None` when the heap is full.
    pub fn take(&mut self) -> Option<u32> {
        self.free.pop()
    }

    /// Gives a place from `take` back.
    pub fn put(&mut self, slot: u32) {
        self.free.push(slot);
    }

    pub fn heap(&self) -> &ID3D12DescriptorHeap {
        &self.heap
    }

    pub fn cpu(&self, slot: u32) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        // SAFETY: the heap is live
        let start = unsafe { self.heap.GetCPUDescriptorHandleForHeapStart() };
        D3D12_CPU_DESCRIPTOR_HANDLE { ptr: start.ptr + slot as usize * self.step as usize }
    }

    pub fn gpu(&self, slot: u32) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        // SAFETY: the heap is live and shader visible
        let start = unsafe { self.heap.GetGPUDescriptorHandleForHeapStart() };
        D3D12_GPU_DESCRIPTOR_HANDLE { ptr: start.ptr + u64::from(slot) * u64::from(self.step) }
    }
}
