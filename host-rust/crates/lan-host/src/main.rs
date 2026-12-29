use std::path::PathBuf;

use clap::Parser;
use lan_host::capture::create_capturer;
use lan_host::encode::{create_encoder, Codec, EncoderConfig};
use lan_host::net::lan_ipv4s;
use lan_host::qr::print_banner;
use lan_host::server::{serve, AppState, HostConfig};
use lan_protocol::DEFAULT_PORT;

#[derive(Parser, Debug)]
#[command(name = "lan-remote-host", about = "局域网高清远控 Windows 主机")]
struct Cli {
    /// 监听地址
    #[arg(long, default_value = "0.0.0.0")]
    bind: String,
    /// 信令 / 文件传输端口
    #[arg(long, default_value_t = DEFAULT_PORT)]
    port: u16,
    /// 固定配对 PIN（6 位数字）。省略则随机生成。
    #[arg(long)]
    pin: Option<String>,
    /// 目标帧率
    #[arg(long, default_value_t = 60)]
    fps: u32,
    /// 编码宽度（会按屏幕尺寸向下取偶数）
    #[arg(long, default_value_t = 1920)]
    width: u32,
    /// 编码高度
    #[arg(long, default_value_t = 1080)]
    height: u32,
    /// 目标码率 kbps
    #[arg(long, default_value_t = 12000)]
    bitrate: u32,
    /// 禁用硬件编码探测，强制 OpenH264
    #[arg(long)]
    software: bool,
    /// 使用合成画面（非 Windows 或调试）
    #[arg(long)]
    mock_capture: bool,
    /// 文件收件箱目录
    #[arg(long)]
    files_dir: Option<PathBuf>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "lan_host=info,webrtc=warn".into()),
        )
        .init();

    let cli = Cli::parse();
    if let Some(pin) = &cli.pin {
        if !lan_protocol::pairing::pin_is_valid(pin) {
            anyhow::bail!("PIN 必须是 6 位数字");
        }
    }

    let mut cfg = HostConfig::default();
    cfg.bind = cli.bind;
    cfg.port = cli.port;
    cfg.pin = cli.pin;
    cfg.fps = cli.fps;
    cfg.width = cli.width;
    cfg.height = cli.height;
    cfg.bitrate_kbps = cli.bitrate;
    cfg.prefer_hardware = !cli.software;
    cfg.mock_capture = cli.mock_capture || !cfg!(windows);
    if let Some(dir) = cli.files_dir {
        cfg.files_dir = dir;
    }

    let capturer = create_capturer(cfg.mock_capture, (cfg.width, cfg.height));
    let encoder = create_encoder(EncoderConfig {
        width: cfg.width,
        height: cfg.height,
        fps: cfg.fps,
        bitrate_kbps: cfg.bitrate_kbps,
        prefer_hardware: cfg.prefer_hardware,
        codec: Codec::H264,
    })?;

    let state = AppState::new(cfg.clone())?;
    print_banner(
        &cfg.host_name,
        &lan_ipv4s(),
        cfg.port,
        state.pairing.pin(),
        encoder.name(),
        capturer.name(),
    );

    serve(state).await
}
