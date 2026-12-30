# 岚域远控

同一 Wi-Fi 下，把 Windows 桌面以高清高帧率送到手机和另一台电脑。扫码配对，低延迟观看，键鼠、剪贴板和文件一起带走。

面向同一局域网的高性能远程桌面：Windows 主机采集并推流，Windows / Android 客户端低延迟观看与操控。画面走 WebRTC H.264，键鼠走 DataChannel，文件走认证后的局域网 HTTP。

本仓库是原生桌面 + 移动端工程，**不是**托管 Web 应用。

## 架构

```text
┌──────────────────────────┐         LAN          ┌──────────────────────────┐
│  host-rust               │  HTTP/WS 信令 :17890 │  client-flutter          │
│  Windows Host (Sender)   │◄────────────────────►│  Windows / Android       │
│                          │                      │                          │
│  DXGI Desktop Duplication│   WebRTC H.264 视频  │  flutter_webrtc 渲染     │
│  NVENC/QSV/AMF/MF/x264   │─────────────────────►│  HUD / 画质切换          │
│  SendInput 键鼠注入      │◄── DataChannel ──────│  键鼠 / 触控板           │
│  CF_HDROP + 剪贴板       │   HTTP 文件传输      │  文件抽屉 / CF_HDROP     │
└──────────────────────────┘                      └──────────────────────────┘
```

| 目录 | 说明 |
| --- | --- |
| `host-rust/` | Rust 工作区：`lan-protocol` 共享协议，`lan-host` 主机服务 |
| `client-flutter/` | Flutter 客户端，简体中文深色界面 |
| `docs/protocol.md` | 信令、输入、剪贴板、文件传输协议 |

非 Windows 环境会自动改用合成画面（`MockCapturer`）和内存剪贴板，便于在 Linux 上跑单元测试与信令联调。真正的 DXGI 采集、`SendInput` 和 `CF_HDROP` 仅在 Windows 主机上启用。

## 环境要求

### 主机 `host-rust`（在 Windows 上构建 `.exe`）

- Windows 10/11 x64
- [Rust](https://rustup.rs/) stable（MSVC 工具链）
- Visual Studio 2022 Build Tools（含“使用 C++ 的桌面开发”）
- 可选：带 `h264_nvenc` / `h264_qsv` / `h264_amf` / `h264_mf` 的 [FFmpeg](https://ffmpeg.org/)，用于硬件编码；否则回退 OpenH264
- 可选：若使用 OpenH264 源码编译，需要 NASM 与 C++ 编译器

### 客户端 `client-flutter`

- [Flutter](https://docs.flutter.dev/get-started/install) 3.27 或更高（本仓库在 3.50 上验证）
- Windows 客户端：Visual Studio 2022 + Windows 桌面开发
- Android 客户端：Android SDK、JDK 17，真机需打开开发者选项与 USB 调试

## 构建并运行主机（Windows）

在 **Windows** 终端中：

```bat
cd host-rust
cargo build --release -p lan-host
```

生成的可执行文件：

```text
host-rust\target\release\lan-remote-host.exe
```

启动（默认端口 17890，随机 6 位 PIN）：

```bat
host-rust\target\release\lan-remote-host.exe
```

常用参数：

```bat
lan-remote-host.exe --port 17890 --pin 482913 --fps 60 --width 1920 --height 1080 --bitrate 12000
lan-remote-host.exe --software
lan-remote-host.exe --mock-capture
```

启动后控制台会显示局域网 IP、端口、PIN 和二维码。请允许防火墙放行专用网络上的 TCP 17890 以及 WebRTC 使用的 UDP 端口。

Linux / macOS 仅用于开发测试：

```bash
cd host-rust
cargo test --workspace
cargo run -p lan-host -- --mock-capture --software --pin 482913
```

## 构建并运行 Flutter 客户端

```bash
cd client-flutter
flutter pub get
```

### Windows 客户端

```bat
cd client-flutter
flutter run -d windows
```

发布版：

```bat
flutter build windows
```

产物目录：`client-flutter\build\windows\x64\runner\Release\`

### Android APK

连接已授权的 Android 设备，或先接好 SDK：

```bash
cd client-flutter
flutter devices
flutter run -d <android-device-id>
```

打 APK：

```bash
flutter build apk --release
```

产物：`client-flutter/build/app/outputs/flutter-apk/app-release.apk`

安装：

```bash
adb install -r build/app/outputs/flutter-apk/app-release.apk
```

手机与 Windows 主机必须在同一局域网。在连接页输入主机 IP / 端口 / PIN，或扫描主机控制台上的二维码。

## 使用说明

1. 在被控 Windows 电脑上运行 `lan-remote-host.exe`。
2. 记下控制台中的 IP、端口和 PIN。
3. 打开客户端，填写上述信息或扫码。
4. Windows 客户端：直接移动鼠标、点击、滚轮，键盘直通。
5. Android 客户端：可切换触控 / 触控板，双指缩放平移，底部快捷栏提供 Esc、Ctrl、Alt、Win、右键、中键和虚拟键盘。
6. 文本剪贴板双向同步。主机复制文件后，客户端文件抽屉可下载；Windows 客户端会把文件写回本地 `CF_HDROP`，可直接 `Ctrl+V`。
7. 客户端也可挑选本地文件推送到主机收件箱。

## 测试

协议、信令、文件接口和输入序列化测试：

```bash
cd host-rust
cargo test --workspace
```

Flutter：

```bash
cd client-flutter
flutter analyze
flutter test
```

Windows 目标交叉检查（Linux 开发机，需 `mingw-w64`）：

```bash
rustup target add x86_64-pc-windows-gnu
cd host-rust
cargo check -p lan-host --target x86_64-pc-windows-gnu
```

最终 `.exe` / `.apk` 请在对应的 Windows 与 Android 工具链上按上文步骤生成。

## 协议

详见 [docs/protocol.md](docs/protocol.md)。默认只在局域网使用，不要把 17890 端口映射到公网。
