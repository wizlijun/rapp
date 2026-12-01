// The names the center service keeps for devices (`services/center/api/devices.md`), cached in
// `local/device-names.json` so they show before the service answers. Names are never logged, only ids and statuses.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';

import 'state_link.dart';

class DeviceNames extends ChangeNotifier {
  /// [selfId] is this device's own id: its name is never taken from here ([name] says null). With [putSelf] (the
  /// phone) [selfName] is sent to the service after each [attach] and every 24 hours.
  DeviceNames({
    required this.localDir,
    required this.selfId,
    required this.putSelf,
    this.selfName,
    DateTime Function()? clock,
    this.every = const Duration(hours: 24),
  }) : _clock = clock ?? DateTime.now {
    _load();
  }

  final String localDir;

  /// Changes when this device takes a new id.
  String? selfId;
  final bool putSelf;
  final String Function()? selfName;
  final Duration every;
  final DateTime Function() _clock;

  String _store = '';
  Map<String, ({String name, int at})> _names = {};
  StateLink? _link;
  bool _attaching = false;
  int _gen = 0;
  Timer? _timer;
  List<Map<String, Object?>> _held = [];
  bool _available = false;
  bool _tooOld = false;
  bool _disposed = false;

  /// Whether a service with the `devices` builtin is followed now: names can be changed and synced only then.
  bool get available => _available;

  /// Whether the service followed now is one without `devices` (too old to keep names).
  bool get tooOld => _tooOld;

  /// [id]'s name as the service last said it; null when unknown, and for this device itself.
  String? name(String id) => id == selfId ? null : _names[id]?.name;

  String get _path => '$localDir${Platform.pathSeparator}device-names.json';

  /// Trims [s] and checks it (1 to 64 characters, no control character: Unicode category Cc, as Rust's
  /// `char::is_control`); null when refused. The same cases as `api/samples/device-names.json`.
  static String? clean(String s) {
    final t = _trim(s);
    if (t.isEmpty || t.runes.length > 64) return null;
    for (final r in t.runes) {
      if (r <= 0x1f || (r >= 0x7f && r <= 0x9f)) return null;
    }
    return t;
  }

  /// What Rust's `str::trim` takes off both ends: Unicode White_Space. Dart's `String.trim` also takes the BOM
  /// (U+FEFF), which the center keeps, so it is not used here.
  static String _trim(String s) {
    var a = 0, b = s.length;
    while (a < b && _isWhiteSpace(s.codeUnitAt(a))) {
      a++;
    }
    while (b > a && _isWhiteSpace(s.codeUnitAt(b - 1))) {
      b--;
    }
    return s.substring(a, b);
  }

  /// Unicode White_Space (Rust's `char::is_whitespace`); every one is in the BMP, so a code unit is enough.
  static bool _isWhiteSpace(int c) =>
      (c >= 0x09 && c <= 0x0d) ||
      c == 0x20 ||
      c == 0x85 ||
      c == 0xa0 ||
      c == 0x1680 ||
      (c >= 0x2000 && c <= 0x200a) ||
      c == 0x2028 ||
      c == 0x2029 ||
      c == 0x202f ||
      c == 0x205f ||
      c == 0x3000;

  static bool _validId(String id) => RegExp(r'^[1-9][0-9]{8}$').hasMatch(id);

  void _load() {
    try {
      final v = jsonDecode(File(_path).readAsStringSync());
      if (v is! Map) return;
      final store = v['store'];
      final names = v['names'];
      if (store is! String || names is! Map) return;
      final out = <String, ({String name, int at})>{};
      for (final e in names.entries) {
        final d = e.value;
        if (e.key is! String || d is! Map) continue;
        final n = d['name'];
        final at = d['at'];
        if (n is! String || at is! int || clean(n) != n) continue;
        out[e.key as String] = (name: n, at: at);
      }
      _store = store;
      _names = out;
    } catch (_) {
      _store = '';
      _names = {};
    }
  }

  void _save() {
    try {
      final tmp = File('$_path.tmp');
      tmp.parent.createSync(recursive: true);
      tmp.writeAsStringSync(
        jsonEncode({
          'store': _store,
          'names': {
            for (final e in _names.entries) e.key: {'name': e.value.name, 'at': e.value.at},
          },
        }),
      );
      tmp.renameSync(_path);
    } catch (e) {
      debugPrint('device_names: cannot save cache');
    }
  }

  /// Follows [link]: fetches every name (merged into the cache, or replacing it when the center's store changed),
  /// then sends this device's own name when [putSelf]. A link without the `devices` route makes [available] false.
  Future<void> attach(StateLink link) async {
    final gen = ++_gen;
    _timer?.cancel();
    _timer = null;
    _link = null;
    _held = [];
    if (!link.devices) {
      _attaching = false;
      _setAvailable(false, tooOld: true);
      return;
    }
    _setAvailable(true);
    _attaching = true;
    _link = link;
    var store = '';
    Map<String, Object?>? all;
    try {
      if (link.prefs) {
        try {
          final s = (await link.prefsAll())['store'];
          if (s is String) store = s;
        } catch (_) {}
      }
      if (gen != _gen) return;
      all = await link.devicesAll();
    } on StateLinkError catch (e) {
      debugPrint('device_names: fetch failed ${e.status}');
    } catch (_) {
      debugPrint('device_names: fetch failed');
    }
    if (gen != _gen) return;
    _attaching = false;
    if (all != null) {
      final ds = all['devices'];
      final fresh = <String, ({String name, int at})>{};
      if (ds is Map) {
        for (final e in ds.entries) {
          final p = _entry(e.key, e.value);
          if (p != null) fresh[p.$1] = p.$2;
        }
      }
      if (store.isNotEmpty && store != _store) {
        _store = store;
        _names = fresh;
      } else {
        _names = {..._names, ...fresh};
      }
    }
    final held = _held;
    _held = [];
    for (final e in held) {
      _apply(e);
    }
    if (all != null || held.isNotEmpty) {
      _save();
      if (!_disposed) notifyListeners();
    }
    if (putSelf) {
      unawaited(_putOwn(gen));
      _timer = Timer.periodic(every, (_) => unawaited(_putOwn(gen)));
    }
  }

  /// Stops following; the cache stays. Names cannot be changed until the next [attach].
  void detach() {
    _gen++;
    _timer?.cancel();
    _timer = null;
    _link = null;
    _attaching = false;
    _held = [];
    _setAvailable(false);
  }

  /// A `devices.name` push; anything else, or anything while not attached, is ignored.
  void onWatch(Map<String, Object?> ev) {
    if (ev['what'] != 'devices.name') return;
    if (_link == null) return;
    if (_attaching) {
      _held.add(ev);
      return;
    }
    if (_apply(ev)) {
      _save();
      if (!_disposed) notifyListeners();
    }
  }

  bool _apply(Map<String, Object?> ev) {
    final p = _entry(ev['id'], ev['doc']);
    if (p == null) return false;
    final old = _names[p.$1];
    if (old != null && old.name == p.$2.name && old.at == p.$2.at) return false;
    _names = {..._names, p.$1: p.$2};
    return true;
  }

  (String, ({String name, int at}))? _entry(Object? id, Object? doc) {
    if (id is! String || !_validId(id) || doc is! Map) return null;
    final n = doc['name'];
    final at = doc['at'];
    if (n is! String || at is! int) return null;
    final c = clean(n);
    return c == null ? null : (id, (name: c, at: at));
  }

  /// Sends [name] as [id]'s name. True when the service stored it (then the cache holds it too); false on any
  /// failure or while not attached to a service with `devices`.
  Future<bool> putName(String id, String name) async {
    final link = _link;
    final n = clean(name);
    if (link == null || n == null || !_validId(id)) return false;
    final at = _clock().millisecondsSinceEpoch;
    try {
      await link.putDeviceName(id, name: n, at: at);
    } on StateLinkError catch (e) {
      debugPrint('device_names: put $id failed ${e.status}');
      return false;
    } catch (_) {
      debugPrint('device_names: put $id failed');
      return false;
    }
    _names = {..._names, id: (name: n, at: at)};
    _save();
    if (!_disposed) notifyListeners();
    return true;
  }

  /// Sends this device's own name now (with [putSelf], while attached): after [selfId] changed.
  Future<void> putOwn() => putSelf ? _putOwn(_gen) : Future.value();

  Future<void> _putOwn(int gen) async {
    final id = selfId;
    final f = selfName;
    if (gen != _gen || id == null || f == null) return;
    final n = clean(f());
    if (n == null) return;
    final link = _link;
    if (link == null) return;
    try {
      await link.putDeviceName(id, name: n, at: _clock().millisecondsSinceEpoch);
    } on StateLinkError catch (e) {
      debugPrint('device_names: put $id failed ${e.status}');
    } catch (_) {
      debugPrint('device_names: put $id failed');
    }
  }

  void _setAvailable(bool v, {bool tooOld = false}) {
    if (_available == v && _tooOld == tooOld) return;
    _available = v;
    _tooOld = tooOld;
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    detach();
    super.dispose();
  }
}
