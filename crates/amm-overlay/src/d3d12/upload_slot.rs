use crate::d3d12::upload_buffer::UploadBuffer;

/// One place of `UploadRing`: its buffer, once a frame needed one.
#[derive(Default)]
pub(crate) struct UploadSlot {
    pub buffer: Option<UploadBuffer>,
    // the last frame that wrote the buffer
    pub frame: u64,
    pub used: u64,
}
