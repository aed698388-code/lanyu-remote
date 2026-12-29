#![cfg(windows)]

use lan_protocol::input::{code_to_vk, InputEvent, KeyModifiers, MouseButton};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY,
};

use super::{InjectError, InputInjector};

pub struct WindowsInjector {
    screen: (u32, u32),
}

impl WindowsInjector {
    pub fn new(screen: (u32, u32)) -> Self {
        Self { screen }
    }
}

impl InputInjector for WindowsInjector {
    fn inject(&mut self, event: InputEvent) -> Result<(), InjectError> {
        match event.sanitized() {
            InputEvent::MouseMove { x, y, abs } => {
                if abs {
                    send_mouse_abs(x, y, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE, 0)
                } else {
                    send_mouse_rel(x as i32, y as i32)
                }
            }
            InputEvent::MouseRel { dx, dy } => send_mouse_rel(dx as i32, dy as i32),
            InputEvent::MouseBtn { btn, down, x, y } => {
                if let (Some(x), Some(y)) = (x, y) {
                    send_mouse_abs(x, y, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE, 0)?;
                }
                let flag = match (btn, down) {
                    (MouseButton::Left, true) => MOUSEEVENTF_LEFTDOWN,
                    (MouseButton::Left, false) => MOUSEEVENTF_LEFTUP,
                    (MouseButton::Right, true) => MOUSEEVENTF_RIGHTDOWN,
                    (MouseButton::Right, false) => MOUSEEVENTF_RIGHTUP,
                    (MouseButton::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
                    (MouseButton::Middle, false) => MOUSEEVENTF_MIDDLEUP,
                };
                send_mouse_abs(0.0, 0.0, flag, 0)
            }
            InputEvent::Wheel { dx, dy } => {
                if dy != 0 {
                    send_mouse_abs(0.0, 0.0, MOUSEEVENTF_WHEEL, dy)?;
                }
                if dx != 0 {
                    send_mouse_abs(0.0, 0.0, MOUSEEVENTF_HWHEEL, dx)?;
                }
                Ok(())
            }
            InputEvent::Key {
                code,
                down,
                mods,
                vk,
            } => {
                apply_modifiers(mods, down)?;
                let vk = vk
                    .or_else(|| code_to_vk(&code))
                    .ok_or_else(|| InjectError::Failed(format!("unknown key code {code}")))?;
                send_key(vk, down)
            }
            InputEvent::ReleaseAll => {
                for vk in [0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0x5B, 0x5C] {
                    let _ = send_key(vk, false);
                }
                let _ = send_mouse_abs(0.0, 0.0, MOUSEEVENTF_LEFTUP, 0);
                let _ = send_mouse_abs(0.0, 0.0, MOUSEEVENTF_RIGHTUP, 0);
                let _ = send_mouse_abs(0.0, 0.0, MOUSEEVENTF_MIDDLEUP, 0);
                Ok(())
            }
        }
    }

    fn screen_size(&self) -> (u32, u32) {
        self.screen
    }
}

fn apply_modifiers(mods: KeyModifiers, down: bool) -> Result<(), InjectError> {
    // Only force modifiers down; key-up of the main key does not lift them
    // because the client sends explicit modifier key events as well.
    if down {
        if mods.ctrl {
            send_key(0xA2, true)?;
        }
        if mods.alt {
            send_key(0xA4, true)?;
        }
        if mods.shift {
            send_key(0xA0, true)?;
        }
        if mods.meta {
            send_key(0x5B, true)?;
        }
    }
    Ok(())
}

fn send_mouse_abs(
    x: f64,
    y: f64,
    flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS,
    data: i32,
) -> Result<(), InjectError> {
    let abs_x = (x.clamp(0.0, 1.0) * 65535.0).round() as i32;
    let abs_y = (y.clamp(0.0, 1.0) * 65535.0).round() as i32;
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: abs_x,
                dy: abs_y,
                mouseData: data as u32,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    send_one(input)
}

fn send_mouse_rel(dx: i32, dy: i32) -> Result<(), InjectError> {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    send_one(input)
}

fn send_key(vk: u16, down: bool) -> Result<(), InjectError> {
    let mut flags = Default::default();
    if !down {
        flags = KEYEVENTF_KEYUP;
    }
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    send_one(input)
}

fn send_one(input: INPUT) -> Result<(), InjectError> {
    let sent = unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
    if sent == 1 {
        Ok(())
    } else {
        Err(InjectError::Failed("SendInput rejected the event".into()))
    }
}
