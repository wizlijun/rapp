// Favourites and projects as the app holds them (saved by state/workspace_sync.dart), and reading the version 1 file
// (`shared/workspace.json`) of versions before. Pure Dart.
import 'dart:convert';
import 'dart:io';
import 'dart:math';

import '../l10n/ui_m/ui_m_words.dart';

const workspaceVersion = 1;

/// The most sessions [Workspace.byHand] keeps; the oldest go first.
const byHandMax = 200;
const workspaceFile = 'workspace.json';
String get loadProblem => uiMNow.wsLoadProblem;
String get loadOldProblem => uiMNow.wsLoadOldProblem;

/// The name a project member's terminal was saved with, before versions saved an empty one, when it was gone before
/// its row came. A stored marker, not a word: it is read as empty and never translated (i18n spec §1.4 D7).
const legacyEndedTermName = '已结束';

/// An app on a device, with the display name it had when it was saved.
class AppRef {
  const AppRef(this.device, this.bundle, this.name);
  final String device, bundle, name;
  String get key => '$device/$bundle';
}

class Member {
  Member(this.app, [this.task = '', this.free = false]);
  final AppRef app;
  String task;

  /// Its session is wanted in 自由区 too, beside its projects (written on every member of the session alike).
  bool free;
  String get key => app.key;
}

class Project {
  Project(this.id, this.name,
      [List<Member>? members, this.pinned = false, List<String>? devices, Map<String, Object?>? extra, this.minTier])
      : members = members ?? [],
        devices = devices ?? [],
        extra = extra ?? const {};
  final String id;
  String name;
  final List<Member> members;
  bool pinned;

  /// The devices (9-digit ids) tagged with this project: their columns stay on its 全景 even with none of its
  /// sessions (project-devices spec). Order means nothing.
  final List<String> devices;

  /// 至少用哪一档 (`min_tier`, model tier spec §6): `top`, `strong`, `mid` or `light`; null: 不限. A word a later version
  /// may add is kept as it came.
  String? minTier;

  /// The fields this version does not know, kept as they came (projects spec §4.2).
  final Map<String, Object?> extra;
  static const _known = {'id', 'name', 'pinned', 'devices', 'members', 'min_tier'};
}

/// Folds `\r` and `\n` into spaces and trims.
String oneLine(String s) => s.replaceAll('\r', ' ').replaceAll('\n', ' ').trim();

String _str(Object? v, {bool required = false}) {
  if (v is! String || (required && v.isEmpty)) throw const FormatException('bad field');
  return v;
}

AppRef _appRef(Object? j) {
  if (j is! Map) throw const FormatException('bad entry');
  final device = _str(j['device'], required: true);
  final bundle = _str(j['bundle'], required: true);
  final name = j.containsKey('name') ? oneLine(_str(j['name'])) : bundle;
  return AppRef(device, bundle, name);
}

bool _bool(Object? v) {
  if (v is! bool) throw const FormatException('bad field');
  return v;
}

List<Object?> _list(Object? v) {
  if (v == null) return const [];
  if (v is! List) throw const FormatException('not a list');
  return v;
}

class Workspace {
  Workspace(
      {List<AppRef>? favorites,
      List<Project>? projects,
      List<String>? freeZoneDevices,
      List<AppRef>? everywhere,
      List<String>? everywhereDevices,
      List<AppRef>? byHand})
      : favorites = favorites ?? [],
        everywhere = everywhere ?? [],
        byHand = byHand ?? [],
        everywhereDevices = everywhereDevices ?? [],
        projects = projects ?? [],
        freeZoneDevices = freeZoneDevices ?? [];
  final List<AppRef> favorites;
  final List<Project> projects;

  /// The devices (9-digit ids) tagged with 自由区: their columns stay on its 全景 even with none of its sessions
  /// (project-devices spec). Order means nothing.
  final List<String> freeZoneDevices;

  /// The sessions in 「所有项目」: in every project's scope. Synced as `e:` items, not in [toJson].
  final List<AppRef> everywhere;

  /// The devices in 「所有项目」: their columns stay on every scope's 全景. Synced as `a:` items, not in [toJson].
  final List<String> everywhereDevices;

  /// The terminals a program opened that a person has placed since (ticked or unticked a project, 自由区 or 「所有项目」):
  /// the rule that places such terminals leaves them alone (SF-261217-04, auto_project.dart). Oldest first, at most
  /// [byHandMax]. Synced as `u:` items, not in [toJson].
  final List<AppRef> byHand;

  Map<String, Object?> toJson() => {
        'version': workspaceVersion,
        'favorites': [
          for (final f in favorites) {'device': f.device, 'bundle': f.bundle, 'name': f.name},
        ],
        'projects': [
          for (final p in projects)
            {
              'id': p.id,
              'name': p.name,
              'pinned': p.pinned,
              if (p.devices.isNotEmpty) 'devices': [...p.devices],
              'min_tier': ?p.minTier,
              'members': [
                for (final m in p.members)
                  {
                    'device': m.app.device,
                    'bundle': m.app.bundle,
                    'name': m.app.name,
                    'task': m.task,
                    if (m.free) 'freeZone': true,
                  },
              ],
              ...p.extra,
            },
        ],
        if (freeZoneDevices.isNotEmpty) 'freeZoneDevices': [...freeZoneDevices],
      };

  static Workspace fromJson(Object? json) {
    if (json is! Map || json['version'] != workspaceVersion) throw const FormatException('bad workspace');
    final favorites = <AppRef>[];
    final seenFav = <String>{};
    for (final f in _list(json['favorites'])) {
      final a = _appRef(f);
      if (seenFav.add(a.key)) favorites.add(a);
    }
    final projects = <Project>[];
    final seenIds = <String>{};
    for (final p in _list(json['projects'])) {
      if (p is! Map) throw const FormatException('bad project');
      final id = _str(p['id'], required: true);
      final name = p.containsKey('name') ? oneLine(_str(p['name'])) : '';
      final pinned = p.containsKey('pinned') ? _bool(p['pinned']) : false;
      final members = <Member>[];
      final seenKeys = <String>{};
      for (final m in _list(p['members'])) {
        final saved = _appRef(m);
        final a = saved.name == legacyEndedTermName ? AppRef(saved.device, saved.bundle, '') : saved;
        final task = (m as Map).containsKey('task') ? oneLine(_str(m['task'])) : '';
        final free = m.containsKey('freeZone') ? _bool(m['freeZone']) : false;
        if (seenKeys.add(a.key)) members.add(Member(a, task, free));
      }
      final devices = <String>[];
      if (p.containsKey('devices')) {
        for (final d in _list(p['devices'])) {
          final s = _str(d, required: true);
          if (!devices.contains(s)) devices.add(s);
        }
      }
      final extra = {for (final e in p.entries) if (!Project._known.contains(e.key)) e.key as String: e.value as Object?};
      final minTier = p['min_tier'];
      // Not a word: kept as it came, as a field this version does not know.
      if (minTier != null && minTier is! String) extra['min_tier'] = minTier;
      if (seenIds.add(id)) {
        projects.add(Project(id, name, members, pinned, devices, extra, minTier is String && minTier.isNotEmpty ? minTier : null));
      }
    }
    final freeZoneDevices = <String>[];
    for (final d in _list(json['freeZoneDevices'])) {
      final s = _str(d, required: true);
      if (!freeZoneDevices.contains(s)) freeZoneDevices.add(s);
    }
    return Workspace(favorites: favorites, projects: projects, freeZoneDevices: freeZoneDevices);
  }
}

/// Reads `dir/workspace.json`. Never throws: a missing file is empty; anything unreadable
/// starts empty, reports [loadProblem] and moves the file to `workspace.json.bad`.
({Workspace workspace, String? problem}) loadWorkspace(String dir) {
  final f = File('$dir/$workspaceFile');
  try {
    if (!f.existsSync()) return (workspace: Workspace(), problem: null);
  } catch (_) {
    return (workspace: Workspace(), problem: loadProblem);
  }
  try {
    return (workspace: Workspace.fromJson(jsonDecode(f.readAsStringSync())), problem: null);
  } catch (_) {
    try {
      f.renameSync('$dir/$workspaceFile.bad');
    } catch (_) {}
    return (workspace: Workspace(), problem: loadProblem);
  }
}

/// A random (version 4) UUID string.
String newProjectId([Random? rng]) {
  final r = rng ?? Random.secure();
  final b = List<int>.generate(16, (_) => r.nextInt(256));
  b[6] = (b[6] & 0x0f) | 0x40;
  b[8] = (b[8] & 0x3f) | 0x80;
  final h = b.map((x) => x.toRadixString(16).padLeft(2, '0')).join();
  return '${h.substring(0, 8)}-${h.substring(8, 12)}-${h.substring(12, 16)}-${h.substring(16, 20)}-${h.substring(20)}';
}
