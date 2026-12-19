// 输入历史 with the center service's `inputs` builtin (sync spec §7.6, §7.0). This device's own records stay in
// `devices/<id>/inputs/<day>.jsonl` (written first, so offline typing is kept) and go up from where the last upload
// stopped; other devices' records come down into `local/inputs-cache/<device>/<day>.jsonl`, which the history reads
// like its own. Bookkeeping in `local/inputs-sync.json`: the store, the last `seq` fetched and, per own file, how
// many lines went up. Nothing is ever dropped except by the user's cleanup (§7.10).
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import '../l10n/root/root_now.dart';
import 'center_part.dart';
import 'state_link.dart';
import 'sync_log.dart';

const inputsCacheDir = 'inputs-cache';

class InputsSync extends CenterPart {
  InputsSync({required this.ownDir, required this.localDir, required this.device, this.onNew, SyncLog? log, this.clock = DateTime.now, this.every = const Duration(seconds: 30)})
      : log = log ?? SyncLog(null) {
    _load();
  }

  /// This device's `inputs` folder; null while the id is unknown.
  final String? Function() ownDir;
  final String localDir;
  final String? Function() device;

  /// Records of other devices came down, or months were dropped: the history reads again.
  final void Function()? onNew;
  final SyncLog log;
  final DateTime Function() clock;
  final Duration every;

  String? _store;
  int _seq = 0;
  final Map<String, int> _sent = {};
  StateLink? _link;
  bool _attached = false, _reachable = true, _supported = true;
  int _gen = 0;
  Timer? _timer;
  Future<void> _chain = Future.value();
  DateTime? _pendingSince;
  bool _disposed = false;

  String get _file => '$localDir/inputs-sync.json';
  String get cacheDir => '$localDir/$inputsCacheDir';

  @override
  List<SyncItem> get items => [
        SyncItem(
          rootNow.inputsSyncLabel,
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

  @override
  Future<void> attach(StateLink link) async {
    final gen = ++_gen;
    _timer?.cancel();
    _attached = true;
    _supported = link.inputs;
    _link = link.inputs ? link : null;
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
    if (_link == null) return;
    if (e['what'] == 'inputs.added') _queue(_gen);
    if (e['what'] == 'inputs.dropped' && e['before'] is String) {
      _dropLocal(e['before'] as String);
      onNew?.call();
    }
  }

  /// Ids of this device's records the user took out, not yet told to the service.
  final List<String> _removed = [];

  /// The user took record [id] out of this device's history: every device drops it (a removal marker under the same
  /// id replaces the record on the service).
  void removed(String id) {
    if (!_removed.contains(id)) _removed.add(id);
    _save();
    if (_link != null) _queue(_gen);
  }

  /// A record was written here: send it soon (the next pass).
  void changed() {
    if (_link != null) _queue(_gen);
  }

  void _queue(int gen) {
    _chain = _chain.then((_) => _pass(gen)).catchError((Object e) => log('inputs_error', {'error': '$e'}));
  }

  Future<void> _pass(int gen) async {
    final link = _link;
    if (link == null || gen != _gen) return;
    // Pull first: it carries the store, and a new store means everything of ours goes up again.
    var fetched = 0;
    while (true) {
      final (st, j) = await link.call('GET', '/inputs/v1/since', query: {'seq': '$_seq', 'limit': '1000'});
      if (gen != _gen) return;
      if (st != 200 || j is! Map) {
        log('inputs_fetch', {'status': st});
        _pendingSince ??= clock();
        _notify();
        return;
      }
      if (j['store'] != _store) {
        log('inputs_new_store', {'was': _store});
        _store = j['store'] as String?;
        _seq = 0;
        _sent.clear();
        try {
          final c = Directory(cacheDir);
          if (c.existsSync()) c.deleteSync(recursive: true); // it comes down again from this service
        } catch (_) {}
        _save();
        continue;
      }
      final recs = j['records'];
      if (recs is List) fetched += _cache(recs);
      if (j['seq'] is int) _seq = j['seq'] as int;
      if (j['more'] != true) break;
    }
    // Then push what is new here, and the removals.
    var ok = await _push(link, gen);
    if (ok && _removed.isNotEmpty && gen == _gen) {
      final me = device();
      final ts = clock().toUtc().toIso8601String();
      final batch = [
        for (final id in _removed) {'id': id, 'deleted': true, 'ts': ts, 'from': {'id': me}},
      ];
      final (st, _) = await link.call('POST', '/inputs/v1/add', body: {'records': batch});
      if (gen != _gen) return;
      log('inputs_removed', {'count': batch.length, 'status': st});
      if (st == 200) {
        _removed.clear();
      } else {
        ok = false;
      }
    }
    if (gen != _gen) return;
    _pendingSince = ok ? null : (_pendingSince ?? clock());
    _save();
    _notify();
    if (fetched > 0) {
      log('inputs_fetched', {'count': fetched, 'seq': _seq});
      onNew?.call();
    }
  }

  /// Appends other devices' records to the cache; returns how many.
  int _cache(List recs) {
    final me = device();
    final byFile = <String, StringBuffer>{};
    var n = 0;
    for (final r in recs) {
      final rec = r is Map ? r['rec'] : null;
      if (rec is! Map) continue;
      final from = rec['from'];
      final dev = from is Map && from['id'] is String ? from['id'] as String : '';
      if (dev.isEmpty || dev == me || dev.contains('/') || dev.contains('\\') || dev.startsWith('.')) continue;
      final ts = rec['ts'];
      final day = ts is String && RegExp(r'^\d{4}-\d{2}-\d{2}').hasMatch(ts) ? ts.substring(0, 10) : _today();
      (byFile['$dev/$day.jsonl'] ??= StringBuffer()).writeln(jsonEncode(rec));
      n++;
    }
    for (final e in byFile.entries) {
      try {
        final f = File('$cacheDir/${e.key}');
        f.parent.createSync(recursive: true);
        f.writeAsStringSync(e.value.toString(), mode: FileMode.append);
      } catch (err) {
        log('inputs_cache_failed', {'error': '$err'});
      }
    }
    return n;
  }

  String _today() {
    final d = clock();
    String p(int v) => v.toString().padLeft(2, '0');
    return '${d.year}-${p(d.month)}-${p(d.day)}';
  }

  /// Sends the lines of our own files past what went up already. False when something is left.
  Future<bool> _push(StateLink link, int gen) async {
    final dir = ownDir();
    if (dir == null) return true;
    final files = <File>[];
    try {
      final d = Directory(dir);
      if (!d.existsSync()) return true;
      for (final e in d.listSync(followLinks: false)) {
        if (e is File && e.path.endsWith('.jsonl')) files.add(e);
      }
    } catch (_) {
      return false;
    }
    files.sort((a, b) => a.path.compareTo(b.path));
    for (final f in files) {
      final day = f.uri.pathSegments.last;
      List<String> lines;
      try {
        final text = utf8.decode(f.readAsBytesSync(), allowMalformed: true);
        lines = text.split('\n');
        lines.removeLast(); // the part after the last newline: empty, or a line still being written
      } catch (_) {
        continue;
      }
      var from = _sent[day] ?? 0;
      if (from > lines.length) from = 0; // the file was rewritten (a line dropped): send it again, ids dedupe
      while (from < lines.length) {
        final batch = <Object?>[];
        var bytes = 0, end = from;
        while (end < lines.length && batch.length < 2000 && bytes < 3 << 20) {
          final l = lines[end++];
          bytes += l.length;
          if (l.trim().isEmpty) continue;
          try {
            final j = jsonDecode(l);
            if (j is Map && j['id'] is String) batch.add(j);
          } catch (_) {}
        }
        if (batch.isNotEmpty) {
          final (st, _) = await link.call('POST', '/inputs/v1/add', body: {'records': batch});
          if (gen != _gen) return false;
          log('inputs_add', {'count': batch.length, 'status': st});
          if (st != 200) return false;
        }
        from = end;
        _sent[day] = from;
        _save();
      }
    }
    return true;
  }

  /// The months the service keeps (for the cleanup page).
  Future<List<({String month, int count, int bytes})>> months() async {
    final link = _link;
    if (link == null) return const [];
    final (st, j) = await link.call('GET', '/inputs/v1/months');
    if (st != 200 || j is! Map || j['months'] is! List) return const [];
    return [
      for (final m in j['months'] as List)
        if (m is Map && m['month'] is String)
          (month: m['month'] as String, count: m['count'] is int ? m['count'] as int : 0, bytes: m['bytes'] is int ? m['bytes'] as int : 0),
    ];
  }

  /// The user's cleanup (§7.10): every record of a month before [before] (`YYYY-MM`) goes, here and everywhere.
  Future<int?> drop(String before) async {
    final link = _link;
    if (link == null) return null;
    final (st, j) = await link.call('POST', '/inputs/v1/drop', body: {'before': before});
    log('inputs_drop', {'status': st});
    if (st != 200) return null;
    _dropLocal(before);
    onNew?.call();
    return j is Map && j['dropped'] is int ? j['dropped'] as int : 0;
  }

  /// Removes the day files of months before [before], ours and the cache.
  void _dropLocal(String before) {
    void sweep(Directory d) {
      try {
        if (!d.existsSync()) return;
        for (final e in d.listSync(recursive: true, followLinks: false)) {
          final n = e.uri.pathSegments.last;
          if (e is File && n.endsWith('.jsonl') && n.length >= 7 && n.substring(0, 7).compareTo(before) < 0) {
            e.deleteSync();
            _sent.remove(n);
          }
        }
      } catch (_) {}
    }

    final own = ownDir();
    if (own != null) sweep(Directory(own));
    sweep(Directory(cacheDir));
    _save();
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  void _load() {
    try {
      final j = jsonDecode(File(_file).readAsStringSync());
      if (j is! Map) return;
      if (j['store'] is String) _store = j['store'] as String;
      if (j['seq'] is int) _seq = j['seq'] as int;
      final rm = j['removed'];
      if (rm is List) _removed.addAll(rm.whereType<String>());
      final s = j['sent'];
      if (s is Map) {
        s.forEach((k, v) {
          if (k is String && v is int) _sent[k] = v;
        });
      }
    } catch (_) {}
  }

  void _save() {
    try {
      Directory(localDir).createSync(recursive: true);
      final tmp = File('$_file.tmp');
      tmp.writeAsStringSync(jsonEncode({'store': _store, 'seq': _seq, 'sent': _sent, 'removed': _removed}));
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
