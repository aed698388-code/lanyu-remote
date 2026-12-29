use serde::{Deserialize, Serialize};

/// File metadata returned by `GET /api/files`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub id: String,
    pub name: String,
    pub size: u64,
    #[serde(default)]
    pub mime: Option<String>,
    /// `clipboard` when sourced from host `CF_HDROP`, otherwise `inbox`.
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileListResponse {
    pub files: Vec<FileEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileUploadResponse {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub saved_as: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_list_json() {
        let resp = FileListResponse {
            files: vec![FileEntry {
                id: "abc".into(),
                name: "a.txt".into(),
                size: 3,
                mime: Some("text/plain".into()),
                source: "clipboard".into(),
            }],
        };
        let json = serde_json::to_string(&resp).unwrap();
        let back: FileListResponse = serde_json::from_str(&json).unwrap();
        assert_eq!(back, resp);
    }
}
