use lan_protocol::input::InputEvent;
use parking_lot::Mutex;

use super::{InjectError, InputInjector};

/// Records injected events for tests and non-Windows hosts.
pub struct MockInjector {
    screen: (u32, u32),
    pub events: Mutex<Vec<InputEvent>>,
}

impl MockInjector {
    pub fn new(screen: (u32, u32)) -> Self {
        Self {
            screen,
            events: Mutex::new(Vec::new()),
        }
    }

    pub fn snapshot(&self) -> Vec<InputEvent> {
        self.events.lock().clone()
    }
}

impl InputInjector for MockInjector {
    fn inject(&mut self, event: InputEvent) -> Result<(), InjectError> {
        self.events.lock().push(event.sanitized());
        Ok(())
    }

    fn screen_size(&self) -> (u32, u32) {
        self.screen
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lan_protocol::input::{InputEvent, MouseButton};

    #[test]
    fn records_sanitized_events() {
        let mut inj = MockInjector::new((1920, 1080));
        inj.inject(InputEvent::MouseMove {
            x: 1.5,
            y: 0.2,
            abs: true,
        })
        .unwrap();
        inj.inject(InputEvent::MouseBtn {
            btn: MouseButton::Left,
            down: true,
            x: None,
            y: None,
        })
        .unwrap();
        let ev = inj.snapshot();
        assert_eq!(ev.len(), 2);
        match &ev[0] {
            InputEvent::MouseMove { x, .. } => assert_eq!(*x, 1.0),
            other => panic!("{other:?}"),
        }
    }
}
