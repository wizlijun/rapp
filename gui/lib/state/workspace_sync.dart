// 项目和常用 as a synced document (sync spec §7.3): one keyed item per project (`p:<id>`) and per favourite
// (`f:<device>/<bundle>`), and one per device tagged with 自由区 (`z:<device>`), one per session in 「所有项目」 (`e:<device>/<bundle>`) and one per device in it (`a:<device>`), and one per terminal a person placed
// that the rule of auto_project.dart leaves alone (`u:<device>/<bundle>`). Kept in `shared/projects.json`
// (`{"at", "by": <the device that wrote it>, "doc"}`). Versions up to 0.15.147 called it `workspace`, in two files that are
// now only read (projects spec 2026-12-08 §4.2).
import 'dart:convert';
import 'dart:io';
import 'dart:math';

import '../l10n/root/root_now.dart';
import '../ui/workspace_store.dart';
import 'doc_sync.dart';
import 'keyed_doc.dart';
import 'state_link.dart';

const projectsFile = 'projects.json';

Map<String, Object?> _projectJson(Project p) => (Workspace(projects: [p]).toJson()['projects'] as List).first as Map<String, Object?>;
Map<String, Object?> _favJson(AppRef f) => (Workspace(favorites: [f]).toJson()['favorites'] as List).first as Map<String, Object?>;

List<MapEntry<String, Object?>> workspaceItems(Workspace w) => [
      for (final p in w.projects) MapEntry('p:${p.id}', _projectJson(p)),
      for (final f in w.favorites) MapEntry('f:${f.key}', _favJson(f)),
      for (final d in w.freeZoneDevices) MapEntry('z:$d', {'device': d}),
      for (final a in w.everywhere) MapEntry('e:${a.key}', _favJson(a)),
      for (final d in w.everywhereDevices) MapEntry('a:$d', {'device': d}),
      for (final a in w.byHand) MapEntry('u:${a.key}', _favJson(a)),
    ];

/// The workspace in [d], items that do not read skipped.
Workspace workspaceOf(KeyedDoc d) {
  final projects = <Object?>[], favorites = <Object?>[], everywhere = <Object?>[], byHand = <Object?>[];
  final free = <String>{}, allDevices = <String>{};
  for (final k in d.keys) {
    final v = d.items[k]!.v;
    if (k.startsWith('p:')) projects.add(v);
    if (k.startsWith('f:')) favorites.add(v);
    if (k.startsWith('e:')) everywhere.add(v);
    if (k.startsWith('u:')) byHand.add(v);
    if (k.startsWith('a:') && v is Map && v['device'] is String && (v['device'] as String).isNotEmpty) {
      allDevices.add(v['device'] as String);
    }
    if (k.startsWith('z:') && v is Map && v['device'] is String && (v['device'] as String).isNotEmpty) {
      free.add(v['device'] as String);
    }
  }
  final w = Workspace(freeZoneDevices: free.toList(), everywhereDevices: allDevices.toList());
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
  for (final e in everywhere) {
    try {
      w.everywhere.addAll(Workspace.fromJson({'version': workspaceVersion, 'favorites': [e]}).favorites);
    } catch (_) {}
  }
  for (final e in byHand) {
    try {
      w.byHand.addAll(Workspace.fromJson({'version': workspaceVersion, 'favorites': [e]}).favorites);
    } catch (_) {}
  }
  return w;
}

/// Project [into] with what [from] has more: members, devices, the pin, fields of other versions.
Map<String, Object?> _joined(Map into, Map from) {
  String keyOf(Object? m) => m is Map ? '${m['device']}/${m['bundle']}' : '';
  final members = [...(into['members'] as List? ?? const [])];
  final have = {for (final m in members) keyOf(m)};
  for (final m in (from['members'] as List? ?? const [])) {
    if (have.add(keyOf(m))) members.add(m);
  }
  final devices = <Object?>{...(into['devices'] as List? ?? const []), ...(from['devices'] as List? ?? const [])};
  return {
    ...from.cast<String, Object?>(),
    ...into.cast<String, Object?>(),
    'members': members,
    'pinned': into['pinned'] == true || from['pinned'] == true,
    if (devices.isNotEmpty) 'devices': devices.toList(),
  };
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
    final there = theirs.items[twin]!, here = mine.items[twin];
    // One of the two is deleted on the other side: nothing to fold.
    if ((theirs.gone[k] ?? -1) >= mine.items[k]!.at || (mine.gone[twin] ?? -1) >= there.at) continue;
    final t = here != null && here.at > there.at ? here : there;
    if (t.v is! Map || (t.v as Map)['name'] != v['name']) continue; // renamed here since
    mine.items.remove(k);
    mine.items[twin] = KeyedItem(max(there.at, here?.at ?? 0) + 1, _joined(t.v as Map, v));
    mine.order = {for (final o in mine.order) o == k ? twin : o}.toList();
    mine.alias[k.substring(2)] = twin.substring(2);
  }
  return mine;
}

/// [mergeKeyed], and a project folded into another one ([KeyedDoc.alias]) that comes back with a copy from before the
/// fold is folded again: folding leaves no tombstone. Only under the same name; a renamed one is somebody's own by now
/// and stays, as does one that a side knowing of the fold still has.
KeyedDoc mergeWorkspaces(KeyedDoc a, KeyedDoc b) {
  final d = mergeKeyed(a, b);
  bool kept(String id) => [a, b].any((s) => s.alias.containsKey(id) && s.items.containsKey('p:$id'));
  for (var again = true; again;) {
    again = false;
    for (final id in d.alias.keys) {
      final k = d.items['p:$id'];
      if (k == null || kept(id)) continue;
      var to = d.alias[id]!;
      final seen = {id};
      while (!d.items.containsKey('p:$to') && d.alias.containsKey(to) && seen.add(to)) {
        to = d.alias[to]!;
      }
      final t = d.items['p:$to'];
      if (to == id) continue; // a circle
      if (t == null) {
        if ((d.gone['p:$to'] ?? -1) < k.at) continue;
      } else {
        final kv = k.v, tv = t.v;
        if (d.alias.containsKey(to) && !kept(to)) continue; // itself one to fold first
        if (kv is! Map || tv is! Map || kv['name'] != tv['name']) continue;
        final v = _joined(tv, kv);
        if (canonJson(v) != canonJson(tv)) d.items['p:$to'] = KeyedItem(max(k.at, t.at) + 1, v);
      }
      d.items.remove('p:$id');
      d.order.remove('p:$id');
      again = true;
    }
  }
  return d;
}

class WorkspaceDoc extends SyncedDoc {
  /// [deviceDir]: where the version before kept its copy (null: no device id yet). [device]: this device's id.
  /// [onAdopt]: the workspace taken from the service (and the aliases it brought) for the app to show.
  WorkspaceDoc({required this.deviceDir, required this.sharedDir, this.device, this.onAdopt}) {
    _read();
  }

  String? Function() deviceDir;
  String Function() sharedDir;
  String? Function()? device;
  void Function(Workspace w, Map<String, String> alias)? onAdopt;

  KeyedDoc book = KeyedDoc();
  int _at = 0;

  /// Why the file could not be written (last try), or null.
  Object? saveError;

  /// Not readable at load (the hint the app shows), or null.
  String? problem;

  late Workspace workspace;

  @override
  String get name => 'projects';
  @override
  String get before => 'workspace';
  @override
  String wire(StateLink link) => link.prefsProjects ? name : 'workspace';
  @override
  String get label => rootNow.workspaceSyncLabel;
  @override
  int get at => _at;
  @override
  Object? get data => book.toJson();

  static ({int at, KeyedDoc doc, Object? by})? _parse(String text) {
    final j = jsonDecode(text);
    final d = j is Map ? KeyedDoc.fromJson(j['doc']) : null;
    return d == null ? null : (at: j['at'] is int ? j['at'] as int : d.at, doc: d, by: j['by']);
  }

  /// This version's file. Null when there is none, or (with [problem] set and the file moved to `.bad`) it does not read.
  ({int at, KeyedDoc doc, Object? by})? _readNow() {
    final f = File('${sharedDir()}/$projectsFile');
    try {
      if (!f.existsSync()) return null;
      final r = _parse(f.readAsStringSync());
      if (r != null) return r;
    } catch (_) {}
    problem = loadProblem;
    try {
      f.renameSync('${f.path}.bad');
    } catch (_) {}
    return null;
  }

  /// The keyed copy the versions before kept. Never written or moved.
  ({int at, KeyedDoc doc, Object? by})? _readBefore() {
    final dir = deviceDir();
    if (dir == null) return null;
    try {
      return _parse(File('$dir/$workspaceFile').readAsStringSync());
    } catch (_) {
      return null;
    }
  }

  void _read() {
    problem = null;
    final now = _readNow(), before = _readBefore();
    if (now != null) {
      book = now.doc;
      _at = now.at;
      final me = device?.call();
      rejoin = now.by is String && me != null && now.by != me;
      // Only a later one: an older one may still have a project since merged into another, which has no tombstone.
      if (before != null && before.at > now.at) {
        book = mergeWorkspaces(book, before.doc);
        _at = max(DateTime.now().millisecondsSinceEpoch, before.at + 1);
        rejoin = true;
        _write();
      }
      workspace = workspaceOf(book);
      return;
    }
    rejoin = true;
    if (before != null) {
      if (problem != null) problem = loadOldProblem;
      book = before.doc;
      _at = before.at;
      workspace = workspaceOf(book);
      _write();
      return;
    }
    // Version 1: every item at 0 (never changed here).
    final loaded = loadWorkspace(sharedDir());
    workspace = loaded.workspace;
    book = KeyedDoc();
    for (final e in workspaceItems(workspace)) {
      book.items[e.key] = KeyedItem(0, e.value);
      book.order.add(e.key);
    }
    _at = 0;
    problem = loaded.problem ?? (problem != null && book.items.isNotEmpty ? loadOldProblem : problem);
    if (book.items.isNotEmpty) _write();
  }

  /// After a relocate: read again. What was synced was another root's copy.
  void reload() {
    _read();
    rejoin = true;
  }

  /// The app changed [w]: note what changed, save it and send it.
  void saved(Workspace w) {
    workspace = w;
    final now = stamp?.call() ?? DateTime.now().millisecondsSinceEpoch;
    final changed = book.stamp(workspaceItems(w), now);
    if (changed) _at = now;
    _write();
    if (changed) onChange?.call();
  }

  /// Through a temp file and a rename, so a failed write leaves the old file whole.
  void _write() {
    saveError = null;
    final path = '${sharedDir()}/$projectsFile', by = device?.call();
    final tmp = File('$path.tmp');
    try {
      Directory(sharedDir()).createSync(recursive: true);
      final text = const JsonEncoder.withIndent('  ').convert({'at': _at, 'by': ?by, 'doc': book.toJson()});
      tmp.writeAsStringSync(text, flush: true);
      tmp.renameSync(path);
    } catch (e) {
      saveError = e;
      try {
        if (tmp.existsSync()) tmp.deleteSync();
      } catch (_) {}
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
    _write();
    onAdopt?.call(workspace, newAlias);
  }

  @override
  Object? merge(Object? mine, Object? theirs, {required bool first}) {
    final a = KeyedDoc.fromJson(mine) ?? KeyedDoc(), b = KeyedDoc.fromJson(theirs) ?? KeyedDoc();
    return mergeWorkspaces(first ? foldSameNames(a, b) : a, b).toJson();
  }

  @override
  bool readable(Object? data) => KeyedDoc.fromJson(data) != null;
}
