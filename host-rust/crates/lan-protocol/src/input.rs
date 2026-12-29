use serde::{Deserialize, Serialize};

/// Pointer button identifiers used on the control DataChannel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Sticky modifier state sent with key events.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyModifiers {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub meta: bool,
}

/// Input events injected on the Windows host via `SendInput`.
///
/// Absolute coordinates are normalized to `0.0..=1.0` of the captured desktop.
/// Relative deltas are in host pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum InputEvent {
    MouseMove {
        x: f64,
        y: f64,
        #[serde(default = "default_true")]
        abs: bool,
    },
    MouseRel {
        dx: f64,
        dy: f64,
    },
    MouseBtn {
        btn: MouseButton,
        down: bool,
        #[serde(default)]
        x: Option<f64>,
        #[serde(default)]
        y: Option<f64>,
    },
    Wheel {
        dx: i32,
        dy: i32,
    },
    Key {
        /// Physical key code, e.g. `KeyA`, `Enter`, `Escape`.
        code: String,
        down: bool,
        #[serde(default)]
        mods: KeyModifiers,
        /// Optional Windows virtual-key code if the client already knows it.
        #[serde(default)]
        vk: Option<u16>,
    },
    /// Release every pressed key and button. Sent on focus loss / disconnect.
    ReleaseAll,
}

fn default_true() -> bool {
    true
}

impl InputEvent {
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(raw)
    }

    /// Clamp absolute coordinates into the unit square.
    pub fn sanitized(self) -> Self {
        match self {
            Self::MouseMove { x, y, abs } => Self::MouseMove {
                x: if abs { x.clamp(0.0, 1.0) } else { x },
                y: if abs { y.clamp(0.0, 1.0) } else { y },
                abs,
            },
            Self::MouseBtn { btn, down, x, y } => Self::MouseBtn {
                btn,
                down,
                x: x.map(|v| v.clamp(0.0, 1.0)),
                y: y.map(|v| v.clamp(0.0, 1.0)),
            },
            other => other,
        }
    }
}

/// Map a Flutter / USB physical key code to a Windows virtual-key code.
pub fn code_to_vk(code: &str) -> Option<u16> {
    Some(match code {
        "Escape" => 0x1B,
        "Digit1" => 0x31,
        "Digit2" => 0x32,
        "Digit3" => 0x33,
        "Digit4" => 0x34,
        "Digit5" => 0x35,
        "Digit6" => 0x36,
        "Digit7" => 0x37,
        "Digit8" => 0x38,
        "Digit9" => 0x39,
        "Digit0" => 0x30,
        "Minus" => 0xBD,
        "Equal" => 0xBB,
        "Backspace" => 0x08,
        "Tab" => 0x09,
        "KeyQ" => 0x51,
        "KeyW" => 0x57,
        "KeyE" => 0x45,
        "KeyR" => 0x52,
        "KeyT" => 0x54,
        "KeyY" => 0x59,
        "KeyU" => 0x55,
        "KeyI" => 0x49,
        "KeyO" => 0x4F,
        "KeyP" => 0x50,
        "BracketLeft" => 0xDB,
        "BracketRight" => 0xDD,
        "Enter" | "NumpadEnter" => 0x0D,
        "ControlLeft" => 0xA2,
        "ControlRight" => 0xA3,
        "KeyA" => 0x41,
        "KeyS" => 0x53,
        "KeyD" => 0x44,
        "KeyF" => 0x46,
        "KeyG" => 0x47,
        "KeyH" => 0x48,
        "KeyJ" => 0x4A,
        "KeyK" => 0x4B,
        "KeyL" => 0x4C,
        "Semicolon" => 0xBA,
        "Quote" => 0xDE,
        "Backquote" => 0xC0,
        "ShiftLeft" => 0xA0,
        "Backslash" => 0xDC,
        "KeyZ" => 0x5A,
        "KeyX" => 0x58,
        "KeyC" => 0x43,
        "KeyV" => 0x56,
        "KeyB" => 0x42,
        "KeyN" => 0x4E,
        "KeyM" => 0x4D,
        "Comma" => 0xBC,
        "Period" => 0xBE,
        "Slash" => 0xBF,
        "ShiftRight" => 0xA1,
        "NumpadMultiply" => 0x6A,
        "AltLeft" => 0xA4,
        "AltRight" => 0xA5,
        "Space" => 0x20,
        "CapsLock" => 0x14,
        "F1" => 0x70,
        "F2" => 0x71,
        "F3" => 0x72,
        "F4" => 0x73,
        "F5" => 0x74,
        "F6" => 0x75,
        "F7" => 0x76,
        "F8" => 0x77,
        "F9" => 0x78,
        "F10" => 0x79,
        "F11" => 0x7A,
        "F12" => 0x7B,
        "NumLock" => 0x90,
        "ScrollLock" => 0x91,
        "Numpad7" => 0x67,
        "Numpad8" => 0x68,
        "Numpad9" => 0x69,
        "NumpadSubtract" => 0x6D,
        "Numpad4" => 0x64,
        "Numpad5" => 0x65,
        "Numpad6" => 0x66,
        "NumpadAdd" => 0x6B,
        "Numpad1" => 0x61,
        "Numpad2" => 0x62,
        "Numpad3" => 0x63,
        "Numpad0" => 0x60,
        "NumpadDecimal" => 0x6E,
        "MetaLeft" | "OSLeft" => 0x5B,
        "MetaRight" | "OSRight" => 0x5C,
        "ContextMenu" => 0x5D,
        "ArrowLeft" => 0x25,
        "ArrowUp" => 0x26,
        "ArrowRight" => 0x27,
        "ArrowDown" => 0x28,
        "Insert" => 0x2D,
        "Delete" => 0x2E,
        "Home" => 0x24,
        "End" => 0x23,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "PrintScreen" => 0x2C,
        "Pause" => 0x13,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn mouse_move_roundtrip_and_clamp() {
        let ev = InputEvent::MouseMove {
            x: 1.4,
            y: -0.2,
            abs: true,
        }
        .sanitized();
        assert_eq!(
            ev,
            InputEvent::MouseMove {
                x: 1.0,
                y: 0.0,
                abs: true
            }
        );
        let json = ev.to_json().unwrap();
        assert!(json.contains("\"t\":\"mouse_move\""));
        assert_eq!(InputEvent::from_json(&json).unwrap(), ev);
    }

    #[test]
    fn key_event_with_modifiers() {
        let raw = r#"{"t":"key","code":"KeyC","down":true,"mods":{"ctrl":true,"alt":false,"shift":false,"meta":false}}"#;
        let ev = InputEvent::from_json(raw).unwrap();
        match ev {
            InputEvent::Key {
                code,
                down,
                mods,
                vk,
            } => {
                assert_eq!(code, "KeyC");
                assert!(down);
                assert!(mods.ctrl);
                assert!(vk.is_none());
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(code_to_vk("KeyC"), Some(0x43));
        assert_eq!(code_to_vk("Escape"), Some(0x1B));
        assert_eq!(code_to_vk("MetaLeft"), Some(0x5B));
    }

    #[test]
    fn wheel_and_buttons() {
        let wheel = InputEvent::Wheel { dx: 0, dy: -120 };
        assert_eq!(
            InputEvent::from_json(&wheel.to_json().unwrap()).unwrap(),
            wheel
        );
        let click = InputEvent::MouseBtn {
            btn: MouseButton::Right,
            down: true,
            x: Some(0.5),
            y: Some(0.25),
        };
        let json = click.to_json().unwrap();
        assert!(json.contains("\"btn\":\"right\""));
        assert_eq!(InputEvent::from_json(&json).unwrap(), click);
    }
}
