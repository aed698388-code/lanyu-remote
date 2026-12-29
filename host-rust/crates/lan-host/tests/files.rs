use std::net::SocketAddr;

use lan_host::files::FileStore;
use lan_host::pairing::PairingState;
use lan_host::server::{router, AppState, HostConfig, SessionHub};
use lan_protocol::files::{FileListResponse, FileUploadResponse};
use lan_protocol::pairing::{PairRequest, PairResponse};

async fn spawn_host() -> (SocketAddr, AppState) {
    let dir = tempfile::tempdir().unwrap();
    let files_dir = dir.path().to_path_buf();
    std::mem::forget(dir);

    let mut cfg = HostConfig::default();
    cfg.bind = "127.0.0.1".into();
    cfg.port = 0;
    cfg.pin = Some("482913".into());
    cfg.mock_capture = true;
    cfg.prefer_hardware = false;
    cfg.files_dir = files_dir;
    cfg.host_name = "file-host".into();

    let pairing = std::sync::Arc::new(PairingState::new(cfg.pin.clone()));
    let files = FileStore::new(&cfg.files_dir).unwrap();
    let hub = SessionHub::new(
        cfg.clone(),
        pairing.clone(),
        files.clone(),
        (64, 36),
        "mock".into(),
    );
    let state = AppState {
        cfg,
        pairing,
        files,
        hub,
        encoder_name: "openh264".into(),
        capture_name: "mock".into(),
        screen: (64, 36),
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router(state.clone());
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (addr, state)
}

async fn pair(addr: SocketAddr) -> String {
    let client = reqwest::Client::new();
    let ok: PairResponse = client
        .post(format!("http://{addr}/api/pair"))
        .json(&PairRequest {
            pin: "482913".into(),
            client_id: Some("files".into()),
            client_name: Some("files".into()),
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    ok.token
}

#[tokio::test]
async fn file_endpoints_require_token() {
    let (addr, _) = spawn_host().await;
    let client = reqwest::Client::new();
    let res = client
        .get(format!("http://{addr}/api/files"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 401);
}

#[tokio::test]
async fn upload_list_download_roundtrip() {
    let (addr, _) = spawn_host().await;
    let token = pair(addr).await;
    let client = reqwest::Client::new();

    let part = reqwest::multipart::Part::bytes(b"lan-remote-file".to_vec())
        .file_name("hello.txt")
        .mime_str("text/plain")
        .unwrap();
    let form = reqwest::multipart::Form::new().part("file", part);
    let uploaded: FileUploadResponse = client
        .post(format!("http://{addr}/api/files"))
        .bearer_auth(&token)
        .multipart(form)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(uploaded.name, "hello.txt");
    assert_eq!(uploaded.size, 15);

    let list: FileListResponse = client
        .get(format!("http://{addr}/api/files"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(list.files.iter().any(|f| f.id == uploaded.id));

    let bytes = client
        .get(format!("http://{addr}/api/files/{}", uploaded.id))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(&bytes[..], b"lan-remote-file");
}

#[tokio::test]
async fn clipboard_file_is_downloadable() {
    let (addr, state) = spawn_host().await;
    let src = state.files.root().join("clip-src.txt");
    std::fs::write(&src, b"from-clipboard").unwrap();
    state.files.sync_clipboard_paths(&[src]);

    let token = pair(addr).await;
    let client = reqwest::Client::new();
    let list: FileListResponse = client
        .get(format!("http://{addr}/api/files"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let entry = list
        .files
        .iter()
        .find(|f| f.source == "clipboard")
        .expect("clipboard file");
    let bytes = client
        .get(format!("http://{addr}/api/files/{}", entry.id))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(&bytes[..], b"from-clipboard");
}
