// 项目和常用 as a synced document (sync spec §7.3): one keyed item per project (`p:<id>`) and per favourite
// (`f:<device>/<bundle>`), and one per device tagged with 自由区 (`z:<device>`). Kept on this device in `devices/<id>/workspace.json` (`{"at", "doc"}`); the old
// `shared/workspace.json` is still written (version 1) for older versions and read once to migrate.
import 'dart:convert';
import 'dart:io';
import 'dart:math';

import '../ui/workspace_store.dart';
import 'doc_sync.dart';
import 'keyed_doc.dart';

const syncedWorkspaceFile = 'workspace.json';

Map<String, Object?> _projectJson(Project p) => (Workspace(projects: [p]).toJson()['projects'] as List).first as Map<String, Object?>;
Map<String, Object?> _favJson(AppRef f) => (Workspace(favorites: [f]).toJson()['favorites'] as List).first as Map<String, Object?>;

List<MapEntry<String, Object?>> workspaceItems(Workspace w) => [
      for (final p in w.projects) MapEntry('p:${p.id}', _projectJson(p)),
      for (final f in w.favorites) MapEntry('f:${f.key}', _favJson(f)),
      for (final d in w.freeZoneDevices) MapEntry('z:$d', {'device': d}),
    ];

/// The workspace in [d], items that do not read skipped.
Workspace workspaceOf(KeyedDoc d) {
  final projects = <Object?>[], favorites = <Object?>[];
  final free = <String>{};
  for (final k in d.keys) {
    final v = d.items[k]!.v;
    if (k.startsWith('p:')) projects.add(v);
    if (k.startsWith('f:')) favorites.add(v);
    if (k.startsWith('z:') && v is Map && v['device'] is String && (v['device'] as String).isNotEmpty) {
      free.add(v['device'] as String);
    }
  }
  final w = Workspace(freeZoneDevices: free.toList());
  for (final p in projects) {
    try {
      w.projects.addAll(Workspace.fromJson({'version': workspaceVersion, 'projects': [p]}).projects);
    } catch (_) {}
  }
  for (final f in favorites) {
    try {
      w.favorites.addAll(Workspace.fromJson({'version': workspaceVersion, 'favorites': [f]}).favorites);
    } catch (_) {}
  }
  return w;
}

/// First join (§7.3): a project here whose name a project there already has, under another id, becomes that one:
/// members joined, this id noted in [KeyedDoc.alias]. Returns [mine] changed in place.
KeyedDoc foldSameNames(KeyedDoc mine, KeyedDoc theirs) {
  final byName = <String, String>{};
  for (final e in theirs.items.entries) {
    final v = e.value.v;
    if (e.key.startsWith('p:') && v is Map && v['name'] is String && (v['name'] as String).isNotEmpty) {
      byName.putIfAbsent(v['name'] as String, () => e.key);
    }
  }
  for (final k in mine.items.keys.toList()) {
    final v = mine.items[k]!.v;
    if (!k.startsWith('p:') || theirs.items.containsKey(k) || v is! Map) continue;
    final twin = byName[v['name']];
    if (twin == null) continue;
    final t = theirs.items[twin]!;
    final tv = <String, Object?>{...v.cast<String, Object?>(), ...(t.v as Map).cast<String, Object?>()};
    final members = [...(tv['members'] as List? ?? const [])];
    String keyOf(Object? m) => m is Map ? '${m['device']}/${m['bundle']}' : '';
    final have = {for (final m in members) keyOf(m)};
    for (final m in (v['members'] as List? ?? const [])) {
      if (have.add(keyOf(m))) members.add(m);
    }
    tv['members'] = members;
    tv['pinned'] = tv['pinned'] == true || v['pinned'] == true;
    final devices = <Object?>{...(tv['devices'] as List? ?? const []), ...(v['devices'] as List? ?? const [])};
    if (devices.isNotEmpty) tv['devices'] = devices.toList();
    mine.items.remove(k);
    mine.items[twin] = KeyedItem(max(t.at, mine.items[twin]?.at ?? 0) + 1, tv);
    mine.order = [for (final o in mine.order) o == k ? twin : o];
    mine.alias[k.substring(2)] = twin.substring(2);
  }
  return mine;
}

class WorkspaceDoc extends SyncedDoc {
  /// [deviceDir] null: no device id yet, nothing written there. [onAdopt]: the workspace taken from the service (and
  /// the aliases it brought) for the app to show.
  WorkspaceDoc({required this.deviceDir, required this.sharedDir, this.onAdopt}) {
    _read();
  }

  String? Function() deviceDir;
  String Function() sharedDir;
  void Function(Workspace w, Map<String, String> alias)? onAdopt;

  KeyedDoc book = KeyedDoc();
  int _at = 0;

  /// Why the files could not be written (last try), or null.
  Object? saveError;

  /// Not readable at load (the hint the app shows), or null.
  String? problem;

  late Workspace workspace;

  @override
  String get name => 'workspace';
  @override
  String get label => '项目和常用';
  @override
  int get at => _at;
  @override
  Object? get data => book.toJson();

  void _read() {
    final dir = deviceDir();
    if (dir != null) {
      try {
        final j = jsonDecode(File('$dir/$syncedWorkspaceFile').readAsStringSync());
        final d = j is Map ? KeyedDoc.fromJson(j['doc']) : null;
        if (d != null) {
          book = d;
          _at = j['at'] is int ? j['at'] as int : d.at;
          workspace = workspaceOf(book);
          return;
        }
      } catch (_) {}
    }
    // Migrate: the shared one, every item at 0 (never changed here).
    final loaded = loadWorkspace(sharedDir());
    problem = loaded.problem;
    workspace = loaded.workspace;
    book = KeyedDoc();
    for (final e in workspaceItems(workspace)) {
      book.items[e.key] = KeyedItem(0, e.value);
      book.order.add(e.key);
    }
    _at = 0;
  }

  /// After a relocate: read again.
  void reload() => _read();

  /// The app changed [w] (and saved it): note what changed and send it.
  void saved(Workspace w) {
    workspace = w;
    final now = stamp?.call() ?? DateTime.now().millisecondsSinceEpoch;
    if (!book.stamp(workspaceItems(w), now)) {
      _write(shared: true);
      return;
    }
    _at = now;
    _write(shared: true);
    onChange?.call();
  }

  void _write({required bool shared}) {
    saveError = null;
    final dir = deviceDir();
    try {
      if (dir != null) {
        Directory(dir).createSync(recursive: true);
        final tmp = File('$dir/$syncedWorkspaceFile.tmp');
        tmp.writeAsStringSync(jsonEncode({'at': _at, 'doc': book.toJson()}));
        tmp.renameSync('$dir/$syncedWorkspaceFile');
      }
      if (shared) saveWorkspace(sharedDir(), workspace);
    } catch (e) {
      saveError = e;
    }
  }

  @override
  void adopt(int at, Object? data) {
    final d = KeyedDoc.fromJson(data);
    if (d == null) return;
    final newAlias = {for (final e in d.alias.entries) if (book.alias[e.key] != e.value) e.key: e.value};
    book = d;
    _at = at;
    workspace = workspaceOf(book);
    _write(shared: true);
    onAdopt?.call(workspace, newAlias);
  }

  @override
  Object? merge(Object? mine, Object? theirs, {required bool first}) {
    final a = KeyedDoc.fromJson(mine) ?? KeyedDoc(), b = KeyedDoc.fromJson(theirs) ?? KeyedDoc();
    return mergeKeyed(first ? foldSameNames(a, b) : a, b).toJson();
  }

  @override
  bool readable(Object? data) => KeyedDoc.fromJson(data) != null;
}
