import 'dart:io';

import 'package:flutter/services.dart';

import '../android_channel.dart';
import 'clip_stamp.dart';
import 'session_copy.dart';
import 'session_host.dart';

/// Android: no detached windows, the file picker copies into the cache folder. Text rides the Flutter clipboard,
/// an image the system clipboard through [AndroidChannel]; files never go to the clipboard.
class AndroidSessionHost implements SessionHost {
  AndroidSessionHost(this.root, this.channel);
  final String root;
  final AndroidChannel channel;

  @override
  Future<void> init(Future<Object?> Function(MethodCall call) onDetachCall) async {}

  @override
  bool get supportsDetach => false;
  @override
  bool get supportsInlineNativeComposer => false;
  @override
  MethodChannel? get detachChannel => null;
  @override
  String? get traceDir => null;

  @override
  String downloads() => '$root/files/transfers';

  @override
  Future<String> landed(String path) async {
    try {
      return await channel.publishDownload(path);
    } catch (_) {
      return path; // stays in the app's folder, still usable
    }
  }

  @override
  Future<bool> reveal(String path) async {
    if (!File(path).existsSync()) return false;
    await channel.showDownloads();
    return true;
  }

  @override
  Future<SessionCopy?> readClipboard() async {
    try {
      final image = await channel.clipboardRead();
      if (image != null) return image;
    } catch (_) {} // fall back to text
    final text = (await Clipboard.getData(Clipboard.kTextPlain))?.text;
    return text == null ? null : SessionCopy('text', text: text, uti: 'public.utf8-plain-text');
  }

  @override
  Future<Object?> clipboardStamp() async {
    try {
      return clipFingerprint(await readClipboard());
    } catch (_) {
      return null;
    }
  }

  @override
  Future<bool> clipboardConcealed() async => false;

  @override
  Future<bool> writeClipboard(SessionCopy copy) async {
    final bytes = copy.bytes;
    if (copy.kind == 'image' && bytes != null && bytes.isNotEmpty) return channel.clipboardWrite(bytes);
    final t = copy.text;
    if (copy.kind != 'text' || t == null || t.isEmpty) return false;
    await Clipboard.setData(ClipboardData(text: t));
    return true;
  }

  @override
  Future<List<String>> chooseFiles() async {
    try {
      return await channel.pickFiles();
    } catch (_) {
      return const []; // busy, no Activity, a copy that failed
    }
  }
}
