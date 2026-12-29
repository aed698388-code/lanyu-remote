use openh264::encoder::{
    Encoder, EncoderConfig as Oh264Config, RateControlMode, SpsPpsStrategy, UsageType,
};
use openh264::OpenH264API;

use super::yuv::{bgra_to_i420, scale_bgra};
use super::{EncodeError, EncodedAccessUnit, EncoderConfig, VideoEncoder};
use crate::capture::CapturedFrame;

pub struct OpenH264Encoder {
    cfg: EncoderConfig,
    encoder: Encoder,
    force_idr: bool,
}

impl OpenH264Encoder {
    pub fn new(cfg: EncoderConfig) -> Result<Self, EncodeError> {
        let encoder = build_encoder(&cfg)?;
        Ok(Self {
            cfg,
            encoder,
            force_idr: true,
        })
    }
}

fn build_encoder(cfg: &EncoderConfig) -> Result<Encoder, EncodeError> {
    let oh = Oh264Config::new()
        .set_bitrate_bps(cfg.bitrate_kbps.saturating_mul(1000))
        .max_frame_rate(cfg.fps as f32)
        .usage_type(UsageType::ScreenContentRealTime)
        .rate_control_mode(RateControlMode::Bitrate)
        .enable_skip_frame(true)
        .sps_pps_strategy(SpsPpsStrategy::ConstantId);
    Encoder::with_api_config(OpenH264API::from_source(), oh)
        .map_err(|e| EncodeError::Init(e.to_string()))
}

impl VideoEncoder for OpenH264Encoder {
    fn name(&self) -> &str {
        "openh264"
    }

    fn encode(&mut self, frame: &CapturedFrame) -> Result<EncodedAccessUnit, EncodeError> {
        let scaled = if frame.width != self.cfg.width || frame.height != self.cfg.height {
            scale_bgra(frame, self.cfg.width, self.cfg.height)
        } else {
            frame.clone()
        };
        if self.force_idr {
            self.encoder.force_intra_frame();
            self.force_idr = false;
        }
        let yuv = bgra_to_i420(&scaled);
        let bitstream = self
            .encoder
            .encode(&yuv)
            .map_err(|e| EncodeError::Encode(e.to_string()))?;
        let data = bitstream.to_vec();
        let keyframe = data.windows(5).any(|w| {
            // Annex-B start code + IDR nal_unit_type 5
            (w[0] == 0 && w[1] == 0 && w[2] == 1 && (w[3] & 0x1f) == 5)
                || (w[0] == 0 && w[1] == 0 && w[2] == 0 && w[3] == 1 && (w[4] & 0x1f) == 5)
        }) || data
            .windows(4)
            .any(|w| w[0] == 0 && w[1] == 0 && w[2] == 1 && (w[3] & 0x1f) == 5);
        Ok(EncodedAccessUnit {
            data,
            keyframe,
            timestamp_ms: frame.timestamp_ms,
        })
    }

    fn force_keyframe(&mut self) {
        self.force_idr = true;
    }

    fn reconfigure(&mut self, cfg: EncoderConfig) -> Result<(), EncodeError> {
        self.encoder = build_encoder(&cfg)?;
        self.cfg = cfg;
        self.force_idr = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{MockCapturer, ScreenCapturer};

    #[test]
    fn openh264_encodes_mock_frame() {
        let cfg = EncoderConfig {
            width: 64,
            height: 36,
            fps: 30,
            bitrate_kbps: 500,
            prefer_hardware: false,
            codec: super::super::Codec::H264,
        };
        let mut enc = OpenH264Encoder::new(cfg).expect("encoder");
        let mut cap = MockCapturer::new(64, 36);
        let frame = cap.capture().unwrap();
        let au = enc.encode(&frame).expect("encode");
        assert!(!au.data.is_empty(), "bitstream should not be empty");
        assert!(
            au.data.windows(3).any(|w| w == [0, 0, 1]),
            "expected Annex-B start codes"
        );
    }
}
