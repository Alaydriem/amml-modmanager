#![allow(unsafe_code)]

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_CREATE_DEVICE_FLAG, D3D11_QUERY_DESC, D3D11_QUERY_EVENT, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Query,
    ID3D11RenderTargetView, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::core::BOOL;

/// A WARP D3D11 device and an offscreen R8G8B8A8 render target.
pub struct WarpD3d11 {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    view: ID3D11RenderTargetView,
    done: ID3D11Query,
}

impl WarpD3d11 {
    pub fn new(width: u32, height: u32) -> Self {
        Self::create(width, height).unwrap_or_else(|error| panic!("WARP D3D11: {error}"))
    }

    fn create(width: u32, height: u32) -> windows::core::Result<Self> {
        let mut device = None;
        let mut ctx = None;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let query = D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 };
        // SAFETY: every description, slice and out pointer lives for its call, and the objects are of one device
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut ctx),
            )?;
            let (Some(device), Some(ctx)) = (device, ctx) else {
                panic!("WARP D3D11: no device");
            };
            let mut texture: Option<ID3D11Texture2D> = None;
            device.CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture = texture.unwrap_or_else(|| panic!("WARP D3D11: no texture"));
            let mut view = None;
            device.CreateRenderTargetView(&texture, None, Some(&mut view))?;
            let mut done = None;
            device.CreateQuery(&query, Some(&mut done))?;
            let (Some(view), Some(done)) = (view, done) else {
                panic!("WARP D3D11: no target");
            };
            Ok(Self { device, ctx, view, done })
        }
    }

    pub fn device(&self) -> &ID3D11Device {
        &self.device
    }

    pub fn context(&self) -> &ID3D11DeviceContext {
        &self.ctx
    }

    pub fn view(&self) -> &ID3D11RenderTargetView {
        &self.view
    }

    /// Waits until the GPU has run everything recorded so far.
    pub fn finish(&self) {
        let mut finished = BOOL(0);
        // SAFETY: the query is of this device, and the out value has the size of an event query
        unsafe {
            self.ctx.End(&self.done);
            self.ctx.Flush();
            while !finished.as_bool() {
                let out = std::ptr::from_mut(&mut finished).cast();
                if self.ctx.GetData(&self.done, Some(out), size_of::<BOOL>() as u32, 0).is_err() {
                    panic!("WARP D3D11: the query failed");
                }
            }
        }
    }
}
