// What a platform supplies for attachments to a text terminal's writing panel (session-resources spec §15): its clipboard
// and its pickers.
import '../embed/session_copy.dart';

enum AttachKind { photos, camera, files }

abstract class AttachSource {
  /// What the clipboard holds: text, an image (PNG) or files; null for nothing that can be pasted.
  Future<SessionCopy?> clipboard();

  /// The files picked, by their paths here; empty when it was cancelled.
  Future<List<String>> pick(AttachKind kind);

  /// What can be picked from; a computer has [AttachKind.files] only.
  List<AttachKind> get kinds;
}
