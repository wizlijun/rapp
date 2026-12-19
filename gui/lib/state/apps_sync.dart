// 我的 app 配置 as a synced document (sync spec §5 `apps`): one keyed item per profile (`a:<first id>`, `#2`… for
// a second one with the same first id). `shared/apps.json` stays the file the app reads and writes; the keyed copy
// with each item's time is `devices/<id>/apps.json` (`{"at", "doc"}`). A difference between the two at start (an
// older version wrote apps.json) counts as a change made here.
import 'dart:convert';
import 'dart:io';

import '../embed/app_profile.dart';
import '../l10n/root/root_now.dart';
import '../ui/app_profile_store.dart';
import 'doc_sync.dart';
import 'keyed_doc.dart';

const syncedAppsFile = 'apps.json';

List<MapEntry<String, Object?>> appItems(List<AppProfile> mine) {
  final seen = <String, int>{};
  return [
    for (final p in mine)
      () {
        final id = p.ids.isEmpty ? '' : p.ids.first;
        final n = (seen[id] = (seen[id] ?? 0) + 1);
        return MapEntry('a:$id${n == 1 ? '' : '#$n'}', p.toJson() as Object?);
      }(),
  ];
}

class AppsDoc extends SyncedDoc {
  AppsDoc({required this.store, required this.deviceDir}) {
    _read();
  }

  AppProfileStore Function() store;
  String? Function() deviceDir;

  KeyedDoc book = KeyedDoc();
  int _at = 0;

  @override
  String get name => 'apps';
  @override
  String get label => rootNow.appsSyncLabel;
  @override
  int get at => _at;
  @override
  Object? get data => book.toJson();

  void _read() {
    final dir = deviceDir();
    var fresh = true;
    if (dir != null) {
      try {
        final j = jsonDecode(File('$dir/$syncedAppsFile').readAsStringSync());
        final d = j is Map ? KeyedDoc.fromJson(j['doc']) : null;
        if (d != null) {
          book = d;
          _at = j['at'] is int ? j['at'] as int : d.at;
          fresh = false;
        }
      } catch (_) {}
    }
    final items = appItems(store().mine);
    if (fresh) {
      book = KeyedDoc();
      for (final e in items) {
        book.items[e.key] = KeyedItem(0, e.value);
        book.order.add(e.key);
      }
      _at = 0; // written with the first change or the first sync, not at start
    } else {
      final now = DateTime.now().millisecondsSinceEpoch;
      if (book.stamp(items, now)) {
        _at = now;
        _write();
      }
    }
  }

  /// After a relocate: read again.
  void reload() => _read();

  /// The store changed here.
  void saved() {
    final now = stamp?.call() ?? DateTime.now().millisecondsSinceEpoch;
    if (!book.stamp(appItems(store().mine), now)) return;
    _at = now;
    _write();
    onChange?.call();
  }

  void _write() {
    final dir = deviceDir();
    if (dir == null) return;
    try {
      Directory(dir).createSync(recursive: true);
      final tmp = File('$dir/$syncedAppsFile.tmp');
      tmp.writeAsStringSync(jsonEncode({'at': _at, 'doc': book.toJson()}));
      tmp.renameSync('$dir/$syncedAppsFile');
    } catch (_) {}
  }

  @override
  void adopt(int at, Object? data) {
    final d = KeyedDoc.fromJson(data);
    if (d == null) return;
    book = d;
    _at = at;
    _write();
    store().replaceMine([
      for (final k in d.keys)
        ?AppProfile.fromJson(d.items[k]!.v),
    ]);
  }

  @override
  Object? merge(Object? mine, Object? theirs, {required bool first}) =>
      mergeKeyed(KeyedDoc.fromJson(mine) ?? KeyedDoc(), KeyedDoc.fromJson(theirs) ?? KeyedDoc()).toJson();

  @override
  bool readable(Object? data) => KeyedDoc.fromJson(data) != null;
}
