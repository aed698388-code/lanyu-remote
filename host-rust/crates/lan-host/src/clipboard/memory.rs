use std::path::PathBuf;

use super::{ClipboardBridge, ClipboardContent, ClipboardError};

/// In-memory clipboard used on non-Windows hosts and in tests.
pub struct MemoryClipboard {
    seq: u32,
    content: ClipboardContent,
}

impl MemoryClipboard {
    pub fn new() -> Self {
        Self {
            seq: 1,
            content: ClipboardContent::Empty,
        }
    }
}

impl Default for MemoryClipboard {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipboardBridge for MemoryClipboard {
    fn sequence(&self) -> u32 {
        self.seq
    }

    fn read(&mut self) -> Result<ClipboardContent, ClipboardError> {
        Ok(self.content.clone())
    }

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.content = ClipboardContent::Text(text.to_string());
        self.seq = self.seq.wrapping_add(1);
        Ok(())
    }

    fn write_files(&mut self, paths: &[PathBuf]) -> Result<(), ClipboardError> {
        self.content = ClipboardContent::Files(paths.to_vec());
        self.seq = self.seq.wrapping_add(1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_clipboard_roundtrip() {
        let mut c = MemoryClipboard::new();
        c.write_text("hello").unwrap();
        assert_eq!(c.read().unwrap(), ClipboardContent::Text("hello".into()));
        let paths = vec![PathBuf::from("/tmp/a.txt")];
        c.write_files(&paths).unwrap();
        assert_eq!(c.read().unwrap(), ClipboardContent::Files(paths));
    }
}
