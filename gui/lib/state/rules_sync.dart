// 我的状态规则 with the center service's `rules` builtin (sync spec §7.5, §7.0): every change to a file in
// `shared/state_rules/` goes up as a new version; the version with the largest `at` is the one every device uses;
// the others stay in the history (viewable, restorable). Bookkeeping in `local/rules-sync.json`: the store and, per
// pack, the `at` and a hash of the text this device last agreed on.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math';

import '../l10n/root/root_now.dart';
import 'center_part.dart';
import 'state_link.dart';
import 'sync_log.dart';

class RuleVersion {
  const RuleVersion(this.at, this.device, this.size, this.deleted);
  final int at;
  final String device;
  final int size;
  final bool deleted;
}

String _hash(String s) {
  // Two 32-bit FNV-1a hashes and the length: enough to tell an edit from none.
  var a = 0x811c9dc5, b = 0x01000193 ^ 0x5bd1e995;
  final bytes = utf8.encode(s);
  for (final x in bytes) {
    a = ((a ^ x) * 0x01000193) & 0xffffffff;
    b = ((b ^ x) * 0x01000193 + 7) & 0xffffffff;
  }
  return '${a.toRadixString(16)}${b.toRadixString(16)}-${bytes.length}';
}

class RulesSync extends CenterPart {
  RulesSync({required this.dir, required this.localDir, required this.device, this.onApplied, SyncLog? log, this.clock = DateTime.now, this.every = const Duration(seconds: 30)})
      : log = log ?? SyncLog(null) {
    _load();
  }

  /// `shared/state_rules` (read at each pass: a relocate is followed).
  final String Function() dir;
  final String localDir;
  final String? Function() device;

  /// Files were written or removed from the service: the app reloads its rules.
  final void Function()? onApplied;
  final SyncLog log;
  final DateTime Function() clock;
  final Duration every;

  String? _store;
  final Map<String, ({int at, String hash})> _known = {};
  StateLink? _link;
  bool _attached = false, _reachable = true, _supported = true;
  int _gen = 0;
  Timer? _timer;
  Future<void> _chain = Future.value();
  DateTime? _pendingSince;
  bool _disposed = false;

  String get _file => '$localDir/rules-sync.json';

  @override
  List<SyncItem> get items => [
        SyncItem(
          rootNow.rulesSyncLabel,
          !_attached
              ? (_reachable ? SyncState.local : SyncState.waiting)
              : !_supported
                  ? SyncState.old
                  : _pendingSince != null
                      ? SyncState.pending
                      : SyncState.synced,
          since: _pendingSince,
        ),
      ];

  /// The local files: name (without `.json`) -> (text, modified ms).
  Map<String, ({String text, int at})> _scanFiles() {
    final out = <String, ({String text, int at})>{};
    try {
      final d = Directory(dir());
      if (!d.existsSync()) return out;
      for (final e in d.listSync(followLinks: false)) {
        if (e is! File || !e.path.endsWith('.json')) continue;
        final n = e.uri.pathSegments.last;
        if (n.startsWith('.')) continue;
        try {
          out[n.substring(0, n.length - 5)] = (text: e.readAsStringSync(), at: e.lastModifiedSync().millisecondsSinceEpoch);
        } catch (_) {}
      }
    } catch (_) {}
    return out;
  }

  @override
  Future<void> attach(StateLink link) async {
    final gen = ++_gen;
    _timer?.cancel();
    _attached = true;
    _supported = link.rules;
    _link = link.rules ? link : null;
    _notify();
    if (_link == null) return;
    _queue(gen);
    _timer = Timer.periodic(every, (_) => _queue(gen));
    await _chain;
  }

  @override
  void detach({required bool reachable}) {
    _gen++;
    _timer?.cancel();
    _link = null;
    _attached = false;
    _reachable = reachable;
    _notify();
  }

  @override
  void suspend() {
    _gen++;
    _timer?.cancel();
    _link = null;
  }

  @override
  void onPush(Map<String, Object?> e) {
    if (e['what'] == 'rules.pack' && _link != null) _queue(_gen);
  }

  /// A rule file was saved by the app: send it now rather than at the next scan.
  void changed() {
    if (_link != null) _queue(_gen);
  }

  void _queue(int gen) {
    _chain = _chain.then((_) => _pass(gen)).catchError((Object e) => log('rules_error', {'error': '$e'}));
  }

  Future<void> _pass(int gen) async {
    final link = _link;
    if (link == null || gen != _gen) return;
    final me = device() ?? '';
    var (status, all) = await link.call('GET', '/rules/v1/all');
    if (gen != _gen) return;
    if (status != 200 || all is! Map) {
      log('rules_fetch', {'status': status});
      return;
    }
    if (all['store'] != _store) {
      log('rules_new_store', {'was': _store});
      _store = all['store'] as String?;
      _known.clear(); // a first meeting: every local file goes up (as versions; nothing is lost)
    }
    final files = _scanFiles();
    var pending = false;
    // 1. Local changes go up as new versions.
    for (final name in {...files.keys, ..._known.keys}) {
      final f = files[name];
      final k = _known[name];
      if (f != null && (k == null || k.hash != _hash(f.text))) {
        final at = max(max(f.at, (k?.at ?? 0) + 1), 1);
        final (s, _) = await link.call('PUT', '/rules/v1/pack/${Uri.encodeComponent(name)}', body: {'at': at, 'device': me, 'text': f.text});
        if (gen != _gen) return;
        log('rules_put', {'at': at, 'status': s});
        if (s == 200) {
          _known[name] = (at: at, hash: _hash(f.text));
        } else {
          pending = true;
        }
      } else if (f == null && k != null && k.hash.isNotEmpty) {
        final at = max(clock().millisecondsSinceEpoch, k.at + 1);
        final (s, _) = await link.call('DELETE', '/rules/v1/pack/${Uri.encodeComponent(name)}', query: {'at': '$at', 'device': me});
        if (gen != _gen) return;
        log('rules_delete', {'at': at, 'status': s});
        if (s == 200) {
          _known[name] = (at: at, hash: '');
        } else {
          pending = true;
        }
      }
    }
    // 2. Whatever is current on the service and newer than what this device agreed on comes down.
    (status, all) = await link.call('GET', '/rules/v1/all');
    if (gen != _gen || status != 200 || all is! Map) return;
    var applied = false;
    final packs = all['packs'], gone = all['gone'];
    if (packs is Map) {
      for (final e in packs.entries) {
        final v = e.value;
        if (e.key is! String || v is! Map || v['at'] is! int || v['text'] is! String) continue;
        final name = e.key as String, at = v['at'] as int, text = v['text'] as String;
        final k = _known[name];
        if (k != null && k.at >= at && k.hash == _hash(text)) continue;
        if (k != null && k.at > at) continue; // ours is newer and on its way
        final local = files[name];
        if (local == null || _hash(local.text) != _hash(text)) {
          if (!_writeFile(name, text)) continue;
          applied = true;
        }
        _known[name] = (at: at, hash: _hash(text));
      }
    }
    if (gone is Map) {
      for (final e in gone.entries) {
        final v = e.value;
        if (e.key is! String || v is! Map || v['at'] is! int) continue;
        final name = e.key as String, at = v['at'] as int;
        final k = _known[name];
        if (k != null && k.at >= at) continue;
        if (files.containsKey(name)) {
          try {
            File('${dir()}/$name.json').deleteSync();
            applied = true;
          } catch (_) {
            continue;
          }
        }
        _known[name] = (at: at, hash: '');
      }
    }
    _pendingSince = pending ? (_pendingSince ?? clock()) : null;
    _save();
    _notify();
    if (applied) {
      log('rules_applied', {});
      onApplied?.call();
    }
  }

  bool _writeFile(String name, String text) {
    try {
      Directory(dir()).createSync(recursive: true);
      final tmp = File('${dir()}/.$name.json.tmp');
      tmp.writeAsStringSync(text);
      tmp.renameSync('${dir()}/$name.json');
      return true;
    } catch (e) {
      log('rules_write_failed', {'error': '$e'});
      return false;
    }
  }

  // ---- history (the rules page) ----

  Future<List<RuleVersion>> history(String name) async {
    final link = _link;
    if (link == null) return const [];
    final (s, j) = await link.call('GET', '/rules/v1/pack/${Uri.encodeComponent(name)}/history');
    if (s != 200 || j is! Map || j['versions'] is! List) return const [];
    return [
      for (final v in j['versions'] as List)
        if (v is Map && v['at'] is int)
          RuleVersion(v['at'] as int, '${v['device'] ?? ''}', v['size'] is int ? v['size'] as int : 0, v['deleted'] == true),
    ];
  }

  /// The text of one version; null when it is a delete or cannot be read.
  Future<String?> version(String name, RuleVersion v) async {
    final link = _link;
    if (link == null) return null;
    final (s, j) = await link.call('GET', '/rules/v1/pack/${Uri.encodeComponent(name)}/v/${v.at}', query: {'device': v.device});
    return s == 200 && j is Map && j['text'] is String ? j['text'] as String : null;
  }

  /// Makes [text] the current version again (a new version, so the restore is in the history too).
  Future<bool> restore(String name, String text) async {
    if (_link == null) return false;
    if (!_writeFile(name, text)) return false;
    onApplied?.call();
    changed();
    await _chain;
    return true;
  }

  /// The user's cleanup (§7.10): versions before [before] go; the current one stays.
  Future<int?> dropBefore(String name, int before) async {
    final link = _link;
    if (link == null) return null;
    final (s, j) = await link.call('DELETE', '/rules/v1/pack/${Uri.encodeComponent(name)}/history', query: {'before': '$before'});
    log('rules_drop', {'status': s});
    return s == 200 && j is Map && j['dropped'] is int ? j['dropped'] as int : null;
  }

  bool get available => _link != null;

  /// The packs this device has (file names without `.json`), sorted.
  List<String> packNames() => _scanFiles().keys.toList()..sort();

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  void _load() {
    try {
      final j = jsonDecode(File(_file).readAsStringSync());
      if (j is! Map) return;
      if (j['store'] is String) _store = j['store'] as String;
      final k = j['known'];
      if (k is Map) {
        k.forEach((n, v) {
          if (n is String && v is Map && v['at'] is int && v['hash'] is String) _known[n] = (at: v['at'] as int, hash: v['hash'] as String);
        });
      }
    } catch (_) {}
  }

  void _save() {
    try {
      Directory(localDir).createSync(recursive: true);
      final tmp = File('$_file.tmp');
      tmp.writeAsStringSync(jsonEncode({
        'store': _store,
        'known': {for (final e in _known.entries) e.key: {'at': e.value.at, 'hash': e.value.hash}},
      }));
      tmp.renameSync(_file);
    } catch (_) {}
  }

  @override
  void dispose() {
    _disposed = true;
    _gen++;
    _timer?.cancel();
    super.dispose();
  }
}
