import 'dart:convert';

import 'package:shared_preferences/shared_preferences.dart';

import '../protocol/messages.dart';

class HistoryStore {
  static const _key = 'saved_hosts_v1';

  Future<List<SavedHost>> load() async {
    final prefs = await SharedPreferences.getInstance();
    final raw = prefs.getStringList(_key) ?? const [];
    return raw
        .map((e) => SavedHost.fromJson(jsonDecode(e) as Map<String, dynamic>))
        .toList();
  }

  Future<void> remember(SavedHost host) async {
    final prefs = await SharedPreferences.getInstance();
    final current = await load();
    current.removeWhere((h) => h.host == host.host && h.port == host.port);
    current.insert(0, host);
    final trimmed = current.take(12).toList();
    await prefs.setStringList(
      _key,
      trimmed.map((h) => jsonEncode(h.toJson())).toList(),
    );
  }
}
