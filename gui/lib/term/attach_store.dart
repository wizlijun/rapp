// The attachments of one text terminal's writing panel (session-resources spec §15): each is copied when it is added, and
// that copy is what is sent.
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/foundation.dart' show listEquals;

import '../l10n/embed/embed_words.dart';

/// The most one attachment may be, in bytes.
const maxAttach = 256 * 1024 * 1024;

String get attachTooBig => embedNow.attachStoreTooBig;
String get attachDenied => embedNow.attachStoreDenied;

final _plainPosix = RegExp(r'^(?:[A-Za-z0-9_@%+=:,./-]|[^\x00-\x7f\s])+$');
final _plainWindows = RegExp(r'^(?:[A-Za-z0-9_.:\\/~+-]|[^\x00-\x7f\s])+$');

/// What PowerShell reads in double quotes: what it expands, and the curly quotes, which are quotes to it.
final _notInDouble = RegExp(r'[$`‘’‚‛“”„]');
final _singleQuote = RegExp("['‘’‚‛]");

/// [path] as it is typed into a shell: in quotes when it has whitespace or a character a shell reads. Single ones for a
/// path that starts with `/`, double ones for a Windows path, unless PowerShell would read something in those.
String quotedPath(String path) {
  if (path.startsWith('/')) return _plainPosix.hasMatch(path) ? path : "'${path.replaceAll("'", r"'\''")}'";
  if (_notInDouble.hasMatch(path)) return "'${path.replaceAllMapped(_singleQuote, (m) => '${m[0]}${m[0]}')}'";
  return _plainWindows.hasMatch(path) ? path : '"$path"';
}

/// Whether [path] is [place] or under it, by path components; case-blind where the file system of [os] is.
bool isUnder(String path, String place, String os) {
  final windows = os == 'windows';
  List<String> parts(String p) {
    if (windows || os == 'macos') p = p.toLowerCase();
    if (windows) p = p.replaceAll('/', r'\').replaceFirst(RegExp(r'^\\\\\?\\(unc\\)?'), ''); // as links are resolved to
    return [for (final s in p.split(windows ? r'\' : '/')) if (s.isNotEmpty && s != '.') s];
  }

  final a = parts(path), b = parts(place);
  return a.length >= b.length && listEquals(a.sublist(0, b.length), b);
}

/// Whether [file] (links followed) is in one of [places]: `denied` in rust/service/src/res/check.rs. By the paths, with the
/// links in a place followed or not, and by identity, which finds the aliases that differ only in text.
bool _inAny(List<String> places, String file) {
  String? real(Directory d) {
    try {
      return d.resolveSymbolicLinksSync();
    } on FileSystemException {
      return null; // not there
    }
  }

  // A directory above may be out of reach (a share's server, what is outside a phone's sandbox): the others tell.
  bool same(String a, String b) {
    try {
      return FileSystemEntity.identicalSync(a, b);
    } on FileSystemException {
      return false;
    }
  }

  for (final p in places) {
    final place = real(Directory(p)), above = real(Directory(p).parent);
    final forms = [p, if (above != null) '$above${Platform.pathSeparator}${_nameOf(p)}', ?place];
    if (forms.any((f) => isUnder(file, f, Platform.operatingSystem))) return true;
    if (place == null) continue;
    for (var d = File(file).parent; ; d = d.parent) {
      if (same(d.path, place)) return true;
      if (d.parent.path == d.path) break;
    }
  }
  return false;
}

String _nameOf(String path) => Uri.file(path).pathSegments.lastWhere((s) => s.isNotEmpty, orElse: () => path);

const _images = {'png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp'};

class Attachment {
  Attachment._(this.n, this.name, this.staged, this.origin, this.bytes, this.image);

  /// Its block's number in the writing panel.
  final int n;
  final String name;

  /// The copy here, alone in a directory of its own.
  final String staged;

  /// Where it was picked; null for a pasted image.
  final String? origin;
  final int bytes;
  final bool image;

  /// Its path on the terminal's device, once it is there.
  String? remote;

  /// The put on its way, or the last one; never fails. Null: none was asked for yet.
  Future<void>? putting;

  /// The terminal was given the path of the copy itself: it stays.
  bool kept = false;
}

/// One per terminal; it outlives a reconnect.
class AttachStore {
  /// [root]: the directory of the copies, asked for each one. [denied]: the places whose files are refused: from a copy the
  /// service could not tell where it came from. [number]: the next block's.
  AttachStore({required this.root, required this.denied, required this.number});

  final String Function() root;
  final List<String> Function() denied;
  final int Function() number;

  final _all = <int, Attachment>{};
  bool _disposed = false;

  Attachment? operator [](int n) => _all[n];

  /// Adds the files at [paths]. Those that cannot be are left out, and the refusal says why.
  Future<({List<Attachment> added, String? refusal})> addFiles(List<String> paths) async {
    final added = <Attachment>[];
    final refusals = <String>{};
    for (final path in paths) {
      if (_disposed) break;
      final name = _nameOf(path);
      try {
        added.add(await _addFile(path, name));
      } on _Refused catch (r) {
        refusals.add(r.why);
      } on FileSystemException {
        refusals.add(embedNow.attachStoreNotAdded(name));
      }
    }
    return (
      added: _disposed ? <Attachment>[] : added,
      refusal: refusals.isEmpty ? null : refusals.join(embedNow.attachStoreSep),
    );
  }

  Future<Attachment> _addFile(String path, String name) async {
    switch (await FileSystemEntity.type(path)) {
      case FileSystemEntityType.file:
        break;
      case FileSystemEntityType.notFound:
        throw _Refused(embedNow.attachStoreGone(name));
      case FileSystemEntityType.directory:
        throw _Refused(embedNow.attachStoreFolder(name));
      default:
        throw _Refused(embedNow.attachStoreNotAdded(name)); // a pipe would be waited for
    }
    final file = File(await File(path).resolveSymbolicLinks());
    if (_inAny(denied(), file.path)) throw _Refused(attachDenied);
    if (await file.length() > maxAttach) throw _Refused(attachTooBig);
    final dot = name.lastIndexOf('.');
    final image = dot >= 0 && _images.contains(name.substring(dot + 1).toLowerCase());
    return _stage(name, path, image, file.copy);
  }

  /// Adds an image that is no file here (a pasted one), a PNG or a [jpeg].
  Future<Attachment> addImage(Uint8List bytes, {bool jpeg = false}) =>
      _stage(jpeg ? 'image.jpg' : 'image.png', null, true, (to) => File(to).writeAsBytes(bytes));

  /// Makes the copy with [write]. Disposed meanwhile: the copy goes again, and the attachment is not one of these.
  Future<Attachment> _stage(String name, String? origin, bool image, Future<File> Function(String to) write) async {
    final at = await Directory(root()).create(recursive: true);
    final dir = await at.createTemp(); // mode 700
    try {
      final copy = await write('${dir.path}${Platform.pathSeparator}$name');
      await _timed(copy);
      final bytes = await copy.length();
      if (bytes > maxAttach) throw _Refused(attachTooBig); // it grew
      final a = Attachment._(number(), name, copy.path, origin, bytes, image);
      _disposed ? _delete(a) : _all[a.n] = a;
      return a;
    } catch (_) {
      dir.deleteSync(recursive: true);
      rethrow;
    }
  }

  /// The time of the last copy made in this run, in seconds: that is as fine as Dart sets it.
  static int _last = 0;

  /// Gives [copy] a time of its own, later than that of every copy before it. A file that is put again is known by its name,
  /// size and time, and a plain copy can have the time of its original.
  static Future<void> _timed(File copy) async {
    _last = math.max(_last + 1, DateTime.now().millisecondsSinceEpoch ~/ 1000);
    try {
      await copy.setLastModified(DateTime.fromMillisecondsSinceEpoch(_last * 1000));
    } on FileSystemException {
      // not where the copy of a read-only file is read-only too (Windows): it can be sent all the same
    }
  }

  /// Attachment [n] left the writing panel: sent, or taken out.
  void drop(int n) {
    final a = _all.remove(n);
    if (a != null) _delete(a);
  }

  /// The terminal is gone.
  void dispose() {
    _disposed = true;
    _all.values.forEach(_delete);
    _all.clear();
  }

  /// At once, so that it is done when the app quits next.
  void _delete(Attachment a) {
    if (a.kept) return;
    bool gone() {
      try {
        File(a.staged).parent.deleteSync(recursive: true);
        return true;
      } on FileSystemException {
        return false;
      }
    }

    // Windows does not delete a file that is still being read.
    if (!gone()) a.putting?.then((_) => gone());
  }
}

class _Refused implements Exception {
  const _Refused(this.why);
  final String why;
}
