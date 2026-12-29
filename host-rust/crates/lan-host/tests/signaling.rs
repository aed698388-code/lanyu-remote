use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use lan_host::files::FileStore;
use lan_host::pairing::PairingState;
use lan_host::server::{router, AppState, HostConfig, SessionHub};
use lan_protocol::pairing::{PairRequest, PairResponse};
use lan_protocol::signaling::{HostInfo, SignalMessage};
use lan_protocol::PROTOCOL_VERSION;
use tokio_tungstenite::tungstenite::Message;

async fn spawn_host() -> (SocketAddr, AppState) {
    let dir = tempfile::tempdir().unwrap();
    let files_dir = dir.path().to_path_buf();
    // Keep the temp dir alive by leaking it for the test process lifetime.
    std::mem::forget(dir);

    let mut cfg = HostConfig::default();
    cfg.bind = "127.0.0.1".into();
    cfg.port = 0;
    cfg.pin = Some("482913".into());
    cfg.mock_capture = true;
    cfg.prefer_hardware = false;
    cfg.width = 64;
    cfg.height = 36;
    cfg.fps = 15;
    cfg.files_dir = files_dir;
    cfg.host_name = "test-host".into();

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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn info_and_pair_and_reject_bad_pin() {
    let (addr, _state) = spawn_host().await;
    let client = reqwest::Client::new();
    let info: HostInfo = client
        .get(format!("http://{addr}/api/info"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info.name, "test-host");
    assert_eq!(info.protocol, PROTOCOL_VERSION);
    assert!(info.pairing_required);

    let bad = client
        .post(format!("http://{addr}/api/pair"))
        .json(&PairRequest {
            pin: "000000".into(),
            client_id: Some("c".into()),
            client_name: Some("t".into()),
        })
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), 401);

    let ok: PairResponse = client
        .post(format!("http://{addr}/api/pair"))
        .json(&PairRequest {
            pin: "482913".into(),
            client_id: Some("c".into()),
            client_name: Some("t".into()),
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(!ok.token.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn websocket_hello_ok_and_offer() {
    let (addr, _state) = spawn_host().await;
    let url = format!("ws://{addr}/ws");
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let hello = SignalMessage::Hello {
        pin: "482913".into(),
        token: None,
        client_id: "tester".into(),
        client_name: "unit".into(),
        platform: "linux".into(),
        protocol: PROTOCOL_VERSION,
    };
    ws.send(Message::Text(hello.to_json().unwrap()))
        .await
        .unwrap();

    let mut saw_ok = false;
    let mut saw_offer = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
    while tokio::time::Instant::now() < deadline && !(saw_ok && saw_offer) {
        let next = tokio::time::timeout(Duration::from_secs(3), ws.next()).await;
        let Ok(Some(Ok(Message::Text(text)))) = next else {
            break;
        };
        match SignalMessage::from_json(&text).unwrap() {
            SignalMessage::HelloOk {
                token, host_name, ..
            } => {
                assert_eq!(host_name, "test-host");
                assert!(!token.is_empty());
                saw_ok = true;
            }
            SignalMessage::Offer { sdp } => {
                assert!(
                    sdp.contains("m=video")
                        || sdp.contains("H264")
                        || sdp.contains("h264")
                        || !sdp.is_empty()
                );
                saw_offer = true;
            }
            SignalMessage::HelloErr { reason } => panic!("hello failed: {reason}"),
            _ => {}
        }
    }
    assert!(saw_ok, "expected hello_ok");
    assert!(saw_offer, "expected webrtc offer");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn websocket_rejects_wrong_pin() {
    let (addr, _state) = spawn_host().await;
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/ws"))
        .await
        .unwrap();
    let hello = SignalMessage::Hello {
        pin: "111111".into(),
        token: None,
        client_id: "tester".into(),
        client_name: "unit".into(),
        platform: "linux".into(),
        protocol: PROTOCOL_VERSION,
    };
    ws.send(Message::Text(hello.to_json().unwrap()))
        .await
        .unwrap();
    let msg = tokio::time::timeout(Duration::from_secs(3), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    match msg {
        Message::Text(text) => match SignalMessage::from_json(&text).unwrap() {
            SignalMessage::HelloErr { reason } => assert_eq!(reason, "invalid_pin"),
            other => panic!("expected hello_err, got {other:?}"),
        },
        other => panic!("unexpected {other:?}"),
    }
}
