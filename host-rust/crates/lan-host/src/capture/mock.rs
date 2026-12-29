use super::{CaptureError, CapturedFrame, PixelFormat, ScreenCapturer};

/// Synthetic BGRA generator used on non-Windows hosts and in tests.
pub struct MockCapturer {
    width: u32,
    height: u32,
    frame: u64,
}

impl MockCapturer {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width: width.max(16),
            height: height.max(16),
            frame: 0,
        }
    }
}

impl ScreenCapturer for MockCapturer {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn capture(&mut self) -> Result<CapturedFrame, CaptureError> {
        let w = self.width as usize;
        let h = self.height as usize;
        let mut bgra = vec![0u8; w * h * 4];
        let t = self.frame;
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                bgra[i] = ((x as u64 + t * 3) % 256) as u8;
                bgra[i + 1] = ((y as u64 + t * 2) % 256) as u8;
                bgra[i + 2] = ((x as u64 / 8 + y as u64 / 8 + t) % 256) as u8;
                bgra[i + 3] = 255;
            }
        }
        // Moving white bar so a viewer can see live frames.
        let bar = (t as usize * 8) % w;
        for y in 0..h {
            for dx in 0..12.min(w) {
                let x = (bar + dx) % w;
                let i = (y * w + x) * 4;
                bgra[i] = 255;
                bgra[i + 1] = 255;
                bgra[i + 2] = 255;
            }
        }
        self.frame = self.frame.wrapping_add(1);
        Ok(CapturedFrame {
            width: self.width,
            height: self.height,
            stride: self.width * 4,
            format: PixelFormat::Bgra8,
            bgra,
            timestamp_ms: t.saturating_mul(16),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_frames_have_expected_size_and_motion() {
        let mut cap = MockCapturer::new(64, 36);
        let a = cap.capture().unwrap();
        let b = cap.capture().unwrap();
        assert_eq!(a.width, 64);
        assert_eq!(a.height, 36);
        assert_eq!(a.bgra.len(), 64 * 36 * 4);
        assert_ne!(a.bgra, b.bgra);
    }
}
