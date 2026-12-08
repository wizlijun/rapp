// What a platform supplies for attachments to a text terminal's writing panel (session-resources spec §15): its clipboard
// and its pickers.
import '../embed/session_copy.dart';
import '../embed/session_host.dart';

enum AttachKind { photos, camera, files }

abstract class AttachSource {
  /// What the clipboard holds: text, an image (PNG) or files; null for nothing that can be pasted.
  Future<SessionCopy?> clipboard();

  /// The files picked, by their paths here; empty when it was cancelled.
  Future<List<String>> pick(AttachKind kind);

  /// What can be picked from; a computer has [AttachKind.files] only.
  List<AttachKind> get kinds;
}

/// The clipboard and the file picker that app sessions have already (Linux, Windows).
class HostAttachSource implements AttachSource {
  const HostAttachSource(this.host);
  final SessionHost host;

  @override
  Future<SessionCopy?> clipboard() => host.readClipboard();
  @override
  Future<List<String>> pick(AttachKind kind) => host.chooseFiles();
  @override
  List<AttachKind> get kinds => const [AttachKind.files];
}

/// A terminal on show, for files dragged over the window.
abstract interface class FileDropTarget {
  /// Files dropped now would be added.
  bool get takesDrop;

  /// Files are held over it, or no longer are.
  void dropOver(bool on);

  void dropped(List<String> paths);
}
