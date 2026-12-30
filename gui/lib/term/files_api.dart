// The files a text terminal hands over (session-resources spec §14): what they are, and how the app asks for them; and
// how it puts one into a session (§15). A computer asks its service (ServiceFiles), a phone or tablet its hub (HubFiles).
import 'package:flutter/foundation.dart';

import '../view/show_copy.dart' show PreviewKind;

/// One file of a session's list.
@immutable
class TermFile {
  const TermFile(
      {required this.addr, required this.path, this.size, this.seen = const [], this.how = '', this.at, this.own = false, this.dir = false});

  /// `rapp://device/session/path`: what it is got by.
  final String addr;

  /// Where it is on its own device.
  final String path;

  /// Null when the device could not tell (in time).
  final int? size;

  /// How it is written on the terminal's screen, in every way it is; empty when it is not there.
  final List<String> seen;

  /// How it got on the list: `said` (a program handed it over), `put`, `screen`; empty when the device did not tell.
  final String how;

  /// When it was handed over (Unix ms); null when the device did not tell.
  final int? at;

  /// It is in the service's own data (a program handed over one of the service's files): not for a person to be shown.
  final bool own;

  /// A folder: it is not got, its page shows what is in it ([FilesApi.listDir]).
  final bool dir;

  static TermFile? fromJson(Object? v) {
    if (v is! Map) return null;
    final addr = v['addr'], path = v['path'], size = v['size'], seen = v['seen'], how = v['how'], at = v['at'], own = v['own'];
    final dir = v['dir'];
    if (addr is! String || path is! String) return null;
    return TermFile(addr: addr, path: path, size: size is int ? size : null, how: how is String ? how : '', at: at is int ? at : null, own: own == true, dir: dir == true, seen: [
      if (seen is List)
        for (final s in seen)
          if (s is String && s.isNotEmpty) s,
    ]);
  }

  /// The `items` of a reply; one without an address or a path is left out.
  static List<TermFile> listFrom(Object? items) => [
        if (items is List)
          for (final i in items) ?fromJson(i),
      ];

  @override
  bool operator ==(Object other) =>
      other is TermFile &&
      other.addr == addr &&
      other.path == path &&
      other.size == size &&
      other.how == how &&
      other.at == at &&
      other.own == own &&
      other.dir == dir &&
      listEquals(other.seen, seen);

  @override
  int get hashCode => Object.hash(addr, path, size, how, at, own, dir, Object.hashAll(seen));
}

/// The files of a session, as one answer told them.
@immutable
class FileList {
  const FileList(this.items, {this.looked = true, this.opens = false});

  final List<TermFile> items;

  /// The device read its screen for this. Else it could not just now, and nothing is known of what is written there.
  final bool looked;

  /// The device can open a file of the session itself ([FilesApi.openThere]).
  final bool opens;

  /// Of a reply; null when that does not say whether the screen was looked at: the device is from before it did.
  static FileList? from(Map<String, dynamic> m) => switch (m['looked']) {
        final bool looked => FileList(TermFile.listFrom(m['items']), looked: looked, opens: m['opens'] == true),
        _ => null,
      };
}

/// One thing in a folder ([DirListing]).
@immutable
class DirEntry {
  const DirEntry({required this.name, required this.path, required this.addr, this.dir = false, this.enter = false, this.size, this.mtime});

  /// Its name in the folder.
  final String name;

  /// Where it is on its own device.
  final String path;

  /// `rapp://device/session/path`: what it is got or listed by.
  final String addr;

  /// A folder.
  final bool dir;

  /// A folder its device lists too.
  final bool enter;

  /// Bytes, and when it was last changed (Unix ms); null when the device did not tell.
  final int? size, mtime;

  static DirEntry? fromJson(Object? v) => switch (v) {
        {'name': final String name, 'path': final String path, 'addr': final String addr} => DirEntry(
            name: name,
            path: path,
            addr: addr,
            dir: v['dir'] == true,
            enter: v['enter'] == true,
            size: v['size'] is int ? v['size'] as int : null,
            mtime: v['mtime'] is int ? v['mtime'] as int : null),
        _ => null,
      };
}

/// What is in one folder, one level, as its device told it.
@immutable
class DirListing {
  const DirListing(this.path, this.entries, {this.more = 0});

  /// The folder, on its own device.
  final String path;

  final List<DirEntry> entries;

  /// How many more there are than [entries].
  final int more;

  /// Of a `res_dir` reply. Fails with a [FileError] (`bad reply`) without a path or items; an entry without a name, a path or
  /// an address is left out.
  static DirListing from(Map<String, dynamic> m) => switch (m) {
        {'path': final String path, 'items': final List items} => DirListing(path, [for (final i in items) ?DirEntry.fromJson(i)],
            more: m['more'] is int ? m['more'] as int : 0),
        _ => throw const FileError('bad reply'),
      };
}

/// A file that is on this device now.
class GotFile {
  const GotFile(this.path, {this.stale = false, this.why, this.at});

  GotFile.fromJson(Map<String, dynamic> m)
      : this('${m['path']}',
            stale: m['stale'] == true,
            why: m['why'] is String ? m['why'] as String : null,
            at: m['at'] is int ? m['at'] as int : null);

  final String path;

  /// The copy from before, got [at] (Unix ms): [why] there is no newer one.
  final bool stale;
  final String? why;
  final int? at;
}

/// A preview that is on this device now: a smaller copy of a picture or video, of [bytes]; the original has [orig] bytes
/// and is [width] × [height] (null: not known).
class GotPreview extends GotFile {
  const GotPreview(super.path,
      {required this.kind, required this.bytes, this.orig, this.width, this.height, super.stale, super.why, super.at});

  /// Of a `res_preview` answer. Fails with a [FileError] (`bad reply`) without a path, its bytes, or a kind it knows.
  factory GotPreview.fromJson(Map<String, dynamic> m) {
    final kind = PreviewKind.values.where((k) => k.name == m['kind']).firstOrNull;
    final f = GotFile.fromJson(m);
    if (kind == null || m['path'] is! String || m['bytes'] is! int) throw const FileError('bad reply');
    // A side of 0 is one that is not known.
    int? side(Object? v) => v is int && v > 0 ? v : null;
    return GotPreview(f.path,
        kind: kind,
        bytes: m['bytes'] as int,
        orig: m['orig'] is int ? m['orig'] as int : null,
        width: side(m['w']),
        height: side(m['h']),
        stale: f.stale,
        why: f.why,
        at: f.at);
  }

  final PreviewKind kind;
  final int bytes;
  final int? orig, width, height;
}

/// Why a file was not got or put, in the device's own words (`gone`, `offline`, …).
class FileError implements Exception {
  const FileError(this.why);
  final String why;
  @override
  String toString() => why;
}

/// What a person tapped that a session said, found on its device (rt-doc-open: a path in a Host's answer at the round
/// table). Its own interface: not every [FilesApi] has it.
abstract class SaidFiles {
  /// What [written], as it was seen in what session [term] of [device] said, is there: its file or folder, on that session's
  /// list now, so that [FilesApi.get] gets it as a tap. Fails with a [FileError] in the device's words (`not handed over`:
  /// not said there; `gone`; `denied`; `no session`; `unknown op` or `old version`: an older device; `offline`).
  Future<TermFile> find(String device, String term, String written);
}

/// Of a `res_find` reply: the file or folder [written] means, as one found on the screen. Fails with a [FileError]
/// (`bad reply`) without a path or an address.
TermFile foundIn(Map<String, dynamic> m, String written) => switch (m) {
      {'path': final String path, 'addr': final String addr} when path.isNotEmpty && addr.startsWith('rapp://') =>
        TermFile(addr: addr, path: path, how: 'screen', dir: m['dir'] == true, seen: [written]),
      _ => throw const FileError('bad reply'),
    };

/// More must come than the get was to take without a question ([FilesApi.get]): nothing came.
class FileTooBig extends FileError {
  const FileTooBig(this.size) : super('big');

  /// Of the whole file.
  final int size;
}

/// The transfer was cut: what came is kept, and the next get goes on from there.
const brokenOff = 'broken off';

/// A put went without the last word of the other device: the file may be there.
const noAnswer = 'no answer';

/// The service of this computer is from before it could put a file.
const oldService = 'old service';

/// How a put ended that nobody answered, by how much of it had gone as last told (null: nothing was).
String unanswered((int sent, int size)? far) => far == null || far.$1 == far.$2 ? noAnswer : brokenOff;

/// The app of a `res_open` reply, and what it is called. Fails with a [FileError] when it names none.
({String app, String name}) openedIn(Map<String, dynamic> m) => switch (m) {
      {'app': final String app, 'name': final String name} when app.isNotEmpty => (app: app, name: name),
      _ => throw const FileError('bad reply'),
    };

/// One file on its way here.
abstract class FileGet {
  /// Fails with a [FileError].
  Future<GotFile> get done;

  /// Breaks it off: [done] fails, unless the file was there already.
  void stop();
}

/// The preview of a file on its way here.
abstract class FilePreviewGet {
  /// Null: the file has none, get the original. Fails with a [FileError].
  Future<GotPreview?> get done;

  /// Breaks it off: [done] fails, unless it was there already.
  void stop();
}

/// One file on its way into a session.
abstract class FilePut {
  /// Its path there. Fails with a [FileError].
  Future<String> get done;

  /// Breaks it off: [done] fails, unless the file was there already.
  void stop();
}

abstract class FilesApi {
  /// The files and folders of session [term] of [device]; null when that device is too old to find any on its screen. Throws when it
  /// could not be asked, or refused.
  Future<FileList?> list(String device, String term);

  /// What is in the folder at [addr] of [device], one level, for a person who opened it. Fails with a [FileError] in the device's
  /// words (`not handed over`, `denied`, `gone`, `cannot read`, …; [oldService], `unknown op`: from before folders were listed).
  Future<DirListing> listDir(String device, String addr);

  /// Gets a file for a person who tapped it. The card and the outline of a document (`view/beside.dart`) are got with it too: a
  /// person opened the document, so these are asked for as by one. Nothing else may call this (spec §4.4). When more than
  /// [askOver] bytes must come, it fails with [FileTooBig] instead; null: however many. [refs]: what a document refers to
  /// comes too, as far as it does in about 15 s, before it is done. [onProgress] is told how far the file itself is, at most
  /// 4 times a second, or never (an older service).
  FileGet get(String device, String addr, {int? askOver, bool refs = false, void Function(int got, int size)? onProgress});

  /// Gets a smaller copy of a picture or video for a person who tapped it on a phone or tablet. While its device makes
  /// it, [onMaking] is told how far that is ([pct]) or how many are before it ([ahead]); while it comes, [onProgress]. A
  /// computer shows originals: null at once.
  FilePreviewGet preview(String device, String addr,
      {void Function(int pct, int ahead)? onMaking, void Function(int got, int size)? onProgress});

  /// Opens a file with the default app of its own device, for a person who asked for that; nothing comes here. That app,
  /// as a session of [device] is opened by. It can take the device 45 s. Fails with a [FileError].
  Future<({String app, String name})> openThere(String device, String addr);

  /// Puts [file] of this device into session [term] of [device], for a person who sends it. [onProgress] is told at most 4
  /// times a second, or never (an older service). [again]: it was put before and did not succeed, so it may be there.
  FilePut put(String device, String term, String file, {void Function(int sent, int size)? onProgress, bool again = false});
}
