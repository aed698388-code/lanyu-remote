import 'dart:io';

import 'package:file_picker/file_picker.dart';
import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:path_provider/path_provider.dart';

import '../protocol/messages.dart';
import '../services/keymap.dart';
import '../services/session_controller.dart';
import '../services/windows_clipboard.dart';

class SessionScreen extends StatefulWidget {
  const SessionScreen({
    super.key,
    required this.host,
    required this.port,
    required this.pin,
  });

  final String host;
  final int port;
  final String pin;

  @override
  State<SessionScreen> createState() => _SessionScreenState();
}

class _SessionScreenState extends State<SessionScreen> {
  final SessionController _session = SessionController();
  final FocusNode _focus = FocusNode();
  bool _hud = true;
  bool _trackpad = true;
  bool _showFiles = false;
  bool _ctrl = false;
  bool _alt = false;
  bool _win = false;
  Offset _cursor = const Offset(0.5, 0.5);
  double _scale = 1;
  Offset _pan = Offset.zero;
  String? _error;

  bool get _isAndroid => Platform.isAndroid;
  bool get _isWindows => Platform.isWindows;

  @override
  void initState() {
    super.initState();
    _session.addListener(_onSession);
    _boot();
  }

  Future<void> _boot() async {
    try {
      await _session.initRenderer();
      await _session.connect(host: widget.host, port: widget.port, pin: widget.pin);
      _focus.requestFocus();
    } catch (err) {
      setState(() => _error = '$err');
    }
  }

  void _onSession() {
    if (mounted) {
      setState(() {});
    }
    final text = _session.lastClipboardText;
    if (text != null && text.isNotEmpty) {
      Clipboard.setData(ClipboardData(text: text));
    }
  }

  @override
  void dispose() {
    _session.removeListener(_onSession);
    _session.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _sendMoveAbs(Offset local, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final x = (local.dx / size.width).clamp(0.0, 1.0);
    final y = (local.dy / size.height).clamp(0.0, 1.0);
    _cursor = Offset(x, y);
    _session.sendControl(InputEvent.mouseMove(x, y));
  }

  KeyEventResult _onKey(FocusNode node, KeyEvent event) {
    if (!_isWindows) {
      return KeyEventResult.ignored;
    }
    final code = physicalKeyToCode(event.physicalKey);
    if (code == null) {
      return KeyEventResult.ignored;
    }
    final down = event is KeyDownEvent || event is KeyRepeatEvent;
    if (event is KeyUpEvent || down) {
      _session.sendControl(InputEvent.key(
        code,
        event is! KeyUpEvent,
        ctrl: HardwareKeyboard.instance.isControlPressed,
        alt: HardwareKeyboard.instance.isAltPressed,
        shift: HardwareKeyboard.instance.isShiftPressed,
        meta: HardwareKeyboard.instance.isMetaPressed,
      ));
    }
    if (event is KeyDownEvent &&
        HardwareKeyboard.instance.isControlPressed &&
        code == 'KeyV') {
      _pushLocalClipboard();
    }
    return KeyEventResult.handled;
  }

  Future<void> _pushLocalClipboard() async {
    final data = await Clipboard.getData('text/plain');
    if (data?.text != null) {
      await _session.sendLocalClipboardText(data!.text!);
    }
    if (_isWindows) {
      final files = await readFilesFromWindowsClipboard();
      for (final path in files) {
        await _session.uploadFile(File(path));
      }
    }
  }

  Future<void> _download(RemoteFile file) async {
    final dir = _isAndroid
        ? await getApplicationDocumentsDirectory()
        : await getDownloadsDirectory() ?? await getApplicationDocumentsDirectory();
    final saved = await _session.downloadFile(file, dir);
    if (_isWindows) {
      await writeFilesToWindowsClipboard([saved.path]);
    }
    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(_isWindows ? '已保存并写入剪贴板，可直接 Ctrl+V' : '已保存到 ${saved.path}')),
      );
    }
  }

  Future<void> _upload() async {
    final picked = await FilePicker.platform.pickFiles();
    final path = picked?.files.single.path;
    if (path == null) {
      return;
    }
    await _session.uploadFile(File(path));
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: Colors.black,
      body: Focus(
        focusNode: _focus,
        autofocus: true,
        onKeyEvent: _onKey,
        child: Stack(
          children: [
            Positioned.fill(child: _buildViewport()),
            if (_hud) _buildHud(),
            if (_isAndroid) _buildAndroidBar(),
            if (_showFiles) _buildFileDrawer(),
            if (_error != null)
              Center(
                child: Card(
                  child: Padding(
                    padding: const EdgeInsets.all(20),
                    child: Text(_error!),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }

  Widget _buildViewport() {
    return LayoutBuilder(
      builder: (context, constraints) {
        final size = Size(constraints.maxWidth, constraints.maxHeight);
        Widget video = RTCVideoView(
          _session.renderer,
          objectFit: RTCVideoViewObjectFit.RTCVideoViewObjectFitContain,
        );
        video = Transform.translate(
          offset: _pan,
          child: Transform.scale(scale: _scale, child: video),
        );

        if (_isWindows) {
          return Listener(
            onPointerHover: (e) => _sendMoveAbs(e.localPosition, size),
            onPointerMove: (e) => _sendMoveAbs(e.localPosition, size),
            onPointerDown: (e) {
              _sendMoveAbs(e.localPosition, size);
              _session.sendControl(InputEvent.mouseBtn(_buttonName(e.buttons), true,
                  x: _cursor.dx, y: _cursor.dy));
            },
            onPointerUp: (e) {
              _session.sendControl(InputEvent.mouseBtn(_buttonName(e.buttons), false,
                  x: _cursor.dx, y: _cursor.dy));
            },
            onPointerSignal: (signal) {
              if (signal is PointerScrollEvent) {
                _session.sendControl(InputEvent.wheel(
                  signal.scrollDelta.dx.round(),
                  -signal.scrollDelta.dy.round(),
                ));
              }
            },
            child: video,
          );
        }

        return GestureDetector(
          onScaleStart: (_) {},
          onScaleUpdate: (details) {
            if (details.pointerCount >= 2) {
              setState(() {
                _scale = details.scale.clamp(1.0, 4.0);
                _pan += details.focalPointDelta;
              });
              return;
            }
            if (_trackpad) {
              final next = Offset(
                (_cursor.dx + details.focalPointDelta.dx / size.width * 1.6).clamp(0.0, 1.0),
                (_cursor.dy + details.focalPointDelta.dy / size.height * 1.6).clamp(0.0, 1.0),
              );
              _cursor = next;
              _session.sendControl(InputEvent.mouseMove(next.dx, next.dy));
            } else {
              _sendMoveAbs(details.localFocalPoint, size);
            }
          },
          onTapDown: (details) {
            if (!_trackpad) {
              _sendMoveAbs(details.localPosition, size);
            }
            _session.sendControl(InputEvent.mouseBtn('left', true, x: _cursor.dx, y: _cursor.dy));
          },
          onTapUp: (_) {
            _session.sendControl(InputEvent.mouseBtn('left', false, x: _cursor.dx, y: _cursor.dy));
          },
          onLongPress: () {
            _session.sendControl(InputEvent.mouseBtn('right', true, x: _cursor.dx, y: _cursor.dy));
            _session.sendControl(InputEvent.mouseBtn('right', false, x: _cursor.dx, y: _cursor.dy));
          },
          child: video,
        );
      },
    );
  }

  String _buttonName(int buttons) {
    if (buttons & kSecondaryMouseButton != 0) {
      return 'right';
    }
    if (buttons & kMiddleMouseButton != 0) {
      return 'middle';
    }
    return 'left';
  }

  Widget _buildHud() {
    final stats = _session.stats;
    return Positioned(
      left: 12,
      top: 12,
      right: 12,
      child: Row(
        children: [
          IconButton.filledTonal(
            onPressed: () async {
              await _session.disconnect();
              if (mounted) {
                Navigator.of(context).pop();
              }
            },
            icon: const Icon(Icons.arrow_back),
          ),
          const SizedBox(width: 8),
          Expanded(
            child: DecoratedBox(
              decoration: BoxDecoration(
                color: Colors.black.withValues(alpha: 0.55),
                borderRadius: BorderRadius.circular(12),
              ),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                child: Text(
                  '${_session.hostName.isEmpty ? widget.host : _session.hostName}  ·  '
                  '${stats.width}x${stats.height}  ${stats.fps.toStringAsFixed(0)} FPS  '
                  '${stats.latencyMs} ms  ·  ${_session.status}',
                  overflow: TextOverflow.ellipsis,
                ),
              ),
            ),
          ),
          const SizedBox(width: 8),
          PopupMenuButton<QualityPreset>(
            tooltip: '画质 / 帧率',
            onSelected: _session.sendQuality,
            itemBuilder: (_) => QualityPreset.all
                .map((q) => PopupMenuItem(value: q, child: Text(q.label)))
                .toList(),
            child: const Padding(
              padding: EdgeInsets.all(8),
              child: Icon(Icons.high_quality),
            ),
          ),
          IconButton(
            tooltip: '文件抽屉',
            onPressed: () async {
              await _session.refreshFiles();
              setState(() => _showFiles = !_showFiles);
            },
            icon: const Icon(Icons.folder_open),
          ),
          IconButton(
            tooltip: '隐藏状态栏',
            onPressed: () => setState(() => _hud = false),
            icon: const Icon(Icons.visibility_off),
          ),
        ],
      ),
    );
  }

  Widget _buildAndroidBar() {
    return Positioned(
      left: 8,
      right: 8,
      bottom: 12,
      child: Wrap(
        spacing: 8,
        runSpacing: 8,
        alignment: WrapAlignment.center,
        children: [
          _chip(_trackpad ? '触控板' : '触控', () => setState(() => _trackpad = !_trackpad)),
          _chip('Esc', () => _tapKey('Escape')),
          _chip(_ctrl ? 'Ctrl*' : 'Ctrl', () => setState(() => _ctrl = !_ctrl)),
          _chip(_alt ? 'Alt*' : 'Alt', () => setState(() => _alt = !_alt)),
          _chip(_win ? 'Win*' : 'Win', () => setState(() => _win = !_win)),
          _chip('右键', () {
            _session.sendControl(InputEvent.mouseBtn('right', true, x: _cursor.dx, y: _cursor.dy));
            _session.sendControl(InputEvent.mouseBtn('right', false, x: _cursor.dx, y: _cursor.dy));
          }),
          _chip('中键', () {
            _session.sendControl(InputEvent.mouseBtn('middle', true, x: _cursor.dx, y: _cursor.dy));
            _session.sendControl(InputEvent.mouseBtn('middle', false, x: _cursor.dx, y: _cursor.dy));
          }),
          _chip('键盘', () {
            SystemChannels.textInput.invokeMethod('TextInput.show');
          }),
          _chip('文件', () async {
            await _session.refreshFiles();
            setState(() => _showFiles = true);
          }),
          _chip(_hud ? '隐藏 HUD' : '显示 HUD', () => setState(() => _hud = !_hud)),
        ],
      ),
    );
  }

  Widget _chip(String label, VoidCallback onTap) {
    return ActionChip(label: Text(label), onPressed: onTap);
  }

  void _tapKey(String code) {
    _session.sendControl(InputEvent.key(code, true, ctrl: _ctrl, alt: _alt, meta: _win));
    _session.sendControl(InputEvent.key(code, false, ctrl: _ctrl, alt: _alt, meta: _win));
  }

  Widget _buildFileDrawer() {
    return Positioned(
      right: 0,
      top: 0,
      bottom: 0,
      width: 320,
      child: Material(
        color: const Color(0xFF161A22),
        child: SafeArea(
          child: Column(
            children: [
              ListTile(
                title: const Text('文件交换'),
                trailing: IconButton(
                  onPressed: () => setState(() => _showFiles = false),
                  icon: const Icon(Icons.close),
                ),
              ),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 12),
                child: Row(
                  children: [
                    Expanded(
                      child: FilledButton(
                        onPressed: _upload,
                        child: const Text('推送到主机'),
                      ),
                    ),
                    const SizedBox(width: 8),
                    IconButton(
                      onPressed: _session.refreshFiles,
                      icon: const Icon(Icons.refresh),
                    ),
                  ],
                ),
              ),
              const Divider(),
              Expanded(
                child: ListView.builder(
                  itemCount: _session.remoteFiles.length,
                  itemBuilder: (context, index) {
                    final file = _session.remoteFiles[index];
                    return ListTile(
                      title: Text(file.name),
                      subtitle: Text('${file.source} · ${_fmtSize(file.size)}'),
                      trailing: IconButton(
                        icon: const Icon(Icons.download),
                        onPressed: () => _download(file),
                      ),
                    );
                  },
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  String _fmtSize(int size) {
    if (size < 1024) {
      return '$size B';
    }
    if (size < 1024 * 1024) {
      return '${(size / 1024).toStringAsFixed(1)} KB';
    }
    return '${(size / 1024 / 1024).toStringAsFixed(1)} MB';
  }
}
