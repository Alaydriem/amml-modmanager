use amml_api::{ComRef, D3d12Surface};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_DESC,
    D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
    ID3D12Device, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};

use crate::d3d12::d3d12_textures::D3d12Textures;
use crate::d3d12::frame_target::FrameTarget;
use crate::d3d12::retired_objects::RetiredObjects;
use crate::game_picture::GamePicture;
use crate::overlay_error::OverlayError;

/// The D3D12 twin of `GamePicture`, with its rules for sizes and formats. The texture is in the pixel shader resource
/// state between copies. A replaced texture lives on until the GPU has finished the frame that replaced it. Render
/// thread only. Dropping it releases everything at once: only when the GPU has finished every frame.
pub struct D3d12GamePicture {
    texture: Option<ID3D12Resource>,
    // the back buffer size and format the texture was made for
    width: u32,
    height: u32,
    format: u32,
    // the last copy into the texture succeeded
    copied: bool,
    // one for each size or format change among the frames in flight
    retired: RetiredObjects<ID3D12Resource>,
    failure_logged: bool,
}

impl D3d12GamePicture {
    pub fn new() -> Self {
        Self {
            texture: None,
            width: 0,
            height: 0,
            format: 0,
            copied: false,
            retired: RetiredObjects::new(),
            failure_logged: false,
        }
    }

    /// Copies the back buffer of `surface`, as drawn so far, into the picture. On an error the picture is not drawn
    /// until a later copy succeeds.
    pub fn refresh(&mut self, surface: &D3d12Surface<'_>) -> Result<(), OverlayError> {
        FrameTarget::with(surface, |target| {
            let texture = self.prepare(&target)?.clone();
            D3d12Textures::transition(
                target.list,
                &texture,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            let copied = surface.copy_back_buffer(ComRef::from_interface(&texture));
            D3d12Textures::transition(
                target.list,
                &texture,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            );
            self.set_copied(copied.is_ok());
            copied.map_err(|source| OverlayError::Copy { source })
        })
        .unwrap_or(Err(OverlayError::NoDevice))
    }

    /// The texture to copy the back buffer of `target` into, made when there is none for its size and format, in the
    /// pixel shader resource state. A remade texture holds no copy until `set_copied(true)`. A size of 0 or a format
    /// the picture cannot sample makes nothing, and leaves no picture to draw.
    pub fn prepare(&mut self, target: &FrameTarget<'_>) -> Result<&ID3D12Resource, OverlayError> {
        self.retired.release(target.completed, drop);
        let (width, height, format) = (target.width, target.height, target.format);
        if width == 0 || height == 0 || !GamePicture::supported(DXGI_FORMAT(format as i32)) {
            self.copied = false;
            return Err(OverlayError::PictureSurface { width, height, format });
        }
        if self.texture.is_none() || (width, height, format) != (self.width, self.height, self.format) {
            self.copied = false;
            if let Some(old) = self.texture.take() {
                self.retired.retire(target.frame, old);
            }
            match Self::create(target.device, width, height, format) {
                Ok(texture) => {
                    self.texture = Some(texture);
                    (self.width, self.height, self.format) = (width, height, format);
                }
                Err(error) => {
                    if !self.failure_logged {
                        self.failure_logged = true;
                        curia::warn!("game picture texture could not be made, layers that draw it show nothing", {
                            width: width,
                            height: height,
                            format: format
                        });
                    }
                    return Err(error);
                }
            }
        }
        self.texture.as_ref().ok_or(OverlayError::NoDevice)
    }

    /// Whether the copy into the texture `prepare` gave succeeded. A failed copy is not drawn.
    pub fn set_copied(&mut self, copied: bool) {
        self.copied = copied && self.texture.is_some();
    }

    /// The texture with the last successful copy, or `None` when there is none.
    pub fn texture(&self) -> Option<&ID3D12Resource> {
        self.texture.as_ref().filter(|_| self.copied)
    }

    fn create(device: &ID3D12Device, width: u32, height: u32, format: u32) -> Result<ID3D12Resource, OverlayError> {
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(width),
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: GamePicture::view_format(DXGI_FORMAT(format as i32)),
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        let mut texture: Option<ID3D12Resource> = None;
        // SAFETY: the heap properties and the description live for the call
        let result = unsafe {
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                None,
                &mut texture,
            )
        };
        OverlayError::created("game picture texture", result, texture)
    }
}

impl Default for D3d12GamePicture {
    fn default() -> Self {
        Self::new()
    }
}
