import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';
import 'package:win32/win32.dart';

const int _cfHdrop = 15;
const int _dropFilesHeader = 20;

Future<void> writeFilesToWindowsClipboard(List<String> paths) async {
  if (!Platform.isWindows || paths.isEmpty) {
    return;
  }
  final units = <int>[];
  for (final path in paths) {
    units.addAll(path.codeUnits);
    units.add(0);
  }
  units.add(0);

  final bytes = _dropFilesHeader + units.length * 2;
  final hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
  if (hmem == nullptr) {
    throw StateError('GlobalAlloc 失败');
  }
  final ptr = GlobalLock(hmem);
  if (ptr == nullptr) {
    throw StateError('GlobalLock 失败');
  }
  final base = ptr.cast<Uint8>();
  base.asTypedList(bytes).fillRange(0, bytes, 0);
  base.cast<Uint32>().value = _dropFilesHeader;
  (base + 16).cast<Int32>().value = 1; // fWide
  final dest = (base + _dropFilesHeader).cast<Uint16>();
  for (var i = 0; i < units.length; i++) {
    dest[i] = units[i];
  }
  GlobalUnlock(hmem);

  if (OpenClipboard(0) == 0) {
    throw StateError('OpenClipboard 失败');
  }
  EmptyClipboard();
  if (SetClipboardData(_cfHdrop, hmem.address) == 0) {
    CloseClipboard();
    throw StateError('SetClipboardData(CF_HDROP) 失败');
  }
  CloseClipboard();
}

Future<List<String>> readFilesFromWindowsClipboard() async {
  if (!Platform.isWindows) {
    return const [];
  }
  if (OpenClipboard(0) == 0) {
    return const [];
  }
  try {
    final handle = GetClipboardData(_cfHdrop);
    if (handle == 0) {
      return const [];
    }
    final count = DragQueryFile(handle, 0xFFFFFFFF, nullptr, 0);
    final out = <String>[];
    for (var i = 0; i < count; i++) {
      final len = DragQueryFile(handle, i, nullptr, 0);
      final buf = wsalloc(len + 1);
      DragQueryFile(handle, i, buf, len + 1);
      out.add(buf.toDartString());
      free(buf);
    }
    return out;
  } finally {
    CloseClipboard();
  }
}
