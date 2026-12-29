# 局域网高清远控协议

本文描述主机（`host-rust`）与客户端（`client-flutter`）之间的局域网协议。默认端口 **17890**，协议版本 **1**。所有控制面消息均为 UTF-8 JSON。

## 1. 发现与配对

主机启动后在控制台打印：

- 本机局域网 IPv4 地址
- 端口
- 6 位数字 PIN
- 配对 URI 与可扫描二维码

配对 URI：

```text
lanremote://192.168.1.10:17890/?pin=482913
```

也接受：

- `http://192.168.1.10:17890/?pin=482913`
- `192.168.1.10:17890/482913`

### HTTP

| 方法 | 路径 | 认证 | 说明 |
| --- | --- | --- | --- |
| `GET` | `/api/info` | 无 | 主机名、协议版本、分辨率、编码器，不含 PIN |
| `GET` | `/api/qr` | 无 | 返回当前主地址的配对 URI 文本 |
| `POST` | `/api/pair` | PIN | 用 PIN 换取会话 token |

`POST /api/pair` 请求：

```json
{ "pin": "482913", "client_id": "optional", "client_name": "Pixel" }
```

成功响应：

```json
{
  "token": "2c1c0d7e-....",
  "session_id": "9b0e....",
  "host_name": "DESKTOP-01",
  "protocol": 1
}
```

PIN 错误返回 HTTP 401。同一主机进程内 PIN 可配对多台局域网客户端；每次成功配对签发独立 Bearer token。

后续文件接口使用：

```http
Authorization: Bearer <token>
```

或查询参数 `?token=<token>`。

## 2. 信令 WebSocket

连接：`ws://<host>:<port>/ws`

客户端首先发送 `hello`：

```json
{
  "type": "hello",
  "pin": "482913",
  "token": "可选，若已 pair",
  "client_id": "c1",
  "client_name": "Pixel",
  "platform": "android",
  "protocol": 1
}
```

主机回复 `hello_ok` 或 `hello_err`。成功后由**主机创建 WebRTC Offer**（主机是视频发送端，并创建 `control` DataChannel）。

| `type` | 方向 | 字段 |
| --- | --- | --- |
| `hello_ok` | H→C | `session_id`, `token`, `host_name`, `width`, `height`, `fps`, `protocol` |
| `hello_err` | H→C | `reason`（如 `invalid_pin`） |
| `offer` | H→C | `sdp` |
| `answer` | C→H | `sdp` |
| `ice` | 双向 | `candidate`, `sdpMid`, `sdpMLineIndex` |
| `quality` | C→H | `width`, `height`, `fps`, `bitrate_kbps` |
| `stats` | H→C | `fps`, `encode_ms`, `bitrate_kbps`, `width`, `height`, `capture_fps` |
| `ping` / `pong` | 双向 | `t` 为毫秒时间戳，用于 HUD 延迟 |
| `bye` | 双向 | 可选 `reason` |

ICE 仅使用局域网 host candidate，不配置 STUN/TURN。

## 3. WebRTC 媒体

- 视频编码：H.264（ Constrained Baseline / packetization-mode=1），目标 1080p/2K @ 60fps。
- 主机优先通过 FFmpeg 探测 `h264_nvenc`、`h264_qsv`、`h264_amf`、`h264_mf`；否则 `libx264`；再否则进程内 OpenH264。
- 客户端使用 `flutter_webrtc` 渲染远端视频轨。

画质预设：

| 名称 | 分辨率 | FPS | 码率 |
| --- | --- | --- | --- |
| 流畅 | 1280×720 | 30 | 4 Mbps |
| 均衡 | 1600×900 | 45 | 8 Mbps |
| 高清 | 1920×1080 | 60 | 12 Mbps |
| 超清 | 2560×1440 | 60 | 20 Mbps |

## 4. 控制 DataChannel

标签：`control`。消息为 JSON，用字段 `t` 区分。

### 输入

绝对坐标归一化到 `0.0..=1.0`。

```json
{ "t": "mouse_move", "x": 0.51, "y": 0.22, "abs": true }
{ "t": "mouse_rel", "dx": 3.0, "dy": -1.0 }
{ "t": "mouse_btn", "btn": "left", "down": true, "x": 0.51, "y": 0.22 }
{ "t": "wheel", "dx": 0, "dy": -120 }
{ "t": "key", "code": "KeyC", "down": true, "mods": { "ctrl": true, "alt": false, "shift": false, "meta": false } }
{ "t": "release_all" }
```

`btn` 取值：`left` | `right` | `middle`。  
`code` 为物理键名（`Escape`、`Enter`、`MetaLeft`、`KeyA`…）。主机在 Windows 上通过 `SendInput` 注入；未知 `code` 可附带 `vk`。

Windows 客户端：鼠标移动 / 点击 / 滚轮 / 键盘直通。  
Android 客户端：触控或触控板模式，快捷键条发送 Esc / Ctrl / Alt / Win / 右键 / 中键。

## 5. 剪贴板

文本双向同步：

```json
{ "t": "clipboard_text", "text": "你好", "origin": "host" }
```

`origin` 为 `host` 或 `client`，用于抑制回环。

主机检测到 Windows 剪贴板 `CF_HDROP` 时广播文件列表：

```json
{
  "t": "clipboard_files",
  "origin": "host",
  "files": [{ "id": "…", "name": "报告.pdf", "size": 2048, "mime": "application/pdf" }]
}
```

客户端用文件接口下载后：

- Windows 客户端把本地路径写回 `CF_HDROP`，用户可直接 `Ctrl+V`
- Android 客户端保存到应用文档目录，并在文件抽屉中展示

## 6. 局域网文件传输

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| `GET` | `/api/files` | 列出剪贴板文件与收件箱 |
| `GET` | `/api/files/:id` | 下载文件字节流 |
| `POST` | `/api/files` | `multipart/form-data` 字段名 `file`，上传到主机收件箱并写入主机剪贴板 |

列表响应：

```json
{
  "files": [
    { "id": "…", "name": "a.txt", "size": 3, "mime": "text/plain", "source": "clipboard" }
  ]
}
```

`source` 为 `clipboard`（来自主机 `CF_HDROP`）或 `inbox`（客户端上传）。

上传成功：

```json
{ "id": "…", "name": "a.txt", "size": 3, "saved_as": "C:\\Users\\...\\inbox\\a.txt" }
```

文件名会去掉路径分隔符，防止目录穿越。单文件上限 512 MiB。

## 7. 安全边界

本协议只面向可信局域网：

- 必须提供 PIN 或有效 token
- 不经过公网中继
- 不提供互联网暴露配置

请勿把 `17890` 端口映射到公网。
