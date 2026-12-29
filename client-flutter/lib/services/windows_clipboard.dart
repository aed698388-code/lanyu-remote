import 'dart:io';

import 'windows_clipboard_stub.dart'
    if (dart.library.ffi) 'windows_clipboard_ffi.dart' as impl;

Future<void> writeFilesToWindowsClipboard(List<String> paths) {
  if (!Platform.isWindows) {
    return Future.value();
  }
  return impl.writeFilesToWindowsClipboard(paths);
}

Future<List<String>> readFilesFromWindowsClipboard() {
  if (!Platform.isWindows) {
    return Future.value(const []);
  }
  return impl.readFilesFromWindowsClipboard();
}
