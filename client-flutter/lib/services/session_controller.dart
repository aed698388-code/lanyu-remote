import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:http/http.dart' as http;
import 'package:web_socket_channel/web_socket_channel.dart';

import '../protocol/messages.dart';
import 'windows_clipboard.dart';

class SessionStats {
  SessionStats({
    this.fps = 0,
    this.width = 0,
    this.height = 0,
    this.latencyMs = 0,
    this.bitrateKbps = 0,
  });

  final double fps;
  final int width;
  final int height;
  final int latencyMs;
  final int bitrateKbps;
}

class SessionController extends ChangeNotifier {
  SessionController();

  final RTCVideoRenderer renderer = RTCVideoRenderer();
  final List<RemoteFile> remoteFiles = [];

  WebSocketChannel? _ws;
  RTCPeerConnection? _pc;
  RTCDataChannel? _dc;
  StreamSubscription? _wsSub;
  Timer? _clipTimer;
  Timer? _pingTimer;

  String host = '';
  int port = kDefaultPort;
  String pin = '';
  String token = '';
  String hostName = '';
  String status = '未连接';
  bool connected = false;
  SessionStats stats = SessionStats();
  QualityPreset quality = QualityPreset.hd;
  String? lastClipboardText;
  int _lastPingSent = 0;

  String get httpBase => 'http://$host:$port';

  Future<void> initRenderer() async {
    await renderer.initialize();
  }

  Future<void> connect({
    required String host,
    required int port,
    required String pin,
  }) async {
    await disconnect();
    this.host = host.trim();
    this.port = port;
    this.pin = pin.trim();
    status = '正在配对…';
    notifyListeners();

    final pairRes = await http.post(
      Uri.parse('$httpBase/api/pair'),
      headers: {'content-type': 'application/json'},
      body: jsonEncode({
        'pin': this.pin,
        'client_id': DateTime.now().millisecondsSinceEpoch.toString(),
        'client_name': Platform.localHostname,
      }),
    );
    if (pairRes.statusCode != 200) {
      status = '配对失败：PIN 不正确或主机不可达';
      notifyListeners();
      throw StateError(status);
    }
    final pair = jsonDecode(pairRes.body) as Map<String, dynamic>;
    token = pair['token'] as String;
    hostName = pair['host_name'] as String? ?? host;

    status = '正在建立信令…';
    notifyListeners();

    _ws = WebSocketChannel.connect(Uri.parse('ws://$host:$port/ws'));
    _ws!.sink.add(jsonEncode(SignalMessage.hello(
      pin: this.pin,
      token: token,
      clientId: DateTime.now().millisecondsSinceEpoch.toString(),
      clientName: Platform.localHostname,
      platform: Platform.isAndroid
          ? 'android'
          : Platform.isWindows
              ? 'windows'
              : Platform.operatingSystem,
    )));

    _wsSub = _ws!.stream.listen(
      _onSignal,
      onError: (Object err) {
        status = '信令错误：$err';
        connected = false;
        notifyListeners();
      },
      onDone: () {
        status = '连接已断开';
        connected = false;
        notifyListeners();
      },
    );
  }

  Future<void> _onSignal(dynamic raw) async {
    final msg = SignalMessage.decode(raw as String);
    switch (msg.type) {
      case 'hello_ok':
        token = msg.raw['token'] as String? ?? token;
        hostName = msg.raw['host_name'] as String? ?? hostName;
        status = '已配对，等待视频…';
        notifyListeners();
        break;
      case 'hello_err':
        status = '配对失败：${msg.raw['reason']}';
        notifyListeners();
        break;
      case 'offer':
        await _acceptOffer(msg.raw['sdp'] as String);
        break;
      case 'ice':
        final cand = msg.raw['candidate'] as String? ?? '';
        if (cand.isNotEmpty && _pc != null) {
          await _pc!.addCandidate(RTCIceCandidate(
            cand,
            msg.raw['sdpMid'] as String?,
            msg.raw['sdpMLineIndex'] as int?,
          ));
        }
        break;
      case 'stats':
        stats = SessionStats(
          fps: (msg.raw['fps'] as num?)?.toDouble() ?? stats.fps,
          width: (msg.raw['width'] as num?)?.toInt() ?? stats.width,
          height: (msg.raw['height'] as num?)?.toInt() ?? stats.height,
          latencyMs: stats.latencyMs,
          bitrateKbps: (msg.raw['bitrate_kbps'] as num?)?.toInt() ?? 0,
        );
        notifyListeners();
        break;
      case 'pong':
        final t = (msg.raw['t'] as num?)?.toInt() ?? 0;
        if (t > 0) {
          stats = SessionStats(
            fps: stats.fps,
            width: stats.width,
            height: stats.height,
            latencyMs: DateTime.now().millisecondsSinceEpoch - t,
            bitrateKbps: stats.bitrateKbps,
          );
          notifyListeners();
        }
        break;
    }
  }

  Future<void> _acceptOffer(String sdp) async {
    _pc = await createPeerConnection({
      'iceServers': <Map<String, dynamic>>[],
      'sdpSemantics': 'unified-plan',
    });
    _pc!.onTrack = (RTCTrackEvent event) {
      if (event.streams.isNotEmpty) {
        renderer.srcObject = event.streams[0];
        connected = true;
        status = '远程会话已建立';
        notifyListeners();
      }
    };
    _pc!.onIceCandidate = (RTCIceCandidate candidate) {
      if (candidate.candidate == null || candidate.candidate!.isEmpty) {
        return;
      }
      _ws?.sink.add(jsonEncode(SignalMessage.ice(
        candidate: candidate.candidate!,
        sdpMid: candidate.sdpMid,
        sdpMLineIndex: candidate.sdpMLineIndex,
      )));
    };
    _pc!.onDataChannel = (RTCDataChannel channel) {
      _dc = channel;
      channel.onMessage = (RTCDataChannelMessage message) {
        _onControl(message.text);
      };
    };
    _pc!.onConnectionState = (RTCPeerConnectionState state) {
      if (state == RTCPeerConnectionState.RTCPeerConnectionStateConnected) {
        connected = true;
        status = '远程会话已建立';
        notifyListeners();
      }
    };

    await _pc!.setRemoteDescription(RTCSessionDescription(sdp, 'offer'));
    final answer = await _pc!.createAnswer({
      'offerToReceiveVideo': 1,
      'offerToReceiveAudio': 0,
    });
    await _pc!.setLocalDescription(answer);
    _ws?.sink.add(jsonEncode(SignalMessage.answer(answer.sdp ?? '')));
    sendQuality(quality);
    _startClipboardWatch();
    _pingTimer?.cancel();
    _pingTimer = Timer.periodic(const Duration(seconds: 2), (_) {
      _lastPingSent = DateTime.now().millisecondsSinceEpoch;
      _ws?.sink.add(jsonEncode(SignalMessage.ping(_lastPingSent)));
    });
  }

  void _onControl(String text) {
    try {
      final json = jsonDecode(text) as Map<String, dynamic>;
      final t = json['t'] as String? ?? '';
      if (t == 'clipboard_text') {
        final value = json['text'] as String? ?? '';
        lastClipboardText = value;
        notifyListeners();
      } else if (t == 'clipboard_files') {
        final files = (json['files'] as List<dynamic>? ?? [])
            .map((e) => RemoteFile.fromJson(e as Map<String, dynamic>))
            .toList();
        remoteFiles
          ..clear()
          ..addAll(files);
        notifyListeners();
        if (Platform.isWindows) {
          unawaited(_pullClipboardFilesToLocal(files));
        }
      }
    } catch (_) {}
  }

  void sendControl(Map<String, dynamic> payload) {
    final channel = _dc;
    if (channel == null) {
      return;
    }
    channel.send(RTCDataChannelMessage(jsonEncode(payload)));
  }

  void sendQuality(QualityPreset preset) {
    quality = preset;
    _ws?.sink.add(jsonEncode(SignalMessage.quality(
      width: preset.width,
      height: preset.height,
      fps: preset.fps,
      bitrateKbps: preset.bitrateKbps,
    )));
    notifyListeners();
  }

  Future<void> refreshFiles() async {
    if (token.isEmpty) {
      return;
    }
    final res = await http.get(
      Uri.parse('$httpBase/api/files'),
      headers: {'authorization': 'Bearer $token'},
    );
    if (res.statusCode != 200) {
      return;
    }
    final json = jsonDecode(res.body) as Map<String, dynamic>;
    remoteFiles
      ..clear()
      ..addAll((json['files'] as List<dynamic>? ?? [])
          .map((e) => RemoteFile.fromJson(e as Map<String, dynamic>)));
    notifyListeners();
  }

  Future<File> downloadFile(RemoteFile file, Directory destDir) async {
    final res = await http.get(
      Uri.parse('$httpBase/api/files/${file.id}'),
      headers: {'authorization': 'Bearer $token'},
    );
    if (res.statusCode != 200) {
      throw StateError('下载失败 (${res.statusCode})');
    }
    final out = File('${destDir.path}/${file.name}');
    await out.writeAsBytes(res.bodyBytes, flush: true);
    return out;
  }

  Future<void> uploadFile(File file) async {
    final req = http.MultipartRequest('POST', Uri.parse('$httpBase/api/files'));
    req.headers['authorization'] = 'Bearer $token';
    req.files.add(await http.MultipartFile.fromPath('file', file.path));
    final streamed = await req.send();
    if (streamed.statusCode != 200) {
      throw StateError('上传失败 (${streamed.statusCode})');
    }
    await refreshFiles();
  }

  Future<void> sendLocalClipboardText(String text) async {
    if (text.isEmpty || text == lastClipboardText) {
      return;
    }
    lastClipboardText = text;
    sendControl(ClipboardWire.text(text));
  }

  Future<void> _pullClipboardFilesToLocal(List<RemoteFile> files) async {
    final dir = await Directory.systemTemp.createTemp('lan-remote-clip-');
    final local = <String>[];
    for (final file in files) {
      final saved = await downloadFile(file, dir);
      local.add(saved.path);
    }
    if (local.isNotEmpty) {
      await writeFilesToWindowsClipboard(local);
    }
  }

  void _startClipboardWatch() {
    _clipTimer?.cancel();
    _clipTimer = Timer.periodic(const Duration(milliseconds: 800), (_) async {
      // Text clipboard is polled by the session page through Flutter services.
    });
  }

  Future<void> disconnect() async {
    _clipTimer?.cancel();
    _pingTimer?.cancel();
    try {
      _ws?.sink.add(jsonEncode(SignalMessage.bye('client_close')));
    } catch (_) {}
    await _wsSub?.cancel();
    await _ws?.sink.close();
    await _dc?.close();
    await _pc?.close();
    renderer.srcObject = null;
    _ws = null;
    _pc = null;
    _dc = null;
    connected = false;
    status = '未连接';
    notifyListeners();
  }

  @override
  void dispose() {
    unawaited(disconnect());
    renderer.dispose();
    super.dispose();
  }
}
