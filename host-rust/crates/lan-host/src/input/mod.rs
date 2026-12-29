mod mock;

#[cfg(windows)]
mod win;

pub use mock::MockInjector;

#[cfg(windows)]
pub use win::WindowsInjector;

use lan_protocol::input::InputEvent;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum InjectError {
    #[error("input injection failed: {0}")]
    Failed(String),
}

pub trait InputInjector: Send {
    fn inject(&mut self, event: InputEvent) -> Result<(), InjectError>;
    fn screen_size(&self) -> (u32, u32);
}

pub fn create_injector(screen: (u32, u32)) -> Box<dyn InputInjector> {
    #[cfg(windows)]
    {
        return Box::new(WindowsInjector::new(screen));
    }
    #[cfg(not(windows))]
    {
        Box::new(MockInjector::new(screen))
    }
}
