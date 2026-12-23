use windows::Win32::Graphics::Direct3D12::{ID3D12Device, ID3D12Resource};

use crate::d3d12::retired_objects::RetiredObjects;
use crate::d3d12::upload_buffer::UploadBuffer;
use crate::d3d12::upload_slot::UploadSlot;
use crate::d3d12::upload_span::UploadSpan;
use crate::overlay_error::OverlayError;

/// The CPU side of what a frame sends to the GPU: at most `MAX_BUFFERS` upload buffers, one for each frame the GPU
/// has not finished. A buffer is written again only once the GPU has finished the frame that used it, and grows to the
/// largest frame it had to hold. Dropping it releases every buffer at once: only when the GPU has finished every
/// frame.
pub struct UploadRing {
    slots: [UploadSlot; Self::MAX_BUFFERS],
    // the slot of this frame; None when every buffer is still in use
    current: Option<usize>,
    // buffers a frame outgrew
    outgrown: RetiredObjects<ID3D12Resource>,
    frame: u64,
    // the size of one buffer that would hold every write of this frame, alignment padding included
    frame_bytes: u64,
}

impl UploadRing {
    pub const MAX_BUFFERS: usize = 8;
    const MIN_BYTES: u64 = 1 << 20;
    const GRANULE_BYTES: u64 = 1 << 16;

    pub fn new() -> Self {
        Self { slots: Default::default(), current: None, outgrown: RetiredObjects::new(), frame: 0, frame_bytes: 0 }
    }

    /// Starts frame `frame`; `completed` is the last frame the GPU has finished. False when the GPU still uses every
    /// buffer: nothing can be written in this frame.
    pub fn begin(&mut self, frame: u64, completed: u64) -> bool {
        self.outgrown.release(completed, drop);
        self.frame = frame;
        self.frame_bytes = 0;
        // a buffer that was made comes before an empty slot, so no more are made than are in flight
        self.current = self
            .slots
            .iter()
            .position(|slot| slot.buffer.is_some() && slot.frame <= completed)
            .or_else(|| self.slots.iter().position(|slot| slot.buffer.is_none()));
        if let Some(current) = self.current {
            self.slots[current].used = 0;
        }
        self.current.is_some()
    }

    /// Copies `bytes` into the buffer of this frame, at a place that is a multiple of `align`.
    pub fn write(&mut self, device: &ID3D12Device, bytes: &[u8], align: u64) -> Result<UploadSpan, OverlayError> {
        let (span, to) = self.reserve(device, bytes.len() as u64, align)?;
        // SAFETY: `reserve` gave `bytes.len()` mapped bytes that no frame in flight reads
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len()) };
        Ok(span)
    }

    /// Copies the rows of `row_bytes` bytes in `bytes` to rows that start `pitch` bytes apart, the first at a
    /// multiple of `align`. `pitch` is at least `row_bytes`.
    pub(crate) fn write_rows(
        &mut self,
        device: &ID3D12Device,
        bytes: &[u8],
        row_bytes: usize,
        pitch: usize,
        align: u64,
    ) -> Result<UploadSpan, OverlayError> {
        let rows = bytes.chunks_exact(row_bytes);
        let size = (pitch * rows.len().saturating_sub(1) + row_bytes) as u64;
        let (span, to) = self.reserve(device, size, align)?;
        for (index, row) in rows.enumerate() {
            // SAFETY: `reserve` gave `size` mapped bytes, and row `index` ends at `index * pitch + row_bytes`
            unsafe { std::ptr::copy_nonoverlapping(row.as_ptr(), to.add(index * pitch), row.len()) };
        }
        Ok(span)
    }

    fn reserve(&mut self, device: &ID3D12Device, size: u64, align: u64) -> Result<(UploadSpan, *mut u8), OverlayError> {
        let Some(current) = self.current else {
            return Err(OverlayError::UploadBusy);
        };
        let slot = &mut self.slots[current];
        let frame_bytes = self.frame_bytes.next_multiple_of(align.max(1)) + size;
        let mut offset = slot.used.next_multiple_of(align.max(1));
        if slot.buffer.as_ref().is_none_or(|buffer| offset + size > buffer.capacity) {
            let doubled = slot.buffer.as_ref().map_or(0, |buffer| buffer.capacity * 2);
            let capacity = frame_bytes.max(doubled).max(Self::MIN_BYTES).next_multiple_of(Self::GRANULE_BYTES);
            let grown = UploadBuffer::new(device, capacity)?;
            // the list of this frame may already name the old buffer
            if let Some(old) = slot.buffer.replace(grown) {
                self.outgrown.retire(self.frame, old.resource);
            }
            offset = 0;
        }
        let Some(buffer) = slot.buffer.as_ref() else {
            return Err(OverlayError::UploadBusy);
        };
        slot.used = offset + size;
        slot.frame = self.frame;
        self.frame_bytes = frame_bytes;
        // SAFETY: the buffer is live
        let address = unsafe { buffer.resource.GetGPUVirtualAddress() } + offset;
        Ok((UploadSpan { buffer: buffer.resource.clone(), offset, address }, buffer.at(offset)))
    }
}

impl Default for UploadRing {
    fn default() -> Self {
        Self::new()
    }
}
