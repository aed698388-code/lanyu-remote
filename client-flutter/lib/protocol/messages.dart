import 'dart:convert';

const int kProtocolVersion = 1;
const int kDefaultPort = 17890;
const String kControlChannel = 'control';
const String kPairingScheme = 'lanremote';

class PairingUri {
  PairingUri({required this.host, required this.port, required this.pin});

  final String host;
  final int port;
  final String pin;

  String toUri() => '$kPairingScheme://$host:$port/?pin=$pin';

  static PairingUri parse(String raw) {
    final text = raw.trim();
    if (text.isEmpty) {
      throw const FormatException('配对内容为空');
    }
    if (!text.contains('://')) {
      return _parseCompact(text);
    }
    final uri = Uri.parse(text);
    if (uri.scheme != kPairingScheme &&
        uri.scheme != 'http' &&
        uri.scheme != 'https') {
      throw const FormatException('不支持的配对协议');
    }
    final pin = uri.queryParameters['pin'] ?? '';
    if (uri.host.isEmpty) {
      throw const FormatException('缺少主机地址');
    }
    if (pin.isEmpty) {
      throw const FormatException('缺少 PIN');
    }
    return PairingUri(
      host: uri.host,
      port: uri.hasPort ? uri.port : kDefaultPort,
      pin: pin,
    );
  }

  static PairingUri _parseCompact(String raw) {
    final slash = raw.lastIndexOf('/');
    if (slash <= 0 || slash == raw.length - 1) {
      throw const FormatException('缺少 PIN');
    }
    final addr = raw.substring(0, slash);
    final pin = raw.substring(slash + 1);
    final colon = addr.lastIndexOf(':');
    if (colon > 0) {
      return PairingUri(
        host: addr.substring(0, colon),
        port: int.parse(addr.substring(colon + 1)),
        pin: pin,
      );
    }
    return PairingUri(host: addr, port: kDefaultPort, pin: pin);
  }
}

class SignalMessage {
  SignalMessage(this.type, this.raw);

  final String type;
  final Map<String, dynamic> raw;

  factory SignalMessage.fromJson(Map<String, dynamic> json) {
    return SignalMessage(json['type'] as String? ?? '', json);
  }

  factory SignalMessage.decode(String text) {
    return SignalMessage.fromJson(jsonDecode(text) as Map<String, dynamic>);
  }

  String encode() => jsonEncode(raw);

  static Map<String, dynamic> hello({
    required String pin,
    String? token,
    required String clientId,
    required String clientName,
    required String platform,
  }) {
    return {
      'type': 'hello',
      'pin': pin,
      if (token != null) 'token': token,
      'client_id': clientId,
      'client_name': clientName,
      'platform': platform,
      'protocol': kProtocolVersion,
    };
  }

  static Map<String, dynamic> answer(String sdp) => {'type': 'answer', 'sdp': sdp};

  static Map<String, dynamic> ice({
    required String candidate,
    String? sdpMid,
    int? sdpMLineIndex,
  }) {
    return {
      'type': 'ice',
      'candidate': candidate,
      'sdpMid': sdpMid,
      'sdpMLineIndex': sdpMLineIndex,
    };
  }

  static Map<String, dynamic> quality({
    required int width,
    required int height,
    required int fps,
    required int bitrateKbps,
  }) {
    return {
      'type': 'quality',
      'width': width,
      'height': height,
      'fps': fps,
      'bitrate_kbps': bitrateKbps,
    };
  }

  static Map<String, dynamic> ping(int t) => {'type': 'ping', 't': t};

  static Map<String, dynamic> bye([String? reason]) => {
        'type': 'bye',
        if (reason != null) 'reason': reason,
      };
}

class InputEvent {
  static Map<String, dynamic> mouseMove(double x, double y, {bool abs = true}) => {
        't': 'mouse_move',
        'x': x.clamp(0.0, 1.0),
        'y': y.clamp(0.0, 1.0),
        'abs': abs,
      };

  static Map<String, dynamic> mouseRel(double dx, double dy) => {
        't': 'mouse_rel',
        'dx': dx,
        'dy': dy,
      };

  static Map<String, dynamic> mouseBtn(
    String btn,
    bool down, {
    double? x,
    double? y,
  }) =>
      {
        't': 'mouse_btn',
        'btn': btn,
        'down': down,
        if (x != null) 'x': x.clamp(0.0, 1.0),
        if (y != null) 'y': y.clamp(0.0, 1.0),
      };

  static Map<String, dynamic> wheel(int dx, int dy) => {
        't': 'wheel',
        'dx': dx,
        'dy': dy,
      };

  static Map<String, dynamic> key(
    String code,
    bool down, {
    bool ctrl = false,
    bool alt = false,
    bool shift = false,
    bool meta = false,
  }) =>
      {
        't': 'key',
        'code': code,
        'down': down,
        'mods': {
          'ctrl': ctrl,
          'alt': alt,
          'shift': shift,
          'meta': meta,
        },
      };

  static Map<String, dynamic> releaseAll() => {'t': 'release_all'};
}

class ClipboardWire {
  static Map<String, dynamic> text(String value, {String origin = 'client'}) => {
        't': 'clipboard_text',
        'text': value,
        'origin': origin,
      };

  static Map<String, dynamic> files(
    List<Map<String, dynamic>> files, {
    String origin = 'client',
  }) =>
      {
        't': 'clipboard_files',
        'files': files,
        'origin': origin,
      };
}

class QualityPreset {
  const QualityPreset(this.id, this.label, this.width, this.height, this.fps, this.bitrateKbps);

  final String id;
  final String label;
  final int width;
  final int height;
  final int fps;
  final int bitrateKbps;

  static const smooth = QualityPreset('smooth', '流畅 720p30', 1280, 720, 30, 4000);
  static const balanced = QualityPreset('balanced', '均衡 900p45', 1600, 900, 45, 8000);
  static const hd = QualityPreset('hd', '高清 1080p60', 1920, 1080, 60, 12000);
  static const ultra = QualityPreset('ultra', '超清 1440p60', 2560, 1440, 60, 20000);

  static const all = [smooth, balanced, hd, ultra];
}

class RemoteFile {
  RemoteFile({
    required this.id,
    required this.name,
    required this.size,
    required this.source,
    this.mime,
  });

  final String id;
  final String name;
  final int size;
  final String source;
  final String? mime;

  factory RemoteFile.fromJson(Map<String, dynamic> json) {
    return RemoteFile(
      id: json['id'] as String,
      name: json['name'] as String,
      size: (json['size'] as num).toInt(),
      source: json['source'] as String? ?? 'inbox',
      mime: json['mime'] as String?,
    );
  }
}

class SavedHost {
  SavedHost({
    required this.host,
    required this.port,
    required this.pin,
    required this.name,
  });

  final String host;
  final int port;
  final String pin;
  final String name;

  Map<String, dynamic> toJson() => {
        'host': host,
        'port': port,
        'pin': pin,
        'name': name,
      };

  factory SavedHost.fromJson(Map<String, dynamic> json) {
    return SavedHost(
      host: json['host'] as String,
      port: (json['port'] as num).toInt(),
      pin: json['pin'] as String? ?? '',
      name: json['name'] as String? ?? json['host'] as String,
    );
  }
}
