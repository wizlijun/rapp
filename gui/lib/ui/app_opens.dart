// How often each app was opened from rApp on each device, and when last (选应用 6a,
// plan 2026-12-04-rapp-pick-apps). Kept per console in `app-opens.json` beside gui.json; not synced.
import 'dart:convert';
import 'dart:io';

/// The most apps kept per device; the longest unused goes first.
const appOpensMax = 50;

/// One app's record on one device. [last] is milliseconds since the epoch.
class OpenedApp {
  const OpenedApp(this.app, this.name, this.count, this.last);
  final String app;
  final String name;
  final int count;
  final int last;
}

class AppOpens {
  /// [dir] is asked on every read and write: null (no device id yet) keeps the records in memory only.
  AppOpens({required this.dir});

  final String? Function() dir;
  String? _readFrom;
  var _loaded = false;
  Map<String, Map<String, OpenedApp>> _by = {};

  static const file = 'app-opens.json';

  /// Reads the file when the folder is new to this store (first use, a moved data root, the device id arriving);
  /// a folder without the file keeps what is in memory.
  void _load() {
    final d = dir();
    if (_loaded && d == _readFrom) return;
    _loaded = true;
    _readFrom = d;
    if (d == null) return;
    final f = File('$d/$file');
    if (!f.existsSync()) return;
    _by = _parse(f);
  }

  static Map<String, Map<String, OpenedApp>> _parse(File f) {
    try {
      final j = jsonDecode(f.readAsStringSync());
      if (j is! Map) return {};
      final out = <String, Map<String, OpenedApp>>{};
      for (final d in j.entries) {
        if (d.key is! String || d.value is! Map) continue;
        final apps = <String, OpenedApp>{};
        for (final a in (d.value as Map).entries) {
          final v = a.value;
          if (a.key is! String || (a.key as String).isEmpty || v is! Map) continue;
          final name = v['name'], count = v['count'], last = v['last'];
          if (name is! String || count is! int || count < 1 || last is! int) continue;
          apps[a.key as String] = OpenedApp(a.key as String, name, count, last);
        }
        if (apps.isNotEmpty) out[d.key as String] = apps;
      }
      return out;
    } catch (_) {
      return {};
    }
  }

  /// Throws [FileSystemException]; nothing is written without a folder.
  void _save() {
    final d = dir();
    if (d == null) return;
    Directory(d).createSync(recursive: true);
    File('$d/$file').writeAsStringSync(jsonEncode({
      for (final e in _by.entries)
        e.key: {
          for (final a in e.value.values) a.app: {'name': a.name, 'count': a.count, 'last': a.last},
        },
    }));
  }

  /// [device]'s apps, the most opened first, a tie going to the latest.
  List<OpenedApp> of(String device) {
    _load();
    return (_by[device]?.values.toList() ?? <OpenedApp>[])
      ..sort((a, b) => a.count != b.count ? b.count.compareTo(a.count) : b.last.compareTo(a.last));
  }

  OpenedApp? find(String device, String app) {
    _load();
    return _by[device]?[app];
  }

  /// One more open of [app] on [device] at [at]. [name] replaces the kept one unless it is only the id.
  void note(String device, String app, String name, DateTime at) {
    _load();
    final apps = _by.putIfAbsent(device, () => {});
    final old = apps[app];
    final keep = name.isEmpty || name == app ? (old?.name ?? name) : name;
    apps[app] = OpenedApp(app, keep, (old?.count ?? 0) + 1, at.millisecondsSinceEpoch);
    if (apps.length > appOpensMax) {
      final oldest = apps.values.reduce((a, b) => a.last <= b.last ? a : b);
      apps.remove(oldest.app);
    }
    _save();
  }

  /// Drops everything kept for [device] (it was removed).
  void forget(String device) {
    _load();
    if (_by.remove(device) != null) _save();
  }
}
