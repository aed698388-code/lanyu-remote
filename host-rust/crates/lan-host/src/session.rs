use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket};
use lan_protocol::clipboard::{ClipboardMessage, ControlPayload};
use lan_protocol::input::InputEvent;
use lan_protocol::signaling::SignalMessage;
use lan_protocol::{CONTROL_CHANNEL, PROTOCOL_VERSION};
use tokio::sync::{mpsc, Mutex};
use webrtc::api::interceptor_registry::register_default_interceptors;
use webrtc::api::media_engine::{MediaEngine, MIME_TYPE_H264};
use webrtc::api::APIBuilder;
use webrtc::data_channel::data_channel_message::DataChannelMessage;
use webrtc::data_channel::RTCDataChannel;
use webrtc::ice_transport::ice_candidate::RTCIceCandidateInit;
use webrtc::interceptor::registry::Registry;
use webrtc::media::Sample;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::peer_connection_state::RTCPeerConnectionState;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::peer_connection::RTCPeerConnection;
use webrtc::rtp_transceiver::rtp_codec::RTCRtpCodecCapability;
use webrtc::track::track_local::track_local_static_sample::TrackLocalStaticSample;
use webrtc::track::track_local::TrackLocal;

use crate::capture::create_capturer;
use crate::clipboard::{create_clipboard, ClipboardContent};
use crate::encode::{create_encoder, Codec, EncoderConfig};
use crate::pairing::PinCheck;
use crate::server::AppState;

pub use crate::server::SessionHub;

pub async fn run_session(
    mut socket: WebSocket,
    state: AppState,
    peer_ip: IpAddr,
) -> anyhow::Result<()> {
    let hello = wait_hello(&mut socket).await?;
    let (pin, token, client_id, client_name, platform) = match hello {
        SignalMessage::Hello {
            pin,
            token,
            client_id,
            client_name,
            platform,
            protocol,
        } => {
            if protocol != 0 && protocol != PROTOCOL_VERSION {
                send_signal(
                    &mut socket,
                    &SignalMessage::HelloErr {
                        reason: format!("unsupported protocol {protocol}"),
                    },
                )
                .await?;
                anyhow::bail!("protocol mismatch");
            }
            (pin, token, client_id, client_name, platform)
        }
        _ => {
            send_signal(
                &mut socket,
                &SignalMessage::HelloErr {
                    reason: "expected hello".into(),
                },
            )
            .await?;
            anyhow::bail!("expected hello");
        }
    };

    let authed = token
        .as_deref()
        .map(|t| state.pairing.validate_token(t))
        .unwrap_or(false)
        || matches!(
            state.pairing.verify_pin_from(peer_ip, &pin),
            PinCheck::Ok
        );
    if !authed {
        send_signal(
            &mut socket,
            &SignalMessage::HelloErr {
                reason: "invalid_pin".into(),
            },
        )
        .await?;
        anyhow::bail!("invalid pin");
    }

    let (session_id, issued) =
        if let Some(existing) = token.filter(|t| state.pairing.validate_token(t)) {
            (uuid::Uuid::new_v4().to_string(), existing)
        } else {
            state.pairing.issue(&client_id)
        };

    tracing::info!("client {client_name} ({platform}) paired as {session_id}");
    send_signal(
        &mut socket,
        &SignalMessage::HelloOk {
            session_id: session_id.clone(),
            token: issued.clone(),
            host_name: state.cfg.host_name.clone(),
            width: state.screen.0,
            height: state.screen.1,
            fps: state.cfg.fps,
            protocol: PROTOCOL_VERSION,
        },
    )
    .await?;

    let (ice_tx, mut ice_rx) = mpsc::unbounded_channel::<SignalMessage>();
    let (ctrl_tx, mut ctrl_rx) = mpsc::unbounded_channel::<String>();
    let pc = build_peer(ice_tx.clone()).await?;
    let video_track = Arc::new(TrackLocalStaticSample::new(
        RTCRtpCodecCapability {
            mime_type: MIME_TYPE_H264.to_owned(),
            ..Default::default()
        },
        "video".to_owned(),
        "lan-remote".to_owned(),
    ));
    let rtp_sender = pc
        .add_track(Arc::clone(&video_track) as Arc<dyn TrackLocal + Send + Sync>)
        .await?;
    tokio::spawn(async move {
        let mut buf = vec![0u8; 1500];
        while rtp_sender.read(&mut buf).await.is_ok() {}
    });

    let dc = pc.create_data_channel(CONTROL_CHANNEL, None).await?;
    bind_data_channel(dc.clone(), ctrl_tx.clone(), state.clone());

    let offer = pc.create_offer(None).await?;
    pc.set_local_description(offer.clone()).await?;
    send_signal(
        &mut socket,
        &SignalMessage::Offer {
            sdp: offer.sdp.clone(),
        },
    )
    .await?;

    let quality = Arc::new(Mutex::new(EncoderConfig {
        width: state.cfg.width.min(state.screen.0).max(16) & !1,
        height: state.cfg.height.min(state.screen.1).max(16) & !1,
        fps: state.cfg.fps,
        bitrate_kbps: state.cfg.bitrate_kbps,
        prefer_hardware: state.cfg.prefer_hardware,
        codec: Codec::H264,
    }));

    let streaming = Arc::new(std::sync::atomic::AtomicBool::new(true));
    spawn_capture_loop(
        video_track.clone(),
        state.clone(),
        quality.clone(),
        streaming.clone(),
    );
    spawn_clipboard_loop(state.clone(), dc.clone(), streaming.clone());

    let mut ping = tokio::time::interval(Duration::from_secs(2));
    loop {
        tokio::select! {
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(msg) = SignalMessage::from_json(&text) {
                            match msg {
                                SignalMessage::Answer { sdp } => {
                                    let desc = RTCSessionDescription::answer(sdp)?;
                                    pc.set_remote_description(desc).await?;
                                }
                                SignalMessage::Ice { candidate, sdp_mid, sdp_mline_index } => {
                                    let _ = pc.add_ice_candidate(RTCIceCandidateInit {
                                        candidate,
                                        sdp_mid,
                                        sdp_mline_index,
                                        username_fragment: None,
                                    }).await;
                                }
                                SignalMessage::Quality { width, height, fps, bitrate_kbps } => {
                                    let mut q = quality.lock().await;
                                    q.width = width.max(16) & !1;
                                    q.height = height.max(16) & !1;
                                    q.fps = fps.clamp(10, 120);
                                    q.bitrate_kbps = bitrate_kbps.clamp(500, 50_000);
                                }
                                SignalMessage::Ping { t } => {
                                    send_signal(&mut socket, &SignalMessage::Pong { t }).await?;
                                }
                                SignalMessage::Bye { .. } => break,
                                _ => {}
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(err)) => {
                        tracing::debug!("ws error: {err}");
                        break;
                    }
                }
            }
            Some(ice) = ice_rx.recv() => {
                send_signal(&mut socket, &ice).await?;
            }
            Some(ctrl) = ctrl_rx.recv() => {
                // Control messages that must go back over WS are rare; most
                // clipboard traffic stays on the DataChannel.
                let _ = ctrl;
            }
            _ = ping.tick() => {
                if pc.connection_state() == RTCPeerConnectionState::Failed
                    || pc.connection_state() == RTCPeerConnectionState::Closed
                {
                    break;
                }
            }
        }
    }

    streaming.store(false, std::sync::atomic::Ordering::SeqCst);
    let _ = pc.close().await;
    Ok(())
}

async fn wait_hello(socket: &mut WebSocket) -> anyhow::Result<SignalMessage> {
    let timeout = tokio::time::sleep(Duration::from_secs(15));
    tokio::pin!(timeout);
    loop {
        tokio::select! {
            _ = &mut timeout => anyhow::bail!("hello timeout"),
            msg = socket.recv() => {
                match msg {
                    Some(Ok(Message::Text(text))) => return Ok(SignalMessage::from_json(&text)?),
                    Some(Ok(Message::Close(_))) | None => anyhow::bail!("closed before hello"),
                    _ => {}
                }
            }
        }
    }
}

async fn send_signal(socket: &mut WebSocket, msg: &SignalMessage) -> anyhow::Result<()> {
    socket
        .send(Message::Text(msg.to_json()?))
        .await
        .map_err(|e| anyhow::anyhow!(e))?;
    Ok(())
}

async fn build_peer(
    ice_tx: mpsc::UnboundedSender<SignalMessage>,
) -> anyhow::Result<Arc<RTCPeerConnection>> {
    let mut media = MediaEngine::default();
    media.register_default_codecs()?;
    let mut registry = Registry::new();
    registry = register_default_interceptors(registry, &mut media)?;
    let api = APIBuilder::new()
        .with_media_engine(media)
        .with_interceptor_registry(registry)
        .build();
    // LAN-only: host candidates are enough; no STUN/TURN.
    let pc = Arc::new(api.new_peer_connection(RTCConfiguration::default()).await?);
    pc.on_ice_candidate(Box::new(move |cand| {
        let ice_tx = ice_tx.clone();
        Box::pin(async move {
            if let Some(c) = cand {
                if let Ok(json) = c.to_json() {
                    let _ = ice_tx.send(SignalMessage::Ice {
                        candidate: json.candidate,
                        sdp_mid: json.sdp_mid,
                        sdp_mline_index: json.sdp_mline_index,
                    });
                }
            }
        })
    }));
    Ok(pc)
}

fn bind_data_channel(
    dc: Arc<RTCDataChannel>,
    _ctrl_tx: mpsc::UnboundedSender<String>,
    state: AppState,
) {
    let dc_open = dc.clone();
    dc.on_open(Box::new(move || {
        tracing::info!("control datachannel open");
        let _ = dc_open;
        Box::pin(async {})
    }));

    let state_msg = state.clone();
    dc.on_message(Box::new(move |msg: DataChannelMessage| {
        let state = state_msg.clone();
        Box::pin(async move {
            if !msg.is_string {
                return;
            }
            let Ok(text) = String::from_utf8(msg.data.to_vec()) else {
                return;
            };
            handle_control(&state, &text);
        })
    }));
}

fn handle_control(state: &AppState, text: &str) {
    match ControlPayload::parse(text) {
        Ok(ControlPayload::Input(event)) => {
            let mut injector = state.hub.injector();
            if let Err(err) = injector.inject(event) {
                tracing::debug!("inject failed: {err}");
            }
        }
        Ok(ControlPayload::Clipboard(ClipboardMessage::ClipboardText { text, origin })) => {
            if origin.as_deref() == Some("host") {
                return;
            }
            let mut clip = create_clipboard();
            let _ = clip.write_text(&text);
        }
        Ok(ControlPayload::Clipboard(ClipboardMessage::ClipboardFiles { files, origin })) => {
            if origin.as_deref() == Some("host") {
                return;
            }
            tracing::info!("client advertised {} clipboard files", files.len());
        }
        Ok(_) => {}
        Err(_) => {
            // Fall back to raw input JSON.
            if let Ok(event) = InputEvent::from_json(text) {
                let mut injector = state.hub.injector();
                let _ = injector.inject(event);
            }
        }
    }
}

fn spawn_capture_loop(
    track: Arc<TrackLocalStaticSample>,
    state: AppState,
    quality: Arc<Mutex<EncoderConfig>>,
    running: Arc<std::sync::atomic::AtomicBool>,
) {
    let (sample_tx, mut sample_rx) = mpsc::channel::<Sample>(4);
    let writer_running = running.clone();
    tokio::spawn(async move {
        while writer_running.load(std::sync::atomic::Ordering::SeqCst) {
            match sample_rx.recv().await {
                Some(sample) => {
                    let _ = track.write_sample(&sample).await;
                }
                None => break,
            }
        }
    });

    tokio::task::spawn_blocking(move || {
        let mut capturer = create_capturer(state.cfg.mock_capture, state.screen);
        let mut cfg = quality.blocking_lock().clone();
        let mut encoder = match create_encoder(cfg.clone()) {
            Ok(e) => e,
            Err(err) => {
                tracing::error!("encoder init failed: {err}");
                return;
            }
        };
        while running.load(std::sync::atomic::Ordering::SeqCst) {
            let started = Instant::now();
            let latest = quality.blocking_lock().clone();
            if latest.width != cfg.width
                || latest.height != cfg.height
                || latest.fps != cfg.fps
                || latest.bitrate_kbps != cfg.bitrate_kbps
            {
                if encoder.reconfigure(latest.clone()).is_ok() {
                    cfg = latest;
                    encoder.force_keyframe();
                }
            }
            match capturer.capture() {
                Ok(frame) => match encoder.encode(&frame) {
                    Ok(au) => {
                        let sample = Sample {
                            data: au.data.into(),
                            duration: Duration::from_millis(1000 / cfg.fps.max(1) as u64),
                            ..Default::default()
                        };
                        if sample_tx.blocking_send(sample).is_err() {
                            break;
                        }
                    }
                    Err(err) => tracing::debug!("encode: {err}"),
                },
                Err(err) => {
                    tracing::debug!("capture: {err}");
                    capturer = create_capturer(state.cfg.mock_capture, state.screen);
                }
            }
            let target = Duration::from_millis(1000 / cfg.fps.max(1) as u64);
            if let Some(rest) = target.checked_sub(started.elapsed()) {
                std::thread::sleep(rest);
            }
        }
    });
}

fn spawn_clipboard_loop(
    state: AppState,
    dc: Arc<RTCDataChannel>,
    running: Arc<std::sync::atomic::AtomicBool>,
) {
    tokio::spawn(async move {
        let mut clip = create_clipboard();
        let mut last_seq = clip.sequence();
        let mut last_text = String::new();
        while running.load(std::sync::atomic::Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(400)).await;
            let seq = clip.sequence();
            if seq == last_seq {
                continue;
            }
            last_seq = seq;
            match clip.read() {
                Ok(ClipboardContent::Text(text)) if text != last_text => {
                    last_text = text.clone();
                    if let Ok(json) = (ClipboardMessage::ClipboardText {
                        text,
                        origin: Some("host".into()),
                    })
                    .to_json()
                    {
                        let _ = dc.send_text(json).await;
                    }
                }
                Ok(ClipboardContent::Files(paths)) => {
                    let files = state.files.sync_clipboard_paths(&paths);
                    if let Ok(json) = (ClipboardMessage::ClipboardFiles {
                        files,
                        origin: Some("host".into()),
                    })
                    .to_json()
                    {
                        let _ = dc.send_text(json).await;
                    }
                }
                _ => {}
            }
        }
    });
}
