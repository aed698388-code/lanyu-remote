use serde::{Deserialize, Serialize};

/// Messages exchanged on `GET /ws`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SignalMessage {
    /// Client authenticates after the WebSocket is open.
    Hello {
        pin: String,
        #[serde(default)]
        token: Option<String>,
        client_id: String,
        client_name: String,
        platform: String,
        #[serde(default = "default_protocol")]
        protocol: u32,
    },
    HelloOk {
        session_id: String,
        token: String,
        host_name: String,
        width: u32,
        height: u32,
        fps: u32,
        protocol: u32,
    },
    HelloErr {
        reason: String,
    },
    Offer {
        sdp: String,
    },
    Answer {
        sdp: String,
    },
    Ice {
        candidate: String,
        #[serde(default, rename = "sdpMid")]
        sdp_mid: Option<String>,
        #[serde(default, rename = "sdpMLineIndex")]
        sdp_mline_index: Option<u16>,
    },
    Quality {
        width: u32,
        height: u32,
        fps: u32,
        bitrate_kbps: u32,
    },
    Stats {
        fps: f32,
        encode_ms: f32,
        bitrate_kbps: u32,
        width: u32,
        height: u32,
        capture_fps: f32,
    },
    Ping {
        t: u64,
    },
    Pong {
        t: u64,
    },
    Bye {
        #[serde(default)]
        reason: Option<String>,
    },
}

fn default_protocol() -> u32 {
    crate::PROTOCOL_VERSION
}

/// Public host metadata returned by `GET /api/info` (no secrets).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostInfo {
    pub name: String,
    pub protocol: u32,
    pub port: u16,
    pub lan_ips: Vec<String>,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub encoder: String,
    pub pairing_required: bool,
}

/// Named quality / FPS presets shown in the client HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityPreset {
    Smooth,
    Balanced,
    Hd,
    Ultra,
}

impl QualityPreset {
    pub fn params(self) -> (u32, u32, u32, u32) {
        match self {
            // width, height, fps, bitrate_kbps — height 0 means keep native aspect via scale
            Self::Smooth => (1280, 720, 30, 4000),
            Self::Balanced => (1600, 900, 45, 8000),
            Self::Hd => (1920, 1080, 60, 12000),
            Self::Ultra => (2560, 1440, 60, 20000),
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Smooth => "流畅 720p30",
            Self::Balanced => "均衡 900p45",
            Self::Hd => "高清 1080p60",
            Self::Ultra => "超清 1440p60",
        }
    }
}

impl SignalMessage {
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn hello_roundtrip() {
        let msg = SignalMessage::Hello {
            pin: "482913".into(),
            token: None,
            client_id: "c1".into(),
            client_name: "Pixel".into(),
            platform: "android".into(),
            protocol: 1,
        };
        let json = msg.to_json().unwrap();
        assert!(json.contains("\"type\":\"hello\""));
        assert_eq!(SignalMessage::from_json(&json).unwrap(), msg);
    }

    #[test]
    fn ice_uses_webrtc_field_names() {
        let msg = SignalMessage::Ice {
            candidate: "candidate:1 1 UDP 2122252543 192.168.1.8 54321 typ host".into(),
            sdp_mid: Some("0".into()),
            sdp_mline_index: Some(0),
        };
        let json = msg.to_json().unwrap();
        assert!(json.contains("\"sdpMid\":\"0\""));
        assert!(json.contains("\"sdpMLineIndex\":0"));
        assert_eq!(SignalMessage::from_json(&json).unwrap(), msg);
    }

    #[test]
    fn quality_preset_hd_is_1080p60() {
        let (w, h, fps, br) = QualityPreset::Hd.params();
        assert_eq!((w, h, fps, br), (1920, 1080, 60, 12000));
    }
}
