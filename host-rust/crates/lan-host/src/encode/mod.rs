mod ffmpeg;
mod openh264_enc;
mod yuv;

pub use ffmpeg::FfmpegEncoder;
pub use openh264_enc::OpenH264Encoder;
pub use yuv::{bgra_to_i420, scale_bgra, I420Frame};

use crate::capture::CapturedFrame;
use thiserror::Error;

#[derive(Debug, Clone)]
pub struct EncoderConfig {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub prefer_hardware: bool,
    pub codec: Codec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    H264,
    Hevc,
}

impl Default for EncoderConfig {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            fps: 60,
            bitrate_kbps: 12_000,
            prefer_hardware: true,
            codec: Codec::H264,
        }
    }
}

#[derive(Debug, Clone)]
pub struct EncodedAccessUnit {
    pub data: Vec<u8>,
    pub keyframe: bool,
    pub timestamp_ms: u64,
}

#[derive(Debug, Error)]
pub enum EncodeError {
    #[error("encoder init failed: {0}")]
    Init(String),
    #[error("encode failed: {0}")]
    Encode(String),
}

pub trait VideoEncoder: Send {
    fn name(&self) -> &str;
    fn encode(&mut self, frame: &CapturedFrame) -> Result<EncodedAccessUnit, EncodeError>;
    fn force_keyframe(&mut self);
    fn reconfigure(&mut self, cfg: EncoderConfig) -> Result<(), EncodeError>;
}

/// Pick NVENC / QSV / AMF / Media Foundation through FFmpeg when present,
/// otherwise fall back to in-process OpenH264.
pub fn create_encoder(cfg: EncoderConfig) -> Result<Box<dyn VideoEncoder>, EncodeError> {
    if cfg.prefer_hardware {
        if let Some(hw) = FfmpegEncoder::probe_hardware(cfg.codec) {
            match FfmpegEncoder::new(cfg.clone(), hw) {
                Ok(enc) => {
                    tracing::info!("using hardware encoder {}", enc.name());
                    return Ok(Box::new(enc));
                }
                Err(err) => tracing::warn!("hardware encoder failed ({err}); trying software"),
            }
        }
        if FfmpegEncoder::ffmpeg_available() {
            if let Ok(enc) = FfmpegEncoder::new(cfg.clone(), FfmpegKind::Libx264) {
                tracing::info!("using FFmpeg libx264 software encoder");
                return Ok(Box::new(enc));
            }
        }
    }
    tracing::info!("using OpenH264 software encoder");
    Ok(Box::new(OpenH264Encoder::new(cfg)?))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FfmpegKind {
    Nvenc,
    Qsv,
    Amf,
    MediaFoundation,
    Libx264,
    HevcNvenc,
    HevcQsv,
    HevcAmf,
}

impl FfmpegKind {
    pub fn codec_name(self) -> &'static str {
        match self {
            Self::Nvenc => "h264_nvenc",
            Self::Qsv => "h264_qsv",
            Self::Amf => "h264_amf",
            Self::MediaFoundation => "h264_mf",
            Self::Libx264 => "libx264",
            Self::HevcNvenc => "hevc_nvenc",
            Self::HevcQsv => "hevc_qsv",
            Self::HevcAmf => "hevc_amf",
        }
    }
}
