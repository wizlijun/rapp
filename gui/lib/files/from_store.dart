// The files of other devices that are kept here: got from them, or sent by them (session-resources spec §4.2, §6.5, §16).
// `rust/conn/src/res/store.rs` writes them, and says where: `files/from/<device>/<its path there>`, sent ones
// `files/from/<device>/<YYYYMMDD>/<name>`. Nothing else is recorded: all that is told here is read from the disk.
import 'dart:io';
import 'dart:isolate';

import 'package:flutter/foundation.dart';

import '../view/beside.dart' show isCompanion;
import 'came.dart';

/// One of them.
@immutable
class FromFile {
  const FromFile({required this.device, required this.path, required this.source, required this.at, required this.size});

  /// The id of the device it came from.
  final String device;

  /// Where it is here.
  final String path;

  /// Its path on [device]; null: it was sent here. Told by its place here: one capital letter at the top is a drive.
  final String? source;

  /// When it came here. Its modification time is that of the source.
  final DateTime at;
  final int size;

  String get name => _last(path);
}

final _sep = Platform.pathSeparator;

String _last(String path) => path.split(RegExp(r'[/\\]')).last;

/// The end of the name of a copy that is not complete: `PART` in store.rs.
const _part = '.rapp-part';

/// A part changed less than this ago may be one that is being written.
const _writing = Duration(minutes: 10);

/// What the Finder leaves in a directory it has shown.
const _finders = '.DS_Store';

/// The files and directories below [dir], each directory after what is in it. Links are left out and not followed, [dir]
/// itself too, and so is what goes in the meantime or cannot be read.
@visibleForTesting
Iterable<FileSystemEntity> below(String dir) sync* {
  if (!_isDir(dir)) return;
  final List<FileSystemEntity> here;
  try {
    here = Directory(dir).listSync(followLinks: false);
  } on FileSystemException {
    return;
  }
  for (final e in here) {
    if (e is Directory) yield* below(e.path);
    if (e is! Link) yield e;
  }
}

bool _isDir(String path) => FileSystemEntity.typeSync(path, followLinks: false) == FileSystemEntityType.directory;

/// The path on its device of what is [at] these names below the device's directory; null: it was sent here.
String? _sourceOf(List<String> at) {
  if (at.length == 2 && _isDay(at.first)) return null;
  if (at.length > 1 && RegExp(r'^[A-Z]$').hasMatch(at.first)) return '${at.first}:\\${at.skip(1).join('\\')}';
  return '/${at.join('/')}';
}

bool _isDay(String name) {
  if (!RegExp(r'^\d{8}$').hasMatch(name)) return false;
  final month = int.parse(name.substring(4, 6)), day = int.parse(name.substring(6));
  final d = DateTime.utc(int.parse(name.substring(0, 4)), month, day);
  return d.month == month && d.day == day;
}

List<FromFile> _list(String from) {
  final out = <FromFile>[];
  for (final e in below(from)) {
    if (e is! File || e.path.endsWith(_part) || _last(e.path) == _finders) continue;
    final at = e.path.substring(from.length + 1).split(_sep);
    final s = FileStat.statSync(e.path);
    if (at.length < 2 || s.type != FileSystemEntityType.file) continue;
    final source = _sourceOf(at.sublist(1));
    // It came with its document, and is shown with that.
    if (source != null && isCompanion(source)) continue;
    out.add(FromFile(device: at.first, path: e.path, source: source, at: cameAt(e.path, s), size: s.size));
  }
  return out..sort((a, b) => b.at.compareTo(a.at));
}

int _bytes(String from) {
  var n = 0;
  for (final e in below(from)) {
    if (e is! File) continue;
    final s = FileStat.statSync(e.path);
    if (s.type == FileSystemEntityType.file) n += s.size;
  }
  return n;
}

/// Whether it is gone now.
bool _dropIfEmpty(String dir) {
  try {
    final left = Directory(dir).listSync(followLinks: false);
    if (left.length == 1 && left.single is File && _last(left.single.path) == _finders) {
      left.single.deleteSync();
    } else if (left.isNotEmpty) {
      return false;
    }
    Directory(dir).deleteSync();
    return true;
  } on FileSystemException {
    return false;
  }
}

bool _delete(String from, String path) {
  if (!path.startsWith('$from$_sep')) return false;
  final at = path.substring(from.length + 1).split(_sep);
  if (at.contains('..')) return false;
  final dirs = [from];
  for (final name in at.take(at.length - 1)) {
    dirs.add('${dirs.last}$_sep$name');
  }
  final type = FileSystemEntity.typeSync(path, followLinks: false);
  if (type == FileSystemEntityType.notFound) return true;
  // A link on the way there leads to what is not ours.
  if (type != FileSystemEntityType.file || !dirs.every(_isDir)) return false;
  try {
    File(path).deleteSync();
  } on FileSystemException {
    return false;
  }
  for (final dir in dirs.skip(1).toList().reversed) {
    if (!_dropIfEmpty(dir)) break;
  }
  return true;
}

({int freed, bool left}) _clear(String from, DateTime now) {
  var freed = 0, left = false;
  for (final e in below(from)) {
    if (e is Directory) {
      _dropIfEmpty(e.path);
      continue;
    }
    final s = FileStat.statSync(e.path);
    if (s.type != FileSystemEntityType.file) continue;
    if (_isNew(e.path, s, now)) {
      left |= !e.path.endsWith(_part);
      continue;
    }
    try {
      e.deleteSync();
      freed += s.size;
    } on FileSystemException {
      left = true;
    }
  }
  return (freed: freed, left: left);
}

/// A part that may be being written, or a copy that came since [now].
bool _isNew(String path, FileStat s, DateTime now) {
  if (!path.endsWith(_part)) return cameAt(path, s).isAfter(now);
  bool near(DateTime t) => now.difference(t).abs() < _writing;
  // On Windows `changed` is when it was made, and only the modification time follows the writing.
  return near(s.changed) || (Platform.isWindows && near(s.modified));
}

/// [FromFile]s in the data root [dataRoot]. All work is done in another isolate. Nothing fails because files come or go at
/// the same time.
class FromStore {
  FromStore(this.dataRoot);
  final String dataRoot;

  String get _from => '$dataRoot${_sep}files${_sep}from';

  /// The previews of pictures and videos, which `rust/conn/src/res/store.rs` (`preview_path`) keeps beside the copies. They are
  /// not listed or deleted one by one; they count in what is taken up, and go with the clearing.
  String get _previews => '$dataRoot${_sep}files${_sep}previews';

  /// Newest first. Copies that are not complete are left out, and so are the cards and outlines of documents.
  Future<List<FromFile>> list() {
    final from = _from;
    return Isolate.run(() => _list(from));
  }

  /// What they take up, those that [list] leaves out too, and the previews.
  Future<int> bytes() {
    final from = _from, previews = _previews;
    return Isolate.run(() => _bytes(from) + _bytes(previews));
  }

  /// Deletes [f], and the directories that leaves empty; whether it is gone now.
  Future<bool> delete(FromFile f) {
    final from = _from, path = f.path;
    return Isolate.run(() => _delete(from, path));
  }

  /// Deletes all of them, previews too, but what is being written or has come since [now]; gives the bytes freed, and whether
  /// something is left besides what is being written.
  Future<({int freed, bool left})> clear({DateTime? now}) {
    final from = _from, previews = _previews, at = now ?? DateTime.now();
    return Isolate.run(() {
      final a = _clear(from, at), b = _clear(previews, at);
      return (freed: a.freed + b.freed, left: a.left || b.left);
    });
  }
}
