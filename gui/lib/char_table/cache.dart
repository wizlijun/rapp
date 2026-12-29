// Where the character round table's pictures live on the phone (iOS spec §8.2): `Application Support/rapp/char-table/`,
// kept out of backups (it can all be fetched again). `files/` holds each picture once, named by its sha256; the page and
// the shell's scheme handler read what [CharTableCache.commit] writes next to it:
//  - `index.json`: the export as the computer gave it.
//  - `page-index.json`: `{recruit, packs}` as the page eats them (`packs/index.json`), paths relative to the pack, no `files`.
//  - `routes.json`: each picture the page may ask for, `packs/<device>/<rel>` (the recruit's device is `@default`) and
//    `theme/table-bg.png`, `theme/table-fg.png`, to `files/<sha256>.<ext>`.
//  - `from.json`: which computer, and when.
//  - `kept.json`: the files of the last indexes, newest first, for [CharTableCache.prune].
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

/// The kinds of file an export holds; the computer's `rt_file` refuses any other.
const rtExtensions = {'png', 'webp', 'p2lrt'};

/// One file an index names: the page's path to it ([route]), the computer's name for it ([name], `<sha256>.<ext>`).
class RtFile {
  const RtFile({required this.route, required this.sha256, required this.ext, required this.bytes, required this.theme});
  final String route, sha256, ext;
  final int bytes;

  /// A table picture (`theme/…`), not a pack's.
  final bool theme;

  String get name => '$sha256.$ext';
}

final _shaRe = RegExp(r'^[0-9a-f]{64}$');

/// Every file [index] names, in its order; the same file in many seats (the recruit) once per seat. A malformed entry
/// (a path out of its pack, a sha256 that is not 64 hex, an unknown kind) throws a [FormatException]: the export is
/// broken, and the phone keeps what it has.
List<RtFile> rtFiles(Map<String, Object?> index) {
  final out = <RtFile>[];
  void add(String prefix, Object? files, {bool theme = false}) {
    if (files == null) return;
    if (files is! Map) throw const FormatException('files is not a map');
    for (final MapEntry(:key, :value) in files.entries) {
      final rel = key;
      if (rel is! String || !_relOk(rel)) throw FormatException('bad path $rel');
      if (value is! Map) throw FormatException('bad entry $rel');
      final sha = value['sha256'], bytes = value['bytes'];
      if (sha is! String || !_shaRe.hasMatch(sha)) throw FormatException('bad sha256 for $rel');
      if (bytes is! int || bytes < 0) throw FormatException('bad size for $rel');
      final dot = rel.lastIndexOf('.');
      final ext = dot < 0 ? '' : rel.substring(dot + 1).toLowerCase();
      if (!rtExtensions.contains(ext)) throw FormatException('unknown kind $rel');
      out.add(RtFile(route: '$prefix/$rel', sha256: sha, ext: ext, bytes: bytes, theme: theme));
    }
  }

  void pack(Object? p) {
    if (p == null) return;
    if (p is! Map) throw const FormatException('pack is not a map');
    final device = p['device'];
    if (device is! String || !_partOk(device)) throw FormatException('bad device $device');
    add('packs/$device', p['files']);
  }

  pack(index['recruit']);
  final packs = index['packs'];
  if (packs is List) packs.forEach(pack);
  final theme = index['theme'];
  if (theme is Map) add('theme', theme['files'], theme: true);
  return out;
}

bool _partOk(String s) => s.isNotEmpty && s != '.' && s != '..' && !s.contains('/') && !s.contains(r'\');

bool _relOk(String rel) => rel.split('/').every(_partOk);

/// `routes.json` for [index]: the page's path → `files/<sha256>.<ext>`.
Map<String, String> charTableRoutes(Map<String, Object?> index) => {for (final f in rtFiles(index)) f.route: 'files/${f.name}'};

/// `page-index.json` for [index]: its recruit and packs without their `files`.
Map<String, Object?> charTablePageIndex(Map<String, Object?> index) {
  Object? bare(Object? p) => p is Map ? {for (final e in p.entries) if (e.key != 'files') e.key: e.value} : p;
  return {
    'recruit': bare(index['recruit']),
    'packs': [for (final p in (index['packs'] as List?) ?? const []) bare(p)],
  };
}

class CharTableCache {
  CharTableCache(this.root, {this.noBackup});

  /// `Application Support/rapp/char-table` on the phone; made at the first write.
  final Directory root;

  /// Marks a folder as not to be backed up (`isExcludedFromBackup`); called with [root] once it is there.
  final Future<void> Function(String path)? noBackup;

  /// How many indexes `kept.json` remembers.
  static const _remember = 8;

  bool _made = false;

  Directory get _files => Directory('${root.path}/files');

  /// The `index.json` now in use; null before the first one, or when it cannot be read.
  Future<Map<String, Object?>?> index() async {
    try {
      final m = jsonDecode(await File('${root.path}/index.json').readAsString());
      return m is Map ? m.cast<String, Object?>() : null;
    } catch (_) {
      return null;
    }
  }

  /// The computer the export in use came from (`from.json`); null before the first one, or when it cannot be read.
  Future<String?> from() async {
    try {
      final m = jsonDecode(await File('${root.path}/from.json').readAsString());
      final d = m is Map ? m['device'] : null;
      return d is String && d.isNotEmpty ? d : null;
    } catch (_) {
      return null;
    }
  }

  /// Whether `files/<file>` is here.
  Future<bool> has(String file) => File('${_files.path}/$file').exists();

  /// Keeps [bytes] as `files/<file>`, already checked.
  Future<void> put(String file, Uint8List bytes) async {
    await _make();
    await _swap(File('${_files.path}/$file'), bytes);
  }

  /// Puts [index] in use, every file it names already [put]: the routes and the page's index first, `index.json` last.
  Future<void> commit(Map<String, Object?> index, {required String from, required DateTime at}) async {
    await _make();
    final routes = charTableRoutes(index);
    final kept = await _kept();
    kept.insert(0, {...routes.values.map((v) => v.substring('files/'.length))}.toList()..sort());
    await _json('routes.json', routes);
    await _json('page-index.json', charTablePageIndex(index));
    await _json('kept.json', kept.take(_remember).toList());
    await _json('index.json', index);
    await _json('from.json', {'device': from, 'at': at.toUtc().toIso8601String()});
  }

  /// Once `files/` holds more than [maxBytes], drops every file the last [keep] indexes do not name.
  Future<void> prune({int keep = 2, int maxBytes = 300 << 20}) async {
    if (!await _files.exists()) return;
    final all = <File, int>{};
    await for (final e in _files.list()) {
      if (e is File) all[e] = await e.length();
    }
    if (all.values.fold(0, (a, b) => a + b) <= maxBytes) return;
    final used = {for (final names in (await _kept()).take(keep)) ...names};
    for (final f in all.keys) {
      if (used.contains(f.uri.pathSegments.last)) continue;
      try {
        await f.delete();
      } on FileSystemException {
        // Gone already, or busy: the next prune tries again.
      }
    }
  }

  Future<List<List<String>>> _kept() async {
    try {
      final l = jsonDecode(await File('${root.path}/kept.json').readAsString());
      if (l is List) return [for (final names in l) if (names is List) names.whereType<String>().toList()];
    } catch (_) {
      // None yet, or unreadable: nothing remembered.
    }
    return [];
  }

  Future<void> _make() async {
    if (_made) return;
    await _files.create(recursive: true);
    _made = true;
    try {
      await noBackup?.call(root.path);
    } catch (_) {
      // Still works; it may only end up in a backup.
    }
  }

  Future<void> _json(String name, Object? value) => _swap(File('${root.path}/$name'), utf8.encode(jsonEncode(value)));

  /// Writes [bytes] next to [to] and renames it over: a reader sees the old file or the new one, never half.
  static Future<void> _swap(File to, List<int> bytes) async {
    final tmp = File('${to.path}.part');
    await tmp.writeAsBytes(bytes, flush: true);
    await tmp.rename(to.path);
  }
}
