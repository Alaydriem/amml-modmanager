use std::collections::HashMap;
use std::mem::ManuallyDrop;

use amm_abi::types::AmmTextureDelta;
use amm_ffi::types::AmmHostLayer;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_GPU_DESCRIPTOR_HANDLE, D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT,
    D3D12_PLACED_SUBRESOURCE_FOOTPRINT, D3D12_RESOURCE_BARRIER, D3D12_RESOURCE_BARRIER_0,
    D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, D3D12_RESOURCE_BARRIER_FLAG_NONE, D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
    D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_STATE_COPY_DEST,
    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATES, D3D12_RESOURCE_TRANSITION_BARRIER,
    D3D12_SUBRESOURCE_FOOTPRINT, D3D12_TEXTURE_COPY_LOCATION, D3D12_TEXTURE_COPY_LOCATION_0,
    D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
    D3D12_TEXTURE_DATA_PITCH_ALIGNMENT, D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT, ID3D12DescriptorHeap, ID3D12Device,
    ID3D12GraphicsCommandList, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::core::Interface;

use crate::d3d12::d3d12_texture::D3d12Texture;
use crate::d3d12::descriptor_slots::DescriptorSlots;
use crate::d3d12::frame_target::FrameTarget;
use crate::d3d12::retired_objects::RetiredObjects;
use crate::d3d12::upload_ring::UploadRing;
use crate::overlay_error::OverlayError;
use crate::texture_rules::TextureRules;

/// The D3D12 twin of `TextureRegistry`: the GPU textures of every layer, keyed by owner slot and the owner's texture
/// id, under the same limits. A texture that is freed or replaced, and its descriptor, live on until the GPU has
/// finished the frame that freed it. Render thread only.
/// Dropping it releases everything at once: only when the GPU has finished every frame, as at a surface loss.
pub struct D3d12Textures {
    // one map per owner byte, so freeing an owner drops its map and no id of one owner meets another's
    owners: Vec<HashMap<u64, D3d12Texture>>,
    count: usize,
    slots: DescriptorSlots,
    // bounded by the places of `slots`: each entry holds one
    retired: RetiredObjects<D3d12Texture>,
    // the descriptor of the game picture, in the same heap as the textures so one heap serves every draw
    picture: Option<D3d12Texture>,
    frame: u64,
    limit_logged: bool,
    // the manager panel's refused upload was logged for this open
    manager_refusal_logged: bool,
}

impl D3d12Textures {
    const OWNER_SLOT_COUNT: u32 = 32;
    const OWNER_COUNT: usize = 256;
    // room for every texture to be replaced while the GPU still reads the old ones
    const DESCRIPTORS: u32 = 2 * TextureRules::MAX_TEXTURES as u32;

    pub fn new(device: &ID3D12Device) -> Result<Self, OverlayError> {
        Ok(Self {
            owners: (0..Self::OWNER_COUNT).map(|_| HashMap::new()).collect(),
            count: 0,
            slots: DescriptorSlots::new(device, Self::DESCRIPTORS)?,
            retired: RetiredObjects::new(),
            picture: None,
            frame: 0,
            limit_logged: false,
            manager_refusal_logged: false,
        })
    }

    /// Starts frame `frame`; `completed` is the last frame the GPU has finished. Call it before anything else of the
    /// frame: what is freed afterwards waits for this frame.
    pub fn begin(&mut self, frame: u64, completed: u64) {
        self.frame = frame;
        let slots = &mut self.slots;
        self.retired.release(completed, |texture| slots.put(texture.slot));
    }

    /// Creates, replaces or updates the textures `deltas` name for `owner`, as `TextureRegistry::apply` does, and
    /// records the copies on the list of `target`. An error means pixels did not reach a texture and are lost: the
    /// owner has to send its textures again. The other deltas are still applied.
    pub fn apply(
        &mut self,
        target: &FrameTarget<'_>,
        uploads: &mut UploadRing,
        owner: u8,
        deltas: &[AmmTextureDelta],
        bytes: &[u8],
    ) -> Result<(), OverlayError> {
        let mut outcome = Ok(());
        for delta in deltas {
            let Some(pixels) = TextureRules::pixels_of(delta, bytes) else {
                if owner == AmmHostLayer::MANAGER {
                    self.note_manager_refusal("delta pixels do not fit the mesh bytes", delta);
                }
                continue;
            };
            let applied = if delta.full != 0 {
                self.apply_full(target, uploads, owner, delta, pixels)
            } else {
                self.apply_partial(target, uploads, owner, delta, pixels)
            };
            outcome = outcome.and(applied);
        }
        outcome
    }

    /// Drops the textures `ids` of `owner`. Unknown ids are ignored.
    pub fn free(&mut self, owner: u8, ids: &[u64]) {
        for id in ids {
            if let Some(texture) = self.owners[usize::from(owner)].remove(id) {
                self.count -= 1;
                self.retired.retire(self.frame, texture);
            }
        }
    }

    /// Drops every texture of each owner whose bit is set in `owners` (bit N is slot N).
    pub fn free_owners(&mut self, owners: u32) {
        if owners == 0 {
            return;
        }
        for owner in 0..Self::OWNER_SLOT_COUNT {
            if owners & (1 << owner) == 0 {
                continue;
            }
            for (_, texture) in self.owners[owner as usize].drain() {
                self.count -= 1;
                self.retired.retire(self.frame, texture);
            }
        }
    }

    /// The descriptor of `owner`'s texture `id` in `heap`, or `None` when it does not exist.
    pub fn find(&self, owner: u8, id: u64) -> Option<D3D12_GPU_DESCRIPTOR_HANDLE> {
        self.owners[usize::from(owner)].get(&id).map(|texture| self.slots.gpu(texture.slot))
    }

    /// The resource of `owner`'s texture `id`.
    pub fn resource(&self, owner: u8, id: u64) -> Option<&ID3D12Resource> {
        self.owners[usize::from(owner)].get(&id).map(|texture| &texture.resource)
    }

    /// The shader visible heap the descriptors of `find` are in.
    pub fn heap(&self) -> &ID3D12DescriptorHeap {
        self.slots.heap()
    }

    /// The textures held, across every owner.
    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Drops every texture; the caller then tells the manager its textures are lost, so they come again. The GPU
    /// objects still wait for the frames that may use them.
    pub fn drop_all(&mut self) {
        for textures in self.owners.iter_mut() {
            for (_, texture) in textures.drain() {
                self.retired.retire(self.frame, texture);
            }
        }
        if let Some(picture) = self.picture.take() {
            self.retired.retire(self.frame, picture);
        }
        self.count = 0;
        self.limit_logged = false;
    }

    /// The descriptor of the game picture texture `resource`, which is in the pixel shader resource state: made on
    /// the first ask for it, and kept with a reference to it until another picture is asked for. `None` when the
    /// heap has no free place.
    pub(crate) fn picture_descriptor(
        &mut self,
        device: &ID3D12Device,
        resource: &ID3D12Resource,
    ) -> Option<D3D12_GPU_DESCRIPTOR_HANDLE> {
        if let Some(picture) = self.picture.as_ref().filter(|picture| picture.resource == *resource) {
            return Some(self.slots.gpu(picture.slot));
        }
        let slot = self.slots.take()?;
        // SAFETY: the resource is live and no frame in flight reads this free descriptor place
        unsafe { device.CreateShaderResourceView(resource, None, self.slots.cpu(slot)) };
        let picture = D3d12Texture { resource: resource.clone(), slot, width: 0, height: 0 };
        if let Some(old) = self.picture.replace(picture) {
            self.retired.retire(self.frame, old);
        }
        Some(self.slots.gpu(slot))
    }

    /// Re-arms the once-per-open log of a refused manager texture.
    pub fn manager_closed(&mut self) {
        self.manager_refusal_logged = false;
    }

    // the count the texture limit of `owner` is on
    fn held_for(&self, owner: u8) -> usize {
        if owner == AmmHostLayer::MANAGER {
            return self.count;
        }
        self.count - self.owners[usize::from(AmmHostLayer::MANAGER)].len()
    }

    // a full delta is create-or-replace. A texture of the same size is written in place: the lists run in order on one
    // queue and the barriers keep the copy after the earlier reads. A new one takes its own descriptor, so frames in
    // flight keep the old one
    fn apply_full(
        &mut self,
        target: &FrameTarget<'_>,
        uploads: &mut UploadRing,
        owner: u8,
        delta: &AmmTextureDelta,
        pixels: &[u8],
    ) -> Result<(), OverlayError> {
        let held = self.owners[usize::from(owner)].get(&delta.id);
        if let Some(texture) = held.filter(|texture| (texture.width, texture.height) == (delta.width, delta.height)) {
            return Self::overwrite(target, uploads, &texture.resource, (0, 0), delta, pixels);
        }
        if held.is_none() && !TextureRules::has_room(owner, self.held_for(owner)) {
            self.note_full(owner, delta);
            return Ok(());
        }
        // not a limit of the owner: the pixels do not come again unless the caller hears of it
        let Some(slot) = self.slots.take() else {
            self.note_full(owner, delta);
            return Err(OverlayError::NoDescriptor);
        };
        let resource = match Self::create(target.device, delta) {
            Ok(resource) => resource,
            Err(error) => {
                self.slots.put(slot);
                if owner == AmmHostLayer::MANAGER {
                    self.note_manager_refusal("CreateCommittedResource failed", delta);
                }
                curia::warn!("could not create a layer texture", {
                    owner: owner,
                    id: delta.id,
                    width: delta.width,
                    height: delta.height,
                    error: error.to_string()
                });
                return Ok(());
            }
        };
        if let Err(error) = Self::copy(target, uploads, &resource, (0, 0), delta, pixels) {
            self.slots.put(slot);
            return Err(error);
        }
        Self::transition(
            target.list,
            &resource,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        );
        // SAFETY: the resource is live and no frame in flight reads this free descriptor place
        unsafe { target.device.CreateShaderResourceView(&resource, None, self.slots.cpu(slot)) };
        let texture = D3d12Texture { resource, slot, width: delta.width, height: delta.height };
        match self.owners[usize::from(owner)].insert(delta.id, texture) {
            Some(old) => self.retired.retire(self.frame, old),
            None => self.count += 1,
        }
        Ok(())
    }

    fn apply_partial(
        &mut self,
        target: &FrameTarget<'_>,
        uploads: &mut UploadRing,
        owner: u8,
        delta: &AmmTextureDelta,
        pixels: &[u8],
    ) -> Result<(), OverlayError> {
        let Some(texture) = self.owners[usize::from(owner)].get(&delta.id) else {
            return Ok(());
        };
        if !TextureRules::fits(delta, texture.width, texture.height) {
            return Ok(());
        }
        Self::overwrite(target, uploads, &texture.resource, (delta.x, delta.y), delta, pixels)
    }

    // records the copy of the pixels of `delta` to `at` of `texture`, which is in the pixel shader resource state and
    // is left in it, also when the copy fails
    fn overwrite(
        target: &FrameTarget<'_>,
        uploads: &mut UploadRing,
        texture: &ID3D12Resource,
        at: (u32, u32),
        delta: &AmmTextureDelta,
        pixels: &[u8],
    ) -> Result<(), OverlayError> {
        Self::transition(
            target.list,
            texture,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        let copied = Self::copy(target, uploads, texture, at, delta, pixels);
        Self::transition(
            target.list,
            texture,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        );
        copied
    }

    // a new texture in the copy destination state
    fn create(device: &ID3D12Device, delta: &AmmTextureDelta) -> Result<ID3D12Resource, OverlayError> {
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(delta.width),
            Height: delta.height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        let mut resource: Option<ID3D12Resource> = None;
        // SAFETY: the heap properties and the description live for the call
        let result = unsafe {
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut resource,
            )
        };
        OverlayError::created("layer texture", result, resource)
    }

    // records the copy of the pixels of `delta` to `at` of `texture`, which is in the copy destination state
    fn copy(
        target: &FrameTarget<'_>,
        uploads: &mut UploadRing,
        texture: &ID3D12Resource,
        at: (u32, u32),
        delta: &AmmTextureDelta,
        pixels: &[u8],
    ) -> Result<(), OverlayError> {
        let row_bytes = delta.width as usize * TextureRules::BYTES_PER_PIXEL as usize;
        let pitch = row_bytes.next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT as usize);
        let align = u64::from(D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT);
        let span = uploads.write_rows(target.device, pixels, row_bytes, pitch, align)?;
        let destination = D3D12_TEXTURE_COPY_LOCATION {
            pResource: Self::borrowed(texture),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        let source = D3D12_TEXTURE_COPY_LOCATION {
            pResource: Self::borrowed(&span.buffer),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: span.offset,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                        Width: delta.width,
                        Height: delta.height,
                        Depth: 1,
                        RowPitch: pitch as u32,
                    },
                },
            },
        };
        // SAFETY: the footprint lies in the upload buffer as written above, the rectangle is inside the texture, and
        // both resources live until the GPU has run the list: the ring and `retired` keep them
        unsafe { target.list.CopyTextureRegion(&destination, at.0, at.1, 0, &source, None) };
        Ok(())
    }

    pub(crate) fn transition(
        list: &ID3D12GraphicsCommandList,
        resource: &ID3D12Resource,
        before: D3D12_RESOURCE_STATES,
        after: D3D12_RESOURCE_STATES,
    ) {
        let barrier = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: Self::borrowed(resource),
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    StateBefore: before,
                    StateAfter: after,
                }),
            },
        };
        // SAFETY: the barrier names a live resource of the list's device, in the state `before`
        unsafe { list.ResourceBarrier(&[barrier]) };
    }

    // the pointer of `resource` for a command description, with no reference of its own
    fn borrowed(resource: &ID3D12Resource) -> ManuallyDrop<Option<ID3D12Resource>> {
        // SAFETY: the value is never dropped, so it releases no reference, and it is used only while `resource` lives
        ManuallyDrop::new(Some(unsafe { ID3D12Resource::from_raw(resource.as_raw()) }))
    }

    fn note_full(&mut self, owner: u8, delta: &AmmTextureDelta) {
        if owner == AmmHostLayer::MANAGER {
            self.note_manager_refusal("texture registry is full", delta);
        }
        if !self.limit_logged {
            curia::warn!("texture registry is full, extra textures are not drawn", {
                limit: TextureRules::MAX_TEXTURES,
                owner: owner
            });
        }
        self.limit_logged = true;
    }

    // one line per panel open when an upload for the manager layer fails or is refused
    fn note_manager_refusal(&mut self, reason: &'static str, delta: &AmmTextureDelta) {
        if self.manager_refusal_logged {
            return;
        }
        self.manager_refusal_logged = true;
        curia::debug!("manager texture refused", {
            reason: reason,
            id: delta.id,
            width: delta.width,
            height: delta.height
        });
    }
}
