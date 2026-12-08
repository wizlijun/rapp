// What a platform supplies for attachments to a text terminal's writing panel (session-resources spec §15): its clipboard
// and its pickers.
import 'package:flutter/services.dart' show Clipboard;

import '../embed/session_copy.dart';
import '../embed/session_host.dart';

enum AttachKind { photos, camera, files }

abstract class AttachSource {
  /// What the clipboard holds: text, an image (a PNG, or a JPEG by its uti) or files; null for nothing that can be pasted.
  /// [PickedPartly] when some of the files could not be had. [coming]: called when files are being got, which can take long.
  Future<SessionCopy?> clipboard({void Function()? coming});

  /// The files picked, by their paths here; empty when it was cancelled. [PickedPartly] when some could not be had.
  /// [coming]: called when the picker is gone and the files are being got.
  Future<List<String>> pick(AttachKind kind, {void Function()? coming});

  /// The files it gives (picked, or from the clipboard) are copies made for this, each alone in a directory of its own.
  /// Whoever adds them deletes those directories.
  bool get givesCopies;

  /// What can be picked from; a computer has [AttachKind.files] only.
  List<AttachKind> get kinds;
}

/// Not all that was picked or is on the clipboard could be had: [paths] could; [why] says what about the rest, for a person.
class PickedPartly implements Exception {
  const PickedPartly(this.paths, this.why);
  final List<String> paths;
  final String why;
}

/// One URL and nothing else.
final _url = RegExp(r'^(?:[A-Za-z][A-Za-z0-9+.-]*://|data:image/)\S+$');

/// What a terminal gets of a clipboard that holds [copy] and the plain [text]: files first; then the text, also when an image
/// comes with it (cells copied in Numbers or Excel), unless it is only that image's URL (a picture copied in a browser).
SessionCopy? terminalCopy(SessionCopy? copy, String? text) {
  if (copy != null && (copy.kind == 'text' || copy.files.isNotEmpty)) return copy;
  final t = text?.trim() ?? '';
  if (t.isEmpty || (copy?.kind == 'image' && _url.hasMatch(t))) return copy;
  return SessionCopy('text', text: text, uti: 'public.utf8-plain-text');
}

/// [terminalCopy] of what [read] gives and of [text], asked for only when that is no text. An image that could not be read
/// (too big) does not keep the text from it.
Future<SessionCopy?> readForTerminal(Future<SessionCopy?> Function() read, Future<String?> Function() text) async {
  final SessionCopy? copy;
  try {
    copy = await read();
  } catch (_) {
    final instead = terminalCopy(const SessionCopy('image'), await text());
    if (instead?.kind == 'text') return instead;
    rethrow;
  }
  return copy?.kind == 'text' ? copy : terminalCopy(copy, await text());
}

/// The clipboard's plain text as Flutter reads it; null without any, or without a clipboard.
Future<String?> clipboardText() async {
  try {
    return (await Clipboard.getData(Clipboard.kTextPlain))?.text;
  } catch (_) {
    return null;
  }
}

/// The clipboard and the file picker that app sessions have already (Linux, Windows).
class HostAttachSource implements AttachSource {
  const HostAttachSource(this.host);
  final SessionHost host;

  @override
  Future<SessionCopy?> clipboard({void Function()? coming}) => readForTerminal(host.readClipboard, clipboardText);
  @override
  Future<List<String>> pick(AttachKind kind, {void Function()? coming}) => host.chooseFiles();
  @override
  bool get givesCopies => false;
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
