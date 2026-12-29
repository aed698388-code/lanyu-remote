use crate::capture::CapturedFrame;

/// Planar I420 buffer used by OpenH264.
pub struct I420Frame {
    pub width: usize,
    pub height: usize,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}

impl openh264::formats::YUVSource for I420Frame {
    fn dimensions(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    fn strides(&self) -> (usize, usize, usize) {
        (self.width, self.width / 2, self.width / 2)
    }

    fn y(&self) -> &[u8] {
        &self.y
    }

    fn u(&self) -> &[u8] {
        &self.u
    }

    fn v(&self) -> &[u8] {
        &self.v
    }
}

/// Convert packed BGRA to I420. Width and height must be even.
pub fn bgra_to_i420(frame: &CapturedFrame) -> I420Frame {
    let width = frame.width as usize & !1;
    let height = frame.height as usize & !1;
    let mut y_plane = vec![0u8; width * height];
    let mut u_plane = vec![0u8; (width / 2) * (height / 2)];
    let mut v_plane = vec![0u8; (width / 2) * (height / 2)];
    let stride = frame.stride as usize;

    for row in 0..height {
        for col in 0..width {
            let i = row * stride + col * 4;
            let b = frame.bgra[i] as i32;
            let g = frame.bgra[i + 1] as i32;
            let r = frame.bgra[i + 2] as i32;
            let y = ((66 * r + 129 * g + 25 * b + 128) >> 8) + 16;
            y_plane[row * width + col] = y.clamp(0, 255) as u8;
        }
    }

    for row in (0..height).step_by(2) {
        for col in (0..width).step_by(2) {
            let mut r = 0i32;
            let mut g = 0i32;
            let mut b = 0i32;
            for dy in 0..2 {
                for dx in 0..2 {
                    let i = (row + dy) * stride + (col + dx) * 4;
                    b += frame.bgra[i] as i32;
                    g += frame.bgra[i + 1] as i32;
                    r += frame.bgra[i + 2] as i32;
                }
            }
            r /= 4;
            g /= 4;
            b /= 4;
            let u = ((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128;
            let v = ((112 * r - 94 * g - 18 * b + 128) >> 8) + 128;
            let ui = (row / 2) * (width / 2) + (col / 2);
            u_plane[ui] = u.clamp(0, 255) as u8;
            v_plane[ui] = v.clamp(0, 255) as u8;
        }
    }

    I420Frame {
        width,
        height,
        y: y_plane,
        u: u_plane,
        v: v_plane,
    }
}

/// Nearest-neighbour scale of packed BGRA. Output dimensions are forced even.
pub fn scale_bgra(frame: &CapturedFrame, dst_w: u32, dst_h: u32) -> CapturedFrame {
    let dst_w = dst_w.max(2) & !1;
    let dst_h = dst_h.max(2) & !1;
    if frame.width == dst_w && frame.height == dst_h {
        return frame.clone();
    }
    let mut out = vec![0u8; (dst_w * dst_h * 4) as usize];
    for y in 0..dst_h {
        let sy = y * frame.height / dst_h;
        for x in 0..dst_w {
            let sx = x * frame.width / dst_w;
            let si = ((sy * frame.stride) + sx * 4) as usize;
            let di = ((y * dst_w + x) * 4) as usize;
            out[di..di + 4].copy_from_slice(&frame.bgra[si..si + 4]);
        }
    }
    CapturedFrame {
        width: dst_w,
        height: dst_h,
        stride: dst_w * 4,
        format: frame.format,
        bgra: out,
        timestamp_ms: frame.timestamp_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{MockCapturer, ScreenCapturer};

    #[test]
    fn i420_planes_match_even_dimensions() {
        let mut cap = MockCapturer::new(64, 36);
        let frame = cap.capture().unwrap();
        let yuv = bgra_to_i420(&frame);
        assert_eq!(yuv.width, 64);
        assert_eq!(yuv.height, 36);
        assert_eq!(yuv.y.len(), 64 * 36);
        assert_eq!(yuv.u.len(), 32 * 18);
        assert_eq!(yuv.v.len(), 32 * 18);
    }

    #[test]
    fn scale_produces_even_target() {
        let mut cap = MockCapturer::new(80, 45);
        let frame = cap.capture().unwrap();
        let scaled = scale_bgra(&frame, 64, 36);
        assert_eq!(scaled.width, 64);
        assert_eq!(scaled.height, 36);
        assert_eq!(scaled.bgra.len(), 64 * 36 * 4);
    }
}
