mod mock;

#[cfg(windows)]
mod dxgi;

pub use mock::MockCapturer;

#[cfg(windows)]
pub use dxgi::DxgiCapturer;

use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    Bgra8,
}

#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub format: PixelFormat,
    pub bgra: Vec<u8>,
    pub timestamp_ms: u64,
}

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("screen capture is not available: {0}")]
    Unavailable(String),
    #[error("capture timed out")]
    Timeout,
    #[error("capture device lost; recreate the capturer")]
    DeviceLost,
    #[error("{0}")]
    Other(String),
}

/// Desktop frame source. Windows uses DXGI Desktop Duplication; other
/// platforms (and tests) use [`MockCapturer`].
pub trait ScreenCapturer: Send {
    fn name(&self) -> &'static str;
    fn size(&self) -> (u32, u32);
    fn capture(&mut self) -> Result<CapturedFrame, CaptureError>;
}

/// Build the best capturer for this platform.
pub fn create_capturer(prefer_mock: bool, mock_size: (u32, u32)) -> Box<dyn ScreenCapturer> {
    if prefer_mock {
        return Box::new(MockCapturer::new(mock_size.0, mock_size.1));
    }
    #[cfg(windows)]
    {
        match DxgiCapturer::new() {
            Ok(c) => return Box::new(c),
            Err(err) => {
                tracing::warn!("DXGI Desktop Duplication unavailable ({err}); using mock frames");
            }
        }
    }
    Box::new(MockCapturer::new(mock_size.0, mock_size.1))
}
