use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, DefaultBodyLimit, Multipart, Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use lan_protocol::pairing::{PairRequest, PairResponse};
use lan_protocol::signaling::HostInfo;
use lan_protocol::PROTOCOL_VERSION;
use serde::Deserialize;
use tokio::sync::broadcast;
use tower_http::cors::CorsLayer;

use crate::capture::create_capturer;
use crate::clipboard::create_clipboard;
use crate::encode::{create_encoder, Codec, EncoderConfig};
use crate::files::FileStore;
use crate::input::create_injector;
use crate::net::lan_ipv4s;
use crate::pairing::{PairingState, PinCheck};
use crate::qr::pairing_uri;
use crate::session::run_session;

#[derive(Clone)]
pub struct HostConfig {
    pub bind: String,
    pub port: u16,
    pub pin: Option<String>,
    pub fps: u32,
    pub width: u32,
    pub height: u32,
    pub bitrate_kbps: u32,
    pub prefer_hardware: bool,
    pub mock_capture: bool,
    pub files_dir: PathBuf,
    pub host_name: String,
}

impl Default for HostConfig {
    fn default() -> Self {
        Self {
            bind: "0.0.0.0".into(),
            port: lan_protocol::DEFAULT_PORT,
            pin: None,
            fps: 60,
            width: 1920,
            height: 1080,
            bitrate_kbps: 12_000,
            prefer_hardware: true,
            mock_capture: !cfg!(windows),
            files_dir: std::env::temp_dir().join("lan-remote-host"),
            host_name: hostname::get()
                .ok()
                .and_then(|h| h.into_string().ok())
                .unwrap_or_else(|| "LAN-Host".into()),
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub cfg: HostConfig,
    pub pairing: Arc<PairingState>,
    pub files: FileStore,
    pub hub: SessionHub,
    pub encoder_name: String,
    pub capture_name: String,
    pub screen: (u32, u32),
}

impl AppState {
    pub fn new(cfg: HostConfig) -> anyhow::Result<Self> {
        let pairing = Arc::new(PairingState::new(cfg.pin.clone()));
        let files = FileStore::new(&cfg.files_dir)?;
        let mut capturer = create_capturer(cfg.mock_capture, (cfg.width, cfg.height));
        let screen = capturer.size();
        let capture_name = capturer.name().to_string();
        // Touch one frame so a broken DXGI device fails over before we advertise.
        let _ = capturer.capture();
        let encoder = create_encoder(EncoderConfig {
            width: cfg.width.min(screen.0).max(16) & !1,
            height: cfg.height.min(screen.1).max(16) & !1,
            fps: cfg.fps,
            bitrate_kbps: cfg.bitrate_kbps,
            prefer_hardware: cfg.prefer_hardware,
            codec: Codec::H264,
        })?;
        let encoder_name = encoder.name().to_string();
        let hub = SessionHub::new(
            cfg.clone(),
            pairing.clone(),
            files.clone(),
            screen,
            capture_name.clone(),
        );
        Ok(Self {
            cfg,
            pairing,
            files,
            hub,
            encoder_name,
            capture_name,
            screen,
        })
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/api/info", get(info))
        .route("/api/qr", get(qr_payload))
        .route("/api/pair", post(pair))
        .route("/api/files", get(list_files).post(upload_file))
        .route("/api/files/:id", get(download_file))
        .route("/ws", get(ws_upgrade))
        .layer(DefaultBodyLimit::max(512 * 1024 * 1024))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

pub async fn serve(state: AppState) -> anyhow::Result<()> {
    let addr: SocketAddr = format!("{}:{}", state.cfg.bind, state.cfg.port).parse()?;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("signaling listening on {addr}");
    axum::serve(
        listener,
        router(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}

async fn index() -> impl IntoResponse {
    (
        StatusCode::OK,
        "LAN Remote Host — use the Flutter client or /api/info\n",
    )
}

async fn info(State(state): State<AppState>) -> Json<HostInfo> {
    Json(HostInfo {
        name: state.cfg.host_name.clone(),
        protocol: PROTOCOL_VERSION,
        port: state.cfg.port,
        lan_ips: lan_ipv4s(),
        width: state.screen.0,
        height: state.screen.1,
        fps: state.cfg.fps,
        encoder: state.encoder_name.clone(),
        pairing_required: true,
    })
}

#[derive(Deserialize)]
struct QrQuery {
    ip: Option<String>,
}

/// The pairing URI embeds the plaintext PIN, so it must never be served to
/// the LAN: anyone who can read it can pair and take over the desktop.
/// Only the host machine itself (loopback) may fetch it, e.g. to render the
/// QR code on the host's own screen.
async fn qr_payload(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Query(q): Query<QrQuery>,
) -> Result<String, StatusCode> {
    if !peer.ip().is_loopback() {
        return Err(StatusCode::FORBIDDEN);
    }
    let ip = q.ip.unwrap_or_else(|| {
        lan_ipv4s()
            .into_iter()
            .next()
            .unwrap_or_else(|| "127.0.0.1".into())
    });
    Ok(pairing_uri(&ip, state.cfg.port, state.pairing.pin()))
}

async fn pair(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(req): Json<PairRequest>,
) -> Result<Json<PairResponse>, StatusCode> {
    match state.pairing.verify_pin_from(peer.ip(), &req.pin) {
        PinCheck::Ok => {}
        PinCheck::Wrong => return Err(StatusCode::UNAUTHORIZED),
        PinCheck::LockedOut => return Err(StatusCode::TOO_MANY_REQUESTS),
    }
    let client_id = req
        .client_id
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let (session_id, token) = state.pairing.issue(client_id);
    Ok(Json(PairResponse {
        token,
        session_id,
        host_name: state.cfg.host_name.clone(),
        protocol: PROTOCOL_VERSION,
    }))
}

fn bearer(headers: &HeaderMap, query_token: Option<&str>) -> Option<String> {
    if let Some(value) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(token) = value.strip_prefix("Bearer ") {
            return Some(token.to_string());
        }
    }
    query_token.map(|s| s.to_string())
}

#[derive(Deserialize)]
struct TokenQuery {
    token: Option<String>,
}

fn require_token(
    state: &AppState,
    headers: &HeaderMap,
    query: &TokenQuery,
) -> Result<String, StatusCode> {
    let token = bearer(headers, query.token.as_deref()).ok_or(StatusCode::UNAUTHORIZED)?;
    if state.pairing.validate_token(&token) {
        Ok(token)
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

async fn list_files(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<TokenQuery>,
) -> Result<Json<lan_protocol::files::FileListResponse>, StatusCode> {
    require_token(&state, &headers, &query)?;
    refresh_clipboard_files(&state);
    Ok(Json(state.files.list()))
}

async fn download_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<TokenQuery>,
    Path(id): Path<String>,
) -> Result<Response, StatusCode> {
    require_token(&state, &headers, &query)?;
    let (path, name, _size) = state.files.resolve(&id).ok_or(StatusCode::NOT_FOUND)?;
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    let mime = mime_guess::from_path(&path)
        .first_or_octet_stream()
        .to_string();
    let disposition = format!("attachment; filename=\"{}\"", name.replace('"', "_"));
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_DISPOSITION, disposition)
        .body(Body::from(bytes))
        .unwrap())
}

async fn upload_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<TokenQuery>,
    mut multipart: Multipart,
) -> Result<Json<lan_protocol::files::FileUploadResponse>, StatusCode> {
    require_token(&state, &headers, &query)?;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| StatusCode::BAD_REQUEST)?
    {
        let name = field
            .file_name()
            .map(|s| s.to_string())
            .unwrap_or_else(|| "upload.bin".into());
        let data = field.bytes().await.map_err(|_| StatusCode::BAD_REQUEST)?;
        let saved = state
            .files
            .save_upload(&name, &data)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        // Place uploaded files on the host clipboard so the local user can Ctrl+V.
        let mut clip = create_clipboard();
        let _ = clip.write_files(&[PathBuf::from(&saved.saved_as)]);
        return Ok(Json(saved));
    }
    Err(StatusCode::BAD_REQUEST)
}

async fn ws_upgrade(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: AppState) {
    if let Err(err) = run_session(socket, state, peer.ip()).await {
        tracing::warn!("session ended: {err:#}");
    }
}

fn refresh_clipboard_files(state: &AppState) {
    let mut clip = create_clipboard();
    if let Ok(crate::clipboard::ClipboardContent::Files(paths)) = clip.read() {
        state.files.sync_clipboard_paths(&paths);
    }
}

/// Shared runtime objects used by a live WebRTC session.
#[derive(Clone)]
pub struct SessionHub {
    pub cfg: HostConfig,
    pub pairing: Arc<PairingState>,
    pub files: FileStore,
    pub screen: (u32, u32),
    pub capture_name: String,
    pub stats_tx: broadcast::Sender<lan_protocol::signaling::SignalMessage>,
}

impl SessionHub {
    pub fn new(
        cfg: HostConfig,
        pairing: Arc<PairingState>,
        files: FileStore,
        screen: (u32, u32),
        capture_name: String,
    ) -> Self {
        let (stats_tx, _) = broadcast::channel(16);
        Self {
            cfg,
            pairing,
            files,
            screen,
            capture_name,
            stats_tx,
        }
    }

    pub fn injector(&self) -> Box<dyn crate::input::InputInjector> {
        create_injector(self.screen)
    }
}

// Silence unused import if Message is only used in session.
#[allow(dead_code)]
fn _msg_ty(_: Message) {}
