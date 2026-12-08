// The attachments of one text terminal's writing panel (session-resources spec §15): each is copied when it is added, and
// that copy is what is sent.
import 'dart:io';
import 'dart:typed_data';

/// The most one attachment may be, in bytes.
const maxAttach = 256 * 1024 * 1024;

const attachTooBig = '太大了，最多 256 MB';
const attachDenied = '这个位置的文件不能送';

final _plainPosix = RegExp(r'^(?:[A-Za-z0-9_@%+=:,./-]|[^\x00-\x7f\s])+$');
final _plainWindows = RegExp(r'^(?:[A-Za-z0-9_.:\\/~+-]|[^\x00-\x7f\s])+$');

/// [path] as it is typed into a shell: in quotes when it has whitespace or a character a shell reads. Single ones for a
/// path that starts with `/`, double ones for a Windows path.
String quotedPath(String path) {
  if (path.startsWith('/')) return _plainPosix.hasMatch(path) ? path : "'${path.replaceAll("'", r"'\''")}'";
  return _plainWindows.hasMatch(path) ? path : '"$path"';
}

/// Whether [file] (links followed) is in one of [places]: `denied` in rust/service/src/res/check.rs, by identity alone, as a
/// file that exists is only in places that do.
bool _inAny(List<String> places, String file) {
  for (final p in places) {
    final String place;
    try {
      place = Directory(p).resolveSymbolicLinksSync();
    } on FileSystemException {
      continue; // not there
    }
    for (var d = File(file).parent; ; d = d.parent) {
      if (FileSystemEntity.identicalSync(d.path, place)) return true;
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

  /// The last put of it ended without an answer: it may be there.
  bool unsure = false;

  /// The put on its way, or the last one; never fails.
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
  bool get isEmpty => _all.isEmpty;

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
        refusals.add('没能加上：$name');
      }
    }
    return (added: _disposed ? <Attachment>[] : added, refusal: refusals.isEmpty ? null : refusals.join('；'));
  }

  Future<Attachment> _addFile(String path, String name) async {
    switch (await FileSystemEntity.type(path)) {
      case FileSystemEntityType.file:
        break;
      case FileSystemEntityType.notFound:
        throw _Refused('文件已经不在了：$name');
      case FileSystemEntityType.directory:
        throw _Refused('不支持文件夹：$name');
      default:
        throw _Refused('没能加上：$name'); // a pipe would be waited for
    }
    final file = File(await File(path).resolveSymbolicLinks());
    if (_inAny(denied(), file.path)) throw const _Refused(attachDenied);
    if (await file.length() > maxAttach) throw const _Refused(attachTooBig);
    final dot = name.lastIndexOf('.');
    final image = dot >= 0 && _images.contains(name.substring(dot + 1).toLowerCase());
    return _stage(name, path, image, file.copy);
  }

  /// Adds an image that is no file here (a pasted one).
  Future<Attachment> addImage(Uint8List png) => _stage('image.png', null, true, (to) => File(to).writeAsBytes(png));

  /// Makes the copy with [write]. Disposed meanwhile: the copy goes again, and the attachment is not one of these.
  Future<Attachment> _stage(String name, String? origin, bool image, Future<File> Function(String to) write) async {
    final at = await Directory(root()).create(recursive: true);
    final dir = await at.createTemp(); // mode 700
    try {
      final copy = await write('${dir.path}${Platform.pathSeparator}$name');
      final bytes = await copy.length();
      if (bytes > maxAttach) throw const _Refused(attachTooBig); // it grew
      final a = Attachment._(number(), name, copy.path, origin, bytes, image);
      _disposed ? _delete(a) : _all[a.n] = a;
      return a;
    } catch (_) {
      dir.deleteSync(recursive: true);
      rethrow;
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
