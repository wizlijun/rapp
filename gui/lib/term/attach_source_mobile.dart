// Attachments on phones and tablets (session-resources spec §15): the system's pickers and clipboard, over the channel of
// IosPlugin.swift or RappApplication.kt.
import 'package:flutter/services.dart';

import '../embed/session_copy.dart';
import '../mobile_channel.dart';
import 'attach_source.dart';
import 'attach_store.dart' show attachTooBig;

class MobileAttachSource implements AttachSource {
  const MobileAttachSource._(this._channel, this.kinds);

  /// Asks once whether there is a camera.
  static Future<MobileAttachSource> on(MobileChannel channel) async {
    var camera = false;
    try {
      camera = await channel.hasCamera();
    } catch (_) {}
    return MobileAttachSource._(channel, [AttachKind.photos, if (camera) AttachKind.camera, AttachKind.files]);
  }

  final MobileChannel _channel;
  @override
  final List<AttachKind> kinds;

  @override
  Future<SessionCopy?> clipboard() => _channel.readClipboardCopy();
  @override
  Future<List<String>> pick(AttachKind kind) => _channel.pickAttachments(kind);
  @override
  bool get givesCopies => true;
}

/// [MobileChannel.pickAttachments] over either platform's [channel]. Native answers {paths, failed, tooBig}: the copies, and
/// how many more there is no copy of.
Future<List<String>> askAttachments(MethodChannel channel, AttachKind kind) async {
  final Map<String, Object?> m;
  try {
    m = await channel.invokeMapMethod<String, Object?>('pickAttachments', {'kind': kind.name}) ?? const {};
  } on PlatformException catch (e) {
    if (e.code == 'busy') return const [];
    if (e.code == 'no_camera') throw const PickedPartly([], '相机没有开放给 rApp，去系统设置里打开');
    rethrow;
  }
  final paths = List<String>.from(m['paths'] as List? ?? const []);
  final failed = m['failed'] as int? ?? 0, tooBig = m['tooBig'] as int? ?? 0;
  if (failed == 0 && tooBig == 0) return paths;
  if (paths.isEmpty && tooBig == 0) throw PlatformException(code: 'failed');
  throw PickedPartly(paths, [if (tooBig > 0) attachTooBig, if (failed > 0) '有 $failed 个没能加上'].join('；'));
}
