#![cfg(windows)]

use super::{CaptureError, CapturedFrame, PixelFormat, ScreenCapturer};
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIOutput1, IDXGIOutputDuplication, IDXGIResource, DXGI_ERROR_WAIT_TIMEOUT,
    DXGI_OUTDUPL_FRAME_INFO,
};

/// High-FPS, low-CPU desktop capture via DXGI Desktop Duplication.
pub struct DxgiCapturer {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    duplication: IDXGIOutputDuplication,
    staging: Option<ID3D11Texture2D>,
    width: u32,
    height: u32,
    last: Option<CapturedFrame>,
}

impl DxgiCapturer {
    pub fn new() -> Result<Self, CaptureError> {
        unsafe {
            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(|e| CaptureError::Unavailable(format!("D3D11CreateDevice: {e}")))?;
            let device =
                device.ok_or_else(|| CaptureError::Unavailable("no D3D11 device".into()))?;
            let context =
                context.ok_or_else(|| CaptureError::Unavailable("no D3D11 context".into()))?;
            let dxgi_device: IDXGIDevice = device
                .cast()
                .map_err(|e| CaptureError::Unavailable(format!("IDXGIDevice: {e}")))?;
            let adapter = dxgi_device
                .GetAdapter()
                .map_err(|e| CaptureError::Unavailable(format!("GetAdapter: {e}")))?;
            let output = adapter
                .EnumOutputs(0)
                .map_err(|e| CaptureError::Unavailable(format!("EnumOutputs: {e}")))?;
            let output1: IDXGIOutput1 = output
                .cast()
                .map_err(|e| CaptureError::Unavailable(format!("IDXGIOutput1: {e}")))?;
            let duplication = output1
                .DuplicateOutput(&device)
                .map_err(|e| CaptureError::Unavailable(format!("DuplicateOutput: {e}")))?;
            let desc = duplication.GetDesc();
            Ok(Self {
                device,
                context,
                duplication,
                staging: None,
                width: desc.ModeDesc.Width,
                height: desc.ModeDesc.Height,
                last: None,
            })
        }
    }

    unsafe fn copy_frame(
        &mut self,
        resource: IDXGIResource,
    ) -> Result<CapturedFrame, CaptureError> {
        let texture: ID3D11Texture2D = resource
            .cast()
            .map_err(|e| CaptureError::Other(format!("frame texture: {e}")))?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        texture.GetDesc(&mut desc);
        self.width = desc.Width;
        self.height = desc.Height;

        if self.staging.is_none() {
            let mut staging_desc = desc;
            staging_desc.Usage = D3D11_USAGE_STAGING;
            staging_desc.BindFlags = 0;
            staging_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            staging_desc.MiscFlags = 0;
            staging_desc.MipLevels = 1;
            staging_desc.ArraySize = 1;
            let mut staging = None;
            self.device
                .CreateTexture2D(&staging_desc, None, Some(&mut staging))
                .map_err(|e| CaptureError::Other(format!("CreateTexture2D: {e}")))?;
            self.staging = staging;
        }

        let staging = self
            .staging
            .as_ref()
            .ok_or_else(|| CaptureError::Other("missing staging texture".into()))?;
        self.context.CopyResource(staging, &texture);

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        self.context
            .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .map_err(|e| CaptureError::Other(format!("Map: {e}")))?;

        let width = self.width as usize;
        let height = self.height as usize;
        let mut bgra = vec![0u8; width * height * 4];
        for y in 0..height {
            let src = std::slice::from_raw_parts(
                (mapped.pData as *const u8).add(y * mapped.RowPitch as usize),
                width * 4,
            );
            let dst = &mut bgra[y * width * 4..(y + 1) * width * 4];
            dst.copy_from_slice(src);
        }
        self.context.Unmap(staging, 0);

        Ok(CapturedFrame {
            width: self.width,
            height: self.height,
            stride: self.width * 4,
            format: PixelFormat::Bgra8,
            bgra,
            timestamp_ms: now_ms(),
        })
    }
}

impl ScreenCapturer for DxgiCapturer {
    fn name(&self) -> &'static str {
        "dxgi"
    }

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn capture(&mut self) -> Result<CapturedFrame, CaptureError> {
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource: Option<IDXGIResource> = None;
            match self
                .duplication
                .AcquireNextFrame(16, &mut info, &mut resource)
            {
                Ok(()) => {}
                Err(err) if err.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                    return self.last.clone().ok_or(CaptureError::Timeout);
                }
                Err(_) => return Err(CaptureError::DeviceLost),
            }
            let result = match resource {
                Some(res) => self.copy_frame(res),
                None => Err(CaptureError::Other("empty DXGI frame".into())),
            };
            let _ = self.duplication.ReleaseFrame();
            let frame = result?;
            self.last = Some(frame.clone());
            Ok(frame)
        }
    }
}

fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
