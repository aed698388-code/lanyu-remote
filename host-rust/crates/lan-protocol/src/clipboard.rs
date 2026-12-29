use serde::{Deserialize, Serialize};

/// A file currently present on the Windows clipboard (`CF_HDROP`) or offered
/// by a client for upload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardFile {
    pub id: String,
    pub name: String,
    pub size: u64,
    #[serde(default)]
    pub mime: Option<String>,
}

/// Clipboard / file-bridge messages on the control DataChannel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClipboardMessage {
    ClipboardText {
        text: String,
        /// Originating side; used to suppress echo.
        #[serde(default)]
        origin: Option<String>,
    },
    ClipboardFiles {
        files: Vec<ClipboardFile>,
        #[serde(default)]
        origin: Option<String>,
    },
    FileOffer {
        files: Vec<ClipboardFile>,
    },
    FileRequest {
        id: String,
    },
    FileReady {
        id: String,
        url: String,
    },
}

impl ClipboardMessage {
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(raw)
    }
}

/// Envelope that can carry either input or clipboard traffic on `control`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ControlPayload {
    Clipboard(ClipboardMessage),
    Input(crate::input::InputEvent),
}

impl ControlPayload {
    pub fn parse(raw: &str) -> Result<Self, serde_json::Error> {
        // Prefer clipboard tags that never overlap with input `t` values.
        if let Ok(clip) = ClipboardMessage::from_json(raw) {
            return Ok(Self::Clipboard(clip));
        }
        Ok(Self::Input(crate::input::InputEvent::from_json(raw)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn clipboard_text_roundtrip() {
        let msg = ClipboardMessage::ClipboardText {
            text: "你好，远控".into(),
            origin: Some("host".into()),
        };
        let json = msg.to_json().unwrap();
        assert_eq!(ClipboardMessage::from_json(&json).unwrap(), msg);
    }

    #[test]
    fn clipboard_files_roundtrip() {
        let msg = ClipboardMessage::ClipboardFiles {
            files: vec![ClipboardFile {
                id: "f1".into(),
                name: "报告.pdf".into(),
                size: 2048,
                mime: Some("application/pdf".into()),
            }],
            origin: Some("host".into()),
        };
        let json = msg.to_json().unwrap();
        assert!(json.contains("报告.pdf"));
        assert_eq!(ClipboardMessage::from_json(&json).unwrap(), msg);
    }

    #[test]
    fn control_payload_distinguishes_input_and_clipboard() {
        let input = r#"{"t":"wheel","dx":0,"dy":120}"#;
        match ControlPayload::parse(input).unwrap() {
            ControlPayload::Input(_) => {}
            other => panic!("expected input, got {other:?}"),
        }
        let clip = r#"{"t":"clipboard_text","text":"abc"}"#;
        match ControlPayload::parse(clip).unwrap() {
            ControlPayload::Clipboard(ClipboardMessage::ClipboardText { text, .. }) => {
                assert_eq!(text, "abc");
            }
            other => panic!("expected clipboard, got {other:?}"),
        }
    }
}
