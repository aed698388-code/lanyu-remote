#![cfg(windows)]

use std::path::PathBuf;
use std::ptr;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

use super::{ClipboardBridge, ClipboardContent, ClipboardError};

pub struct WindowsClipboard {
    last_seq: u32,
}

impl WindowsClipboard {
    pub fn new() -> Self {
        Self { last_seq: 0 }
    }
}

impl Default for WindowsClipboard {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipboardBridge for WindowsClipboard {
    fn sequence(&self) -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    fn read(&mut self) -> Result<ClipboardContent, ClipboardError> {
        unsafe {
            let seq = GetClipboardSequenceNumber();
            self.last_seq = seq;
            OpenClipboard(HWND(ptr::null_mut()))
                .map_err(|e| ClipboardError::Failed(format!("OpenClipboard: {e}")))?;
            let result = read_open_clipboard();
            let _ = CloseClipboard();
            result
        }
    }

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        unsafe { write_unicode_text(text) }
    }

    fn write_files(&mut self, paths: &[PathBuf]) -> Result<(), ClipboardError> {
        unsafe { write_hdrop(paths) }
    }
}

unsafe fn read_open_clipboard() -> Result<ClipboardContent, ClipboardError> {
    if let Ok(handle) = GetClipboardData(CF_HDROP.0 as u32) {
        if !handle.0.is_null() {
            let hdrop = HDROP(handle.0);
            let count = DragQueryFileW(hdrop, 0xFFFFFFFF, None);
            let mut files = Vec::new();
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, None);
                let mut buf = vec![0u16; (len + 1) as usize];
                DragQueryFileW(hdrop, i, Some(&mut buf));
                let path = String::from_utf16_lossy(&buf[..len as usize]);
                files.push(PathBuf::from(path));
            }
            if !files.is_empty() {
                return Ok(ClipboardContent::Files(files));
            }
        }
    }
    if let Ok(handle) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
        if !handle.0.is_null() {
            let ptr = GlobalLock(windows::Win32::Foundation::HGLOBAL(handle.0)) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let text = String::from_utf16_lossy(slice);
                let _ = GlobalUnlock(windows::Win32::Foundation::HGLOBAL(handle.0));
                return Ok(ClipboardContent::Text(text));
            }
        }
    }
    Ok(ClipboardContent::Empty)
}

unsafe fn write_unicode_text(text: &str) -> Result<(), ClipboardError> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let bytes = wide.len() * 2;
    let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes)
        .map_err(|e| ClipboardError::Failed(format!("GlobalAlloc: {e}")))?;
    let ptr = GlobalLock(hmem) as *mut u16;
    if ptr.is_null() {
        return Err(ClipboardError::Failed("GlobalLock failed".into()));
    }
    ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
    let _ = GlobalUnlock(hmem);
    OpenClipboard(HWND(ptr::null_mut()))
        .map_err(|e| ClipboardError::Failed(format!("OpenClipboard: {e}")))?;
    let _ = EmptyClipboard();
    SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(hmem.0))
        .map_err(|e| ClipboardError::Failed(format!("SetClipboardData: {e}")))?;
    let _ = CloseClipboard();
    Ok(())
}

unsafe fn write_hdrop(paths: &[PathBuf]) -> Result<(), ClipboardError> {
    // DROPFILES { pFiles, pt, fNC, fWide } followed by a double-NUL UTF-16 list.
    let mut list: Vec<u16> = Vec::new();
    for p in paths {
        list.extend(p.to_string_lossy().encode_utf16());
        list.push(0);
    }
    list.push(0);
    let header_size = 20usize; // DWORD + POINT + BOOL + BOOL
    let bytes = header_size + list.len() * 2;
    let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes)
        .map_err(|e| ClipboardError::Failed(format!("GlobalAlloc: {e}")))?;
    let base = GlobalLock(hmem) as *mut u8;
    if base.is_null() {
        return Err(ClipboardError::Failed("GlobalLock failed".into()));
    }
    ptr::write_bytes(base, 0, bytes);
    ptr::write_unaligned(base as *mut u32, header_size as u32); // pFiles
    ptr::write_unaligned(base.add(16) as *mut i32, 1); // fWide = TRUE
    ptr::copy_nonoverlapping(
        list.as_ptr() as *const u8,
        base.add(header_size),
        list.len() * 2,
    );
    let _ = GlobalUnlock(hmem);
    OpenClipboard(HWND(ptr::null_mut()))
        .map_err(|e| ClipboardError::Failed(format!("OpenClipboard: {e}")))?;
    let _ = EmptyClipboard();
    SetClipboardData(CF_HDROP.0 as u32, HANDLE(hmem.0))
        .map_err(|e| ClipboardError::Failed(format!("SetClipboardData: {e}")))?;
    let _ = CloseClipboard();
    let _ = PCWSTR::null();
    Ok(())
}
