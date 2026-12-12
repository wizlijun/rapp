// This device's clipboard stamp for [ClipSync] (SF-261212-04): what tells whether something was copied here since.
import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';

import 'session_copy.dart';

/// What [copy] holds, in short: FNV-1a over its kind and content. Where the system has no change number, copying
/// the very same content again is not seen as a change.
String clipFingerprint(SessionCopy? copy) {
  if (copy == null) return 'empty';
  final data = copy.bytes ?? utf8.encode(copy.text ?? copy.files.join('\n'));
  var hash = 0x811c9dc5;
  for (final b in utf8.encode(copy.kind)) {
    hash = ((hash ^ b) * 0x01000193) & 0xffffffff;
  }
  for (final b in data) {
    hash = ((hash ^ b) * 0x01000193) & 0xffffffff;
  }
  return '${copy.kind}:${data.length}:$hash';
}

typedef _SeqC = Uint32 Function();
typedef _Seq = int Function();
typedef _RegC = Uint32 Function(Pointer<Utf16>);
typedef _Reg = int Function(Pointer<Utf16>);
typedef _HasC = Int32 Function(Uint32);
typedef _Has = int Function(int);

class _User32 {
  _User32(DynamicLibrary lib)
      : sequence = lib.lookupFunction<_SeqC, _Seq>('GetClipboardSequenceNumber'),
        register = lib.lookupFunction<_RegC, _Reg>('RegisterClipboardFormatW'),
        has = lib.lookupFunction<_HasC, _Has>('IsClipboardFormatAvailable');
  final _Seq sequence;
  final _Reg register;
  final _Has has;
  late final concealedFormats = [
    for (final name in const ['ExcludeClipboardContentFromMonitorProcessing', 'CanIncludeInClipboardHistory'])
      using((a) => register(name.toNativeUtf16(allocator: a))),
  ];

  static final _User32? instance = () {
    if (!Platform.isWindows) return null;
    try {
      return _User32(DynamicLibrary.open('user32.dll'));
    } catch (_) {
      return null;
    }
  }();
}

/// Windows' clipboard change number (`GetClipboardSequenceNumber`): no clipboard read; null elsewhere.
int? windowsClipboardSequence() {
  final u = _User32.instance;
  if (u == null) return null;
  final n = u.sequence();
  return n == 0 ? null : n;
}

/// A password manager's copy on Windows: it marks the clipboard with one of the formats that keep it out of the
/// clipboard history (KeePass, 1Password, Bitwarden). No clipboard read; false elsewhere.
bool windowsClipboardConcealed() {
  final u = _User32.instance;
  if (u == null) return false;
  return u.concealedFormats.any((f) => f != 0 && u.has(f) != 0);
}
