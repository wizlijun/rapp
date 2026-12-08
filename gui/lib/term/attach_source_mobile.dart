// Attachments on phones and tablets (session-resources spec §15): the system's pickers and clipboard, over the channel of
// IosPlugin.swift or RappApplication.kt.
import 'dart:async';

import '../embed/session_copy.dart';
import '../mobile_channel.dart';
import 'attach_channel.dart';
import 'attach_source.dart';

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
  Future<SessionCopy?> clipboard({void Function()? coming}) => _told(_channel.readClipboardCopy, coming);
  @override
  Future<List<String>> pick(AttachKind kind, {void Function()? coming}) =>
      _told(() => _channel.pickAttachments(kind), coming);
  @override
  bool get givesCopies => true;

  /// [ask], with [coming] called when native says so meanwhile.
  Future<T> _told<T>(Future<T> Function() ask, void Function()? coming) async {
    final said = _channel.events.where((e) => e == attachmentsComing).listen((_) => coming?.call());
    try {
      return await ask();
    } finally {
      unawaited(said.cancel());
    }
  }
}
