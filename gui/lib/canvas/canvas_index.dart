// Which device has a project's repo, the canvas files last fetched from it, and the one-line summary the entries show
// (canvas spec D27, D28, D30; plan C6, C14). Devices are asked in C6's order: this computer, the center's `context`
// devices for the project, the device the canvases last came from, the devices tagged with it; the first that lists
// the canvases is the one. Each project's
// files are kept in `<local>/canvas-cache/<project id encoded>.json`, so a canvas still draws, and an entry still
// reads, while that device is away.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';

import '../ui/workspace_store.dart';
import 'canvas_link.dart';
import 'gather_records.dart';

const canvasCacheDir = 'canvas-cache';

/// The device ids under each project in the center's `context` document's data
/// (`{"v":1,"projects":{"<id>":{"repo","devices":[…]}}}`); only strings are taken, and anything shaped otherwise
/// gives nothing.
Map<String, List<String>> contextDevicesOf(Object? data) {
  final projects = data is Map ? data['projects'] : null;
  if (projects is! Map) return {};
  return {
    for (final e in projects.entries)
      if (e.key is String && e.value is Map && (e.value as Map)['devices'] is List)
        e.key as String: [for (final d in (e.value as Map)['devices'] as List) if (d is String) d],
  };
}

/// The devices to ask for [project]'s canvases, in order (C6): this computer first (no network, and a repo here is not
/// sent elsewhere by a stale list), then the `context` devices, then [cached] (the device the canvases last came from,
/// so a project with no tag is still found while the center service is away), then the tagged ones; each once.
List<String> repoCandidates({
  required String project,
  String? localId,
  required Map<String, List<String>> context,
  String? cached,
  required List<String> tagged,
}) {
  final out = <String>[];
  for (final d in [?localId, ...?context[project], ?cached, ...tagged]) {
    if (!out.contains(d)) out.add(d);
  }
  return out;
}

/// `canvas/进度.canvas` → `进度`.
String canvasName(String file) {
  final base = file.split('/').last;
  return base.endsWith('.canvas') ? base.substring(0, base.length - '.canvas'.length) : base;
}

/// One canvas's files as last fetched: their [digest], the package, and when it came ([at], Unix seconds).
class CachedBundle {
  const CachedBundle({required this.digest, required this.bundle, required this.at});
  final String digest;
  final Map<String, Object?> bundle;
  final int at;
}

/// What is known of a project's canvases: the device that has the repo, its canvas directory and canvases, and the
/// files fetched so far by canvas file.
class CanvasCache {
  CanvasCache(
      {this.device, this.canvasDir, List<String>? canvases, Map<String, CachedBundle>? files, Set<String>? hiddenExamples})
      : canvases = canvases ?? [],
        files = files ?? {},
        hiddenExamples = hiddenExamples ?? {};
  String? device;
  String? canvasDir;
  List<String> canvases;
  Map<String, CachedBundle> files;

  /// The example canvases deleted on this device (canvas_examples.dart): they do not come back.
  Set<String> hiddenExamples;

  Map<String, Object?> toJson() => {
        'device': device,
        'canvas_dir': canvasDir,
        'canvases': canvases,
        'files': {
          for (final e in files.entries) e.key: {'digest': e.value.digest, 'at': e.value.at, 'bundle': e.value.bundle},
        },
        if (hiddenExamples.isNotEmpty) 'hidden_examples': (hiddenExamples.toList()..sort()),
      };

  static CanvasCache fromJson(Object? j) {
    final c = CanvasCache();
    if (j is! Map) return c;
    if (j['device'] is String) c.device = j['device'] as String;
    if (j['canvas_dir'] is String) c.canvasDir = j['canvas_dir'] as String;
    if (j['canvases'] case final List l) c.canvases = [for (final s in l) if (s is String) s];
    if (j['hidden_examples'] case final List l) c.hiddenExamples = {for (final s in l) if (s is String) s};
    if (j['files'] case final Map f) {
      for (final e in f.entries) {
        final v = e.value;
        if (e.key is! String || v is! Map || v['digest'] is! String || v['at'] is! int || v['bundle'] is! Map) continue;
        c.files[e.key as String] =
            CachedBundle(digest: v['digest'] as String, bundle: (v['bundle'] as Map).cast<String, Object?>(), at: v['at'] as int);
      }
    }
    return c;
  }
}

/// How a project's canvas stands for its entry: not asked yet; has canvases; has a repo but no canvas; no device has
/// its repo; the device with it cannot be reached.
enum SummaryState { loading, ready, none, noRepo, offline }

class CanvasSummary {
  const CanvasSummary({
    required this.project,
    required this.state,
    this.device,
    this.canvases = const [],
    this.frames = 0,
    this.latest,
  });
  final String project;
  final SummaryState state;

  /// The device the canvases come from.
  final String? device;
  final List<String> canvases;

  /// The containers (`rapp.role == "frame"`) in the first canvas's source file.
  final int frames;

  /// The newest card record's `at` (Unix seconds), not counting `gone`.
  final int? latest;

  static const _keep = Object();

  CanvasSummary copyWith({SummaryState? state, Object? latest = _keep}) => CanvasSummary(
        project: project,
        state: state ?? this.state,
        device: device,
        canvases: canvases,
        frames: frames,
        latest: identical(latest, _keep) ? this.latest : latest as int?,
      );

  bool _same(CanvasSummary o) =>
      state == o.state && device == o.device && frames == o.frames && latest == o.latest && listEquals(canvases, o.canvases);
}

/// The containers in a package's source file.
int framesIn(Map<String, Object?>? bundle) {
  final source = bundle?['source'];
  final text = source is Map ? source['text'] : null;
  if (text is! String) return 0;
  try {
    final doc = jsonDecode(text);
    final nodes = doc is Map ? doc['nodes'] : null;
    if (nodes is! List) return 0;
    return nodes.where((n) => n is Map && n['rapp'] is Map && (n['rapp'] as Map)['role'] == 'frame').length;
  } on FormatException {
    return 0;
  }
}

class CanvasIndex extends ChangeNotifier {
  CanvasIndex({
    required this.link,
    required this.records,
    required this.localDir,
    required this.context,
    required this.projects,
    this.every = const Duration(seconds: 60),
    this.settle = const Duration(seconds: 2),
    this.clock = DateTime.now,
  }) {
    _changes = records.changed.listen(_onRecords);
  }

  final CanvasLink link;
  final GatherRecords records;
  final String localDir;

  /// The center's `context` devices by project; empty with no center or none kept there.
  final Future<Map<String, List<String>>> Function() context;
  final List<Project> Function() projects;
  final Duration every;

  /// How long [refreshSoon] waits for things to settle.
  final Duration settle;
  final DateTime Function() clock;

  final _summaries = <String, CanvasSummary>{};
  final _caches = <String, CanvasCache>{};

  /// Projects whose records are watched: those with canvases, each watched once (preflight P6).
  final _watching = <String>{};

  /// How the last [find] that found nothing went, by project.
  final _missed = <String, ({bool offline, String? word})>{};
  final _running = <String, Future<void>>{};
  final _again = <String>{};

  /// Devices seen up this run.
  final _seen = <String>{};

  /// Projects whose summary is still the one read from disk at [start].
  final _fromDisk = <String>{};
  late final StreamSubscription<String> _changes;
  Timer? _timer, _soon;
  int _gen = 0;
  bool _disposed = false;

  String get cacheDir => '$localDir/$canvasCacheDir';
  String _file(String project) => '$cacheDir/${Uri.encodeComponent(project)}.json';

  /// Started and not stopped.
  bool get running => _timer != null;

  CanvasSummary? of(String project) => _summaries[project];

  /// Puts [s] as its project's summary, as a refresh would (tests).
  @visibleForTesting
  void debugSummary(CanvasSummary s) {
    _summaries[s.project] = s;
    _notify();
  }

  /// The projects with canvases, in project order; also those whose repo device is away, with the canvases kept from
  /// it (D27).
  List<CanvasSummary> get withCanvases => [
        for (final p in projects())
          if (_summaries[p.id] case final s?
              when (s.state == SummaryState.ready || s.state == SummaryState.offline) && s.canvases.isNotEmpty)
            s,
      ];

  /// What is kept for [project] (read from disk the first time); change it only through [keep].
  CanvasCache cache(String project) => _caches[project] ??= _load(project);

  /// Keeps [c] as [project]'s and writes it to disk.
  void keep(String project, CanvasCache c) {
    _caches[project] = c;
    _save(project, c);
  }

  /// Reads what was kept, then refreshes now and every [every].
  void start() {
    if (_timer != null) return;
    for (final p in projects()) {
      final c = cache(p.id);
      if (c.device == null || _summaries.containsKey(p.id)) continue;
      _summarize(p.id, c.canvases.isEmpty ? SummaryState.none : SummaryState.ready, c);
      _watch(p.id, c.canvases.isNotEmpty);
      _fromDisk.add(p.id);
    }
    _timer = Timer.periodic(every, (_) => unawaited(refresh()));
    unawaited(refresh());
  }

  /// Stops refreshing and watching; what is kept stays.
  void stop() {
    _gen++;
    _timer?.cancel();
    _timer = null;
    _soon?.cancel();
    _soon = null;
    _again.clear();
    for (final p in _watching) {
      records.unwatch(p);
    }
    _watching.clear();
  }

  /// Asks again for [project] (null: every project) and updates its summary.
  Future<void> refresh([String? project]) async {
    final ids = [for (final p in projects()) p.id];
    if (project == null) {
      _dropGone(ids.toSet());
    } else if (!ids.contains(project)) {
      return;
    }
    Future<Map<String, List<String>>>? ctx;
    Future<Map<String, List<String>>> ctxOnce() => ctx ??= _context();
    await Future.wait([for (final id in project == null ? ids : [project]) _refreshOne(id, ctxOnce)]);
  }

  /// Refreshes every project once things settle ([settle] after the last call): a device came online, this computer's
  /// service answered. Nothing before [start].
  void refreshSoon() {
    if (_timer == null) return;
    _soon?.cancel();
    _soon = Timer(settle, () {
      _soon = null;
      unawaited(refresh());
    });
  }

  /// The device with [project]'s repo and its canvases (C6): devices that cannot be reached are skipped; any other
  /// failure (`no_dir`, an old version, …) goes on to the next. Null when none listed them; [missed] then says why.
  Future<({String device, ListReply list})?> find(String project) async => _find(project, await _context());

  /// Why the last [find] for [project] found nothing: a device has the repo but its canvas table cannot be read
  /// ([SummaryState.none]); the device that had it, or one that may have it, is away ([SummaryState.offline]); no
  /// device has the repo ([SummaryState.noRepo]).
  SummaryState missed(String project) {
    final m = _missed[project];
    if (m?.word == 'bad_table') return SummaryState.none;
    final dev = cache(project).device;
    if ((dev != null && !_up(dev)) || (m?.offline ?? false)) return SummaryState.offline;
    return SummaryState.noRepo;
  }

  Future<({String device, ListReply list})?> _find(String project, Map<String, List<String>> ctx) async {
    final tagged = projects().where((p) => p.id == project).firstOrNull?.devices ?? const <String>[];
    var offline = false;
    String? word;
    for (final d in repoCandidates(
        project: project, localId: link.localId, context: ctx, cached: cache(project).device, tagged: tagged)) {
      if (!_up(d)) {
        offline = true;
        continue;
      }
      try {
        final list = await link.list(d, project);
        _missed.remove(project);
        return (device: d, list: list);
      } on CanvasFail catch (e) {
        if (e.word == 'offline') {
          offline = true;
        } else {
          word = e.word;
        }
        // The device the canvases came from no longer has the repo.
        final c = cache(project);
        if (e.word == 'no_dir' && c.device == d) {
          c.device = null;
          _save(project, c);
        }
      } on Exception {
        word = 'io';
      }
    }
    _missed[project] = (offline: offline, word: word);
    return null;
  }

  /// [device] can be asked now; noted as seen this run when it can.
  bool _up(String device) {
    final up = link.online(device);
    if (up) _seen.add(device);
    return up;
  }

  /// One refresh of [project] at a time; asked again while one runs, it runs once more after.
  Future<void> _refreshOne(String project, Future<Map<String, List<String>>> Function() ctx) {
    final running = _running[project];
    if (running != null) {
      _again.add(project);
      return running;
    }
    final f = () async {
      var c = ctx;
      do {
        _again.remove(project);
        final gen = _gen;
        await _refreshNow(project, await c(), gen);
        c = _context;
      } while (_again.contains(project));
    }();
    _running[project] = f;
    return f.whenComplete(() {
      if (identical(_running[project], f)) _running.remove(project);
    });
  }

  Future<void> _refreshNow(String project, Map<String, List<String>> ctx, int gen) async {
    final hit = await _find(project, ctx);
    if (gen != _gen || _disposed) return;
    if (hit == null) {
      final c = cache(project);
      // Just started: the hub's device list, or this computer's own id, may not be in yet. A summary read from disk
      // stays until its device has been seen this run, rather than turn 不在线 or 找不到仓库 for a minute.
      if (_fromDisk.contains(project) && c.device != null && !_seen.contains(c.device)) return;
      _fromDisk.remove(project);
      final state = missed(project);
      final keepIt = state == SummaryState.offline && c.device != null;
      _summarize(project, state, keepIt ? c : null);
      _watch(project, keepIt && c.canvases.isNotEmpty);
      return;
    }
    // The first canvas's files are fetched before anything kept is touched, so a [keep] meanwhile is not written over.
    final canvases = hit.list.canvases;
    final first = canvases.firstOrNull;
    final asked = first == null ? null : cache(project).files[first];
    FilesReply? got;
    if (first != null) {
      try {
        got = await link.files(hit.device, project, first, digest: asked?.digest);
      } on Exception {
        // What was fetched before stays; the canvas page says what went wrong when it is opened.
      }
      if (gen != _gen || _disposed) return;
    }
    final c = cache(project);
    var changed = c.device != hit.device || c.canvasDir != hit.list.canvasDir || !listEquals(c.canvases, canvases);
    c.device = hit.device;
    c.canvasDir = hit.list.canvasDir;
    c.canvases = List.of(canvases);
    final had = c.files.length;
    c.files.removeWhere((k, _) => !c.canvases.contains(k));
    changed |= c.files.length != had;
    final now = first == null ? null : c.files[first];
    if (got != null && now?.digest == asked?.digest) {
      final at = clock().millisecondsSinceEpoch ~/ 1000;
      if (got.bundle case final b?) {
        c.files[first!] = CachedBundle(digest: got.digest, bundle: b, at: at);
        changed = true;
      } else if (now != null) {
        // Unchanged: only when it was last seen so moves, and that alone is not worth a write.
        c.files[first!] = CachedBundle(digest: now.digest, bundle: now.bundle, at: at);
      }
    }
    _fromDisk.remove(project);
    if (changed) _save(project, c);
    _summarize(project, c.canvases.isEmpty ? SummaryState.none : SummaryState.ready, c);
    _watch(project, c.canvases.isNotEmpty);
  }

  /// Sets [project]'s summary, its words from [c] (null: none); tells the listeners when it differs.
  void _summarize(String project, SummaryState state, CanvasCache? c) {
    final canvases = List<String>.unmodifiable(c?.canvases ?? const <String>[]);
    final s = CanvasSummary(
      project: project,
      state: state,
      device: c?.device,
      canvases: canvases,
      frames: canvases.isEmpty ? 0 : framesIn(c!.files[canvases.first]?.bundle),
      latest: canvases.isEmpty ? null : records.latest(project),
    );
    final was = _summaries[project];
    if (was != null && was._same(s)) return;
    _summaries[project] = s;
    _notify();
  }

  void _onRecords(String project) {
    final s = _summaries[project];
    if (s == null || s.canvases.isEmpty) return;
    final latest = records.latest(project);
    if (latest == s.latest) return;
    _summaries[project] = s.copyWith(latest: latest);
    _notify();
  }

  void _watch(String project, bool want) {
    if (want) {
      if (_watching.add(project)) records.watch(project);
    } else if (_watching.remove(project)) {
      records.unwatch(project);
    }
  }

  /// Lets go of projects no longer in the list (their files stay on disk).
  void _dropGone(Set<String> ids) {
    var dropped = false;
    for (final p in {..._summaries.keys, ..._caches.keys, ..._watching}) {
      if (ids.contains(p)) continue;
      _watch(p, false);
      _caches.remove(p);
      _missed.remove(p);
      _fromDisk.remove(p);
      dropped |= _summaries.remove(p) != null;
    }
    if (dropped) _notify();
  }

  Future<Map<String, List<String>>> _context() async {
    try {
      return await context();
    } catch (_) {
      return {};
    }
  }

  CanvasCache _load(String project) {
    try {
      return CanvasCache.fromJson(jsonDecode(File(_file(project)).readAsStringSync()));
    } catch (_) {
      return CanvasCache();
    }
  }

  void _save(String project, CanvasCache c) {
    try {
      Directory(cacheDir).createSync(recursive: true);
      final f = _file(project);
      final tmp = File('$f.tmp');
      tmp.writeAsStringSync(jsonEncode(c.toJson()));
      tmp.renameSync(f);
    } catch (e) {
      debugPrint('rapp: canvas cache not saved: $e');
    }
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    stop();
    _disposed = true;
    _changes.cancel();
    super.dispose();
  }
}
