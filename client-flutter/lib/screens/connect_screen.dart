import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';

import '../protocol/messages.dart';
import '../services/history_store.dart';
import 'scan_screen.dart';
import 'session_screen.dart';

class ConnectScreen extends StatefulWidget {
  const ConnectScreen({super.key});

  @override
  State<ConnectScreen> createState() => _ConnectScreenState();
}

class _ConnectScreenState extends State<ConnectScreen> {
  final _host = TextEditingController();
  final _port = TextEditingController(text: '$kDefaultPort');
  final _pin = TextEditingController();
  final _history = HistoryStore();
  List<SavedHost> _saved = [];
  String? _error;
  bool _busy = false;

  @override
  void initState() {
    super.initState();
    _reloadHistory();
  }

  Future<void> _reloadHistory() async {
    final items = await _history.load();
    if (mounted) {
      setState(() => _saved = items);
    }
  }

  @override
  void dispose() {
    _host.dispose();
    _port.dispose();
    _pin.dispose();
    super.dispose();
  }

  Future<void> _applyPayload(String raw) async {
    try {
      final parsed = PairingUri.parse(raw);
      setState(() {
        _host.text = parsed.host;
        _port.text = '${parsed.port}';
        _pin.text = parsed.pin;
        _error = null;
      });
    } catch (err) {
      setState(() => _error = '无法解析配对内容：$err');
    }
  }

  Future<void> _scan() async {
    final result = await Navigator.of(context).push<String>(
      MaterialPageRoute(builder: (_) => const ScanScreen()),
    );
    if (result != null) {
      await _applyPayload(result);
    }
  }

  Future<void> _connect() async {
    final host = _host.text.trim();
    final port = int.tryParse(_port.text.trim()) ?? kDefaultPort;
    final pin = _pin.text.trim();
    if (host.isEmpty || pin.length != 6) {
      setState(() => _error = '请填写局域网 IP，以及主机上显示的 6 位 PIN');
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await _history.remember(SavedHost(
        host: host,
        port: port,
        pin: pin,
        name: host,
      ));
      if (!mounted) {
        return;
      }
      await Navigator.of(context).push(
        MaterialPageRoute(
          builder: (_) => SessionScreen(host: host, port: port, pin: pin),
        ),
      );
      await _reloadHistory();
    } catch (err) {
      setState(() => _error = '$err');
    } finally {
      if (mounted) {
        setState(() => _busy = false);
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final isAndroid = Platform.isAndroid;
    return Scaffold(
      body: SafeArea(
        child: Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 520),
            child: ListView(
              padding: const EdgeInsets.fromLTRB(24, 32, 24, 24),
              children: [
                Text(
                  '岚域远控',
                  style: Theme.of(context).textTheme.headlineMedium?.copyWith(
                        fontWeight: FontWeight.w700,
                        letterSpacing: 0.4,
                      ),
                ),
                const SizedBox(height: 8),
                Text(
                  '同一局域网，高清高帧率。扫码配对，低延迟观看并操控 Windows 桌面。',
                  style: Theme.of(context).textTheme.bodyMedium?.copyWith(
                        color: Colors.white70,
                      ),
                ),
                const SizedBox(height: 28),
                TextField(
                  controller: _host,
                  decoration: const InputDecoration(
                    labelText: '主机局域网 IP',
                    hintText: '例如 192.168.1.10',
                  ),
                  keyboardType: TextInputType.url,
                ),
                const SizedBox(height: 12),
                Row(
                  children: [
                    Expanded(
                      child: TextField(
                        controller: _port,
                        decoration: const InputDecoration(labelText: '端口'),
                        keyboardType: TextInputType.number,
                        inputFormatters: [FilteringTextInputFormatter.digitsOnly],
                      ),
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: TextField(
                        controller: _pin,
                        decoration: const InputDecoration(labelText: '配对 PIN'),
                        keyboardType: TextInputType.number,
                        maxLength: 6,
                        inputFormatters: [FilteringTextInputFormatter.digitsOnly],
                      ),
                    ),
                  ],
                ),
                if (_error != null) ...[
                  const SizedBox(height: 8),
                  Text(_error!, style: const TextStyle(color: Color(0xFFFF8A80))),
                ],
                const SizedBox(height: 16),
                FilledButton.icon(
                  onPressed: _busy ? null : _connect,
                  icon: const Icon(Icons.cast_connected),
                  label: Text(_busy ? '正在连接…' : '连接主机'),
                ),
                const SizedBox(height: 10),
                OutlinedButton.icon(
                  onPressed: () async {
                    final data = await Clipboard.getData('text/plain');
                    if (data?.text != null) {
                      await _applyPayload(data!.text!);
                    }
                  },
                  icon: const Icon(Icons.content_paste),
                  label: const Text('从剪贴板粘贴配对链接'),
                ),
                if (isAndroid) ...[
                  const SizedBox(height: 10),
                  OutlinedButton.icon(
                    onPressed: _scan,
                    icon: const Icon(Icons.qr_code_scanner),
                    label: const Text('扫描主机二维码'),
                  ),
                ],
                const SizedBox(height: 28),
                Text('最近连接', style: Theme.of(context).textTheme.titleMedium),
                const SizedBox(height: 8),
                if (_saved.isEmpty)
                  const Text('还没有保存的主机。', style: TextStyle(color: Colors.white54)),
                ..._saved.map(
                  (item) => Card(
                    child: ListTile(
                      leading: const Icon(Icons.desktop_windows_outlined),
                      title: Text(item.name),
                      subtitle: Text('${item.host}:${item.port}'),
                      trailing: const Icon(Icons.chevron_right),
                      onTap: () {
                        setState(() {
                          _host.text = item.host;
                          _port.text = '${item.port}';
                          _pin.text = item.pin;
                        });
                      },
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
