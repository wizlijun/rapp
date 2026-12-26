// 需要你's 忽略 and 这类以后不提醒 (needs-ignore spec §4, §5) as a synced document: `i:<sit>` → `{rank}` for 忽略这一条,
// `m:<key>` → `{}` for 这类以后不提醒. Kept on this device in `devices/<id>/needs-quiet.json` (`{"at", "doc"}`). A
// 会话断开 or app 忽略 is about this app's own sessions: it stays in memory and is never written or sent.
import 'dart:convert';
import 'dart:io';

import '../l10n/root/root_now.dart';
import 'doc_sync.dart';
import 'keyed_doc.dart';

const needsQuietFile = 'needs-quiet.json';

/// How long a delete mark, or an 忽略 whose situation was never seen to end, is kept.
const needsQuietKeep = Duration(days: 30);

/// A situation of this app's own sessions (会话断开, app 在等你): its 忽略 is not kept or synced.
bool needSitLocal(String sit) => sit.startsWith('sess\n') || sit.startsWith('app\n');

class NeedsQuietDoc extends SyncedDoc {
  /// [deviceDir] null: no device id yet, nothing written. [onAdopt]: another device's 忽略 came in.
  NeedsQuietDoc({required this.deviceDir, this.onAdopt, DateTime Function()? clock}) : _clock = clock ?? DateTime.now {
    _read();
  }

  String? Function() deviceDir;
  void Function()? onAdopt;
  final DateTime Function() _clock;

  KeyedDoc book = KeyedDoc();
  int _at = 0;

  /// 忽略 of [needSitLocal] situations: situation to rank.
  final Map<String, int> _local = {};

  /// Why the file could not be written (last try), or null.
  Object? saveError;

  @override
  String get name => 'needs-quiet';
  @override
  String get label => rootNow.needsQuietLabel;
  @override
  int get at => _at;
  @override
  Object? get data => book.toJson();

  int _now() => stamp?.call() ?? _clock().millisecondsSinceEpoch;

  void _read() {
    book = KeyedDoc();
    _at = 0;
    final dir = deviceDir();
    if (dir == null) return;
    try {
      final j = jsonDecode(File('$dir/$needsQuietFile').readAsStringSync());
      final d = j is Map ? KeyedDoc.fromJson(j['doc']) : null;
      if (d == null) return;
      book = d;
      _at = j['at'] is int ? j['at'] as int : d.at;
    } catch (_) {}
  }

  /// After a relocate: read again.
  void reload() => _read();

  /// The rank [sit] was ignored at, or null when it is not ignored.
  int? ignoredRank(String sit) {
    final l = _local[sit];
    if (l != null) return l;
    final i = book.items['i:$sit'];
    if (i == null) return null;
    final v = i.v;
    return v is Map && v['rank'] is int ? v['rank'] as int : 0;
  }

  /// 这类以后不提醒 is on for [key].
  bool muted(String key) => book.items.containsKey('m:$key');

  /// Every key that has 这类以后不提醒.
  Iterable<String> get mutedKeys => [
        for (final k in book.items.keys)
          if (k.startsWith('m:')) k.substring(2),
      ];

  /// Every ignored situation.
  List<String> get ignoredSits => [
        ..._local.keys,
        for (final k in book.items.keys)
          if (k.startsWith('i:')) k.substring(2),
      ];

  /// 忽略这一条: [sit] stays out of 需要你 at [rank] and under.
  void ignore(String sit, int rank) {
    if (needSitLocal(sit)) {
      _local[sit] = rank;
      return;
    }
    _change(put: {'i:$sit': {'rank': rank}});
  }

  /// 这类以后不提醒 for [key].
  void mute(String key) => _change(put: {'m:$key': const <String, Object?>{}});

  /// 恢复: [sit]'s 忽略 and [key]'s 这类以后不提醒 both go.
  void restore(String sit, String key) {
    _local.remove(sit);
    _change(drop: ['i:$sit', 'm:$key']);
  }

  /// [sit] ended: its 忽略 goes. True when there was one.
  bool clear(String sit) {
    if (_local.remove(sit) != null) return true;
    return _change(drop: ['i:$sit']);
  }

  /// Drops 忽略 older than [needsQuietKeep] whose situation is not [present] (one never seen to end, as a device
  /// that left), and delete marks older than that.
  void gc(Set<String> present) {
    final line = _clock().subtract(needsQuietKeep).millisecondsSinceEpoch;
    final old = [
      for (final e in book.items.entries)
        if (e.key.startsWith('i:') && e.value.at < line && !present.contains(e.key.substring(2))) e.key,
    ];
    final marks = book.gone.length;
    book.gone.removeWhere((_, at) => at < line);
    if (old.isNotEmpty) {
      _change(drop: old);
    } else if (book.gone.length != marks) {
      _write();
    }
  }

  bool _change({Map<String, Object?> put = const {}, List<String> drop = const []}) {
    final gone = [for (final k in drop) if (book.items.containsKey(k)) k];
    if (put.isEmpty && gone.isEmpty) return false;
    final now = _now();
    for (final e in put.entries) {
      book.items[e.key] = KeyedItem(now, e.value);
      book.gone.remove(e.key);
    }
    for (final k in gone) {
      book.items.remove(k);
      book.gone[k] = now;
    }
    book.order = [];
    _at = now;
    _write();
    onChange?.call();
    return true;
  }

  void _write() {
    saveError = null;
    final dir = deviceDir();
    if (dir == null) return;
    try {
      Directory(dir).createSync(recursive: true);
      final tmp = File('$dir/$needsQuietFile.tmp');
      tmp.writeAsStringSync(jsonEncode({'at': _at, 'doc': book.toJson()}));
      tmp.renameSync('$dir/$needsQuietFile');
    } catch (e) {
      saveError = e;
    }
  }

  @override
  void adopt(int at, Object? data) {
    final d = KeyedDoc.fromJson(data);
    if (d == null) return;
    book = d..order = [];
    _at = at;
    _write();
    onAdopt?.call();
  }

  @override
  Object? merge(Object? mine, Object? theirs, {required bool first}) {
    final a = KeyedDoc.fromJson(mine) ?? KeyedDoc(), b = KeyedDoc.fromJson(theirs) ?? KeyedDoc();
    return (mergeKeyed(a, b)..order = []).toJson();
  }

  @override
  bool readable(Object? data) => KeyedDoc.fromJson(data) != null;
}
