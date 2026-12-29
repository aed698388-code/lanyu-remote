//! LAN remote-control host library.
//!
//! The binary (`lan-remote-host`) is a thin CLI around this crate so the
//! signaling server, file endpoints and protocol handling can be tested
//! without a Windows desktop.

pub mod capture;
pub mod clipboard;
pub mod encode;
pub mod files;
pub mod input;
pub mod net;
pub mod pairing;
pub mod qr;
pub mod server;
pub mod session;

pub use capture::{create_capturer, CaptureError, CapturedFrame, PixelFormat, ScreenCapturer};
pub use encode::{create_encoder, EncodedAccessUnit, EncoderConfig, VideoEncoder};
pub use pairing::PairingState;
pub use server::{serve, AppState, HostConfig};
