// What the rapp/ios and rapp/android channels share for attachments: how native is asked, and how it says what it has copied.
import 'package:flutter/services.dart';

import '../l10n/embed/embed_words.dart';
import 'attach_source.dart';
import 'attach_store.dart' show attachTooBig;

/// Native's word that the picker is gone, or the clipboard holds files, and they are being got.
const attachmentsComing = 'attachmentsComing';

/// `pickAttachments` over either platform's [channel].
Future<List<String>> askAttachments(MethodChannel channel, AttachKind kind) async {
  final Map<String, Object?> m;
  try {
    m = await channel.invokeMapMethod<String, Object?>('pickAttachments', {'kind': kind.name}) ?? const {};
  } on PlatformException catch (e) {
    if (e.code == 'busy') return const [];
    if (e.code == 'no_camera') throw PickedPartly(const [], embedNow.attachChannelNoCamera);
    rethrow;
  }
  return gotFiles(m['paths'], m);
}

/// The copies [paths], when `failed` and `tooBig` in [m] say that there is no other file. Else [PickedPartly]; with nothing
/// to add and nothing better to say a PlatformException.
List<String> gotFiles(Object? paths, Map<Object?, Object?> m) {
  final got = List<String>.from(paths as List? ?? const []);
  final failed = m['failed'] as int? ?? 0, tooBig = m['tooBig'] as int? ?? 0;
  if (failed == 0 && tooBig == 0) return got;
  if (got.isEmpty && tooBig == 0) throw PlatformException(code: 'failed');
  throw PickedPartly(
      got,
      [if (tooBig > 0) attachTooBig, if (failed > 0) embedNow.attachChannelSomeFailed(failed)]
          .join(embedNow.attachStoreSep));
}
