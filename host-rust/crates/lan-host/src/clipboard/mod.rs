mod memory;

#[cfg(windows)]
mod win;

pub use memory::MemoryClipboard;

#[cfg(windows)]
pub use win::WindowsClipboard;

use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardContent {
    Empty,
    Text(String),
    Files(Vec<PathBuf>),
}

#[derive(Debug, Error)]
pub enum ClipboardError {
    #[error("clipboard error: {0}")]
    Failed(String),
}

pub trait ClipboardBridge: Send {
    fn sequence(&self) -> u32;
    fn read(&mut self) -> Result<ClipboardContent, ClipboardError>;
    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError>;
    fn write_files(&mut self, paths: &[PathBuf]) -> Result<(), ClipboardError>;
}

pub fn create_clipboard() -> Box<dyn ClipboardBridge> {
    #[cfg(windows)]
    {
        return Box::new(WindowsClipboard::new());
    }
    #[cfg(not(windows))]
    {
        Box::new(MemoryClipboard::new())
    }
}
