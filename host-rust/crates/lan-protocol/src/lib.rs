//! Shared wire protocol for 局域网高清远控.
//!
//! Signaling uses JSON over WebSocket. Input, clipboard and session control
//! use JSON over a WebRTC DataChannel. File bytes travel over authenticated
//! LAN HTTP.

pub mod clipboard;
pub mod files;
pub mod input;
pub mod pairing;
pub mod signaling;

pub use clipboard::{ClipboardFile, ClipboardMessage, ControlPayload};
pub use files::{FileEntry, FileListResponse, FileUploadResponse};
pub use input::{code_to_vk, InputEvent, KeyModifiers, MouseButton};
pub use pairing::{pin_from_u32, pin_is_valid, PairRequest, PairResponse, PairingUri};
pub use signaling::{HostInfo, QualityPreset, SignalMessage};

/// Protocol revision spoken by host and clients.
pub const PROTOCOL_VERSION: u32 = 1;

/// Default LAN signaling / file-transfer port.
pub const DEFAULT_PORT: u16 = 17890;

/// DataChannel label used for input, clipboard and control.
pub const CONTROL_CHANNEL: &str = "control";

/// Custom URL scheme encoded in the pairing QR code.
pub const PAIRING_SCHEME: &str = "lanremote";
