use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lan_protocol::files::{FileEntry, FileListResponse, FileUploadResponse};
use lan_protocol::ClipboardFile;
use parking_lot::Mutex;
use uuid::Uuid;

#[derive(Clone)]
struct StoredFile {
    id: String,
    name: String,
    path: PathBuf,
    size: u64,
    source: String,
}

/// Authenticated LAN file inbox plus the current host clipboard file set.
#[derive(Clone)]
pub struct FileStore {
    inner: Arc<Mutex<Inner>>,
}

struct Inner {
    root: PathBuf,
    files: HashMap<String, StoredFile>,
}

impl FileStore {
    pub fn new(root: impl Into<PathBuf>) -> std::io::Result<Self> {
        let root = root.into();
        fs::create_dir_all(root.join("inbox"))?;
        fs::create_dir_all(root.join("clipboard"))?;
        Ok(Self {
            inner: Arc::new(Mutex::new(Inner {
                root,
                files: HashMap::new(),
            })),
        })
    }

    pub fn root(&self) -> PathBuf {
        self.inner.lock().root.clone()
    }

    pub fn inbox_dir(&self) -> PathBuf {
        self.inner.lock().root.join("inbox")
    }

    /// Replace the advertised clipboard file set with the paths currently on
    /// the Windows clipboard (`CF_HDROP`).
    pub fn sync_clipboard_paths(&self, paths: &[PathBuf]) -> Vec<ClipboardFile> {
        let mut inner = self.inner.lock();
        inner.files.retain(|_, f| f.source != "clipboard");
        let mut out = Vec::new();
        for path in paths {
            if !path.is_file() {
                continue;
            }
            let name = path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "file".into());
            let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            let id = Uuid::new_v4().to_string();
            inner.files.insert(
                id.clone(),
                StoredFile {
                    id: id.clone(),
                    name: name.clone(),
                    path: path.clone(),
                    size,
                    source: "clipboard".into(),
                },
            );
            out.push(ClipboardFile {
                id,
                name,
                size,
                mime: mime_of(path),
            });
        }
        out
    }

    pub fn list(&self) -> FileListResponse {
        let inner = self.inner.lock();
        let mut files: Vec<FileEntry> = inner
            .files
            .values()
            .map(|f| FileEntry {
                id: f.id.clone(),
                name: f.name.clone(),
                size: f.size,
                mime: mime_of(&f.path),
                source: f.source.clone(),
            })
            .collect();
        files.sort_by(|a, b| a.name.cmp(&b.name));
        FileListResponse { files }
    }

    pub fn resolve(&self, id: &str) -> Option<(PathBuf, String, u64)> {
        let inner = self.inner.lock();
        inner
            .files
            .get(id)
            .map(|f| (f.path.clone(), f.name.clone(), f.size))
    }

    pub fn save_upload(&self, name: &str, bytes: &[u8]) -> std::io::Result<FileUploadResponse> {
        let safe = sanitize_filename(name);
        let mut inner = self.inner.lock();
        let dest = unique_path(&inner.root.join("inbox"), &safe);
        fs::write(&dest, bytes)?;
        let id = Uuid::new_v4().to_string();
        let size = bytes.len() as u64;
        inner.files.insert(
            id.clone(),
            StoredFile {
                id: id.clone(),
                name: safe.clone(),
                path: dest.clone(),
                size,
                source: "inbox".into(),
            },
        );
        Ok(FileUploadResponse {
            id,
            name: safe,
            size,
            saved_as: dest.to_string_lossy().into_owned(),
        })
    }
}

fn mime_of(path: &Path) -> Option<String> {
    mime_guess::from_path(path).first().map(|m| m.to_string())
}

pub fn sanitize_filename(name: &str) -> String {
    let trimmed = name
        .trim()
        .replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_");
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "upload.bin".into()
    } else {
        trimmed
    }
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let ext = Path::new(name)
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    for i in 1..10_000 {
        let p = dir.join(format!("{stem}-{i}{ext}"));
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{stem}-{}{ext}", Uuid::new_v4()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_and_list_and_resolve() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::new(dir.path()).unwrap();
        let saved = store.save_upload("笔记.txt", b"hello").unwrap();
        assert_eq!(saved.size, 5);
        let list = store.list();
        assert_eq!(list.files.len(), 1);
        let (path, name, size) = store.resolve(&saved.id).unwrap();
        assert_eq!(name, "笔记.txt");
        assert_eq!(size, 5);
        assert_eq!(fs::read(path).unwrap(), b"hello");
    }

    #[test]
    fn clipboard_paths_are_advertised() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("clip.txt");
        fs::write(&src, b"abc").unwrap();
        let store = FileStore::new(dir.path().join("store")).unwrap();
        let advertised = store.sync_clipboard_paths(&[src]);
        assert_eq!(advertised.len(), 1);
        assert_eq!(store.list().files[0].source, "clipboard");
    }

    #[test]
    fn sanitizes_path_traversal() {
        assert_eq!(sanitize_filename("../etc/passwd"), ".._etc_passwd");
        assert_eq!(sanitize_filename(""), "upload.bin");
    }
}
