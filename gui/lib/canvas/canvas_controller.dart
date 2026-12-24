// One open canvas (canvas spec §9, §10, §10.1; plan C C8, C9, C16): finds the device with the project's repo, fetches
// the canvas files from it (every second when it is this computer, every 3 s otherwise), has the hub derive the scene
// from the files and the center's records, puts `live` on the cards of open sessions, and sends the page one change
// package for whatever changed within a second. When the repo device is away, the files last fetched still draw and the
// new records still come in. Taps on the page come back as [CanvasOpen]s; drags of containers are written back to the
// canvas file on the repo device.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart' show PlatformException;

import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';
import '../view/show_copy.dart' show ViewFile;
import '../ui/workspace_store.dart' show Project;
import 'canvas_examples.dart';
import 'canvas_index.dart';
import 'canvas_link.dart';
import 'canvas_pane.dart';
import 'gather_records.dart';
import 'live.dart';

/// How an open canvas stands: looking for the repo; no device has the repo; the device with it is away and nothing was
/// kept from it; the repo has no canvas directory or no canvas; drawn.
enum CanvasStatus { finding, noRepo, offline, empty, ready }

/// What a tap on the page asks the app to open.
sealed class CanvasOpen {
  const CanvasOpen();
}

/// A working card: its session's terminal.
final class OpenTerminal extends CanvasOpen {
  const OpenTerminal(this.device, this.term, this.name);
  final String device, term;

  /// The overview card's title of the session.
  final String name;
}

/// A past card: the report of its record.
final class OpenReport extends CanvasOpen {
  const OpenReport(this.report);
  final CanvasReport report;
}

/// A JSON Canvas `file` node; [path] is relative to the repo's root.
final class OpenFile extends CanvasOpen {
  const OpenFile(this.path);
  final String path;
}

/// A JSON Canvas `link` node.
final class OpenLink extends CanvasOpen {
  const OpenLink(this.url);
  final String url;
}

/// A card's report: the card as drawn and the record it was drawn from.
class CanvasReport {
  const CanvasReport({required this.node, required this.record, required this.card});
  final String node;

  /// The card's `rapp.record` among the project's records; null when it is no longer there.
  final Map<String, Object?>? record;
  final Map<String, Object?> card;
}

bool _yes() => true;

PhoneL10n _wordsNow() => phoneWordsNow;

class CanvasController extends ChangeNotifier {
  CanvasController({
    required this.project,
    required this.projectName,
    this._file,
    required this.link,
    required this.records,
    required this.index,
    required this.liveOf,
    required this.sessions,
    required this.pane,
    required this.drag,
    required this.touch,
    required this._theme,
    required this.deviceName,
    required this.say,
    this.clock = DateTime.now,
    this.merge = const Duration(seconds: 1),
    this.pollLocal = const Duration(seconds: 1),
    this.pollRemote = const Duration(seconds: 3),
    this.findEvery = const Duration(seconds: 15),
    this.timeout = const Duration(seconds: 10),
    this.picturesLocal = const Duration(minutes: 5),
    this.picturesRemote = const Duration(minutes: 10),
    this.picturesRetry = const Duration(minutes: 1),
    this.hubAlive = _yes,
    this.words = _wordsNow,
  }) {
    // Right away, before the view is placed: the shell says ready once per load and never again (Task 6).
    _events = pane.events.listen(_onEvent);
  }

  final String project, projectName;
  final CanvasLink link;
  final GatherRecords records;
  final CanvasIndex index;
  final LiveOf liveOf;

  /// Tells when the sessions' state may have changed (the overview's source).
  final Listenable sessions;
  final CanvasPane pane;

  /// Containers can be dragged (computers and tablets, D17); a touch screen.
  final bool drag, touch;
  final Map<String, String> Function() _theme;
  final String Function(String id) deviceName;

  /// Shows one line to the person (a toast).
  final void Function(String words) say;
  final DateTime Function() clock;

  /// Changes within [merge] of the last handling make one change package.
  final Duration merge;
  final Duration pollLocal, pollRemote;

  /// How often the repo device is looked for while it is away or none has the repo.
  final Duration findEvery;

  /// How often a picture shown in a file node is read again from the repo device (this computer, another device), to see
  /// it changed or went away, and how often one that could not be read is tried again. Every picture is read again at once
  /// when the canvas's files change. Seldom: the repo device writes a log line for each read.
  final Duration picturesLocal, picturesRemote, picturesRetry;

  /// The longest one canvas call is waited for; derive and diff run one at a time, so a reply that never comes would
  /// stop the canvas.
  final Duration timeout;

  /// The hub (the app's way to other devices) is up; when it is not, the strip does not blame the device.
  final bool Function() hubAlive;

  /// The words of the lines this says ([strip], [say], [place]); the app's language when not given.
  final PhoneL10n Function() words;

  /// Where taps go; the canvas page sets it while it is up.
  void Function(CanvasOpen)? onOpen;

  late final StreamSubscription<CanvasEvent> _events;
  StreamSubscription<String>? _recordsSub;
  bool _opened = false, _disposed = false;

  /// Bumped by each switch and by dispose: replies for an older one are dropped.
  int _gen = 0;

  CanvasStatus _status = CanvasStatus.finding;
  String? _file, _canvasDir, _device;
  List<String> _canvases = const [];
  bool _stale = false, _noLink = false, _toldTooBig = false;
  int? _fetchedAt;
  Map<String, Object?>? _bundle, _base, _shown;
  String? _digest;

  /// The page has loaded; the page has the current canvas's scene.
  bool _ready = false, _painted = false;

  /// Something new to show; the scene must be derived again; a handling runs.
  bool _changed = false, _needDerive = false, _busy = false;
  Timer? _cooldown, _pollTimer;

  /// A round of fetching runs; another is wanted right after it; the repo device must be looked for first.
  bool _polling = false, _pollAgain = false, _refind = true;

  /// The pictures of the scene's file nodes (WIZ-261224-76), by path in the repo: what was last read and when.
  final _pictures = <String, _Picture>{};

  /// The pictures are being read; again right after; every one goes to the page then, not only those that changed.
  bool _picturing = false, _picturesAgain = false, _picturesAll = false;

  /// The digest of the canvas's files when the pictures were last read: another one reads them all again.
  String? _picturesOf;
  Future<void> _hubChain = Future.value();

  CanvasStatus get status => _status;
  String? get file => _file;
  List<String> get canvases => _canvases;
  String? get canvasDir => _canvasDir;

  /// The device with the repo (the one it was last seen on while it is away).
  String? get device => _device;

  /// The repo is on this computer.
  bool get local => _device != null && _device == link.localId;

  /// What is drawn comes from files kept from before: the repo device cannot be reached.
  bool get stale => _stale;

  /// When the files drawn were last confirmed (Unix seconds). Right after a restart, before the repo device answers,
  /// it is when they last changed: only a change is written to disk.
  int? get fetchedAt {
    final f = _file;
    final kept = f == null ? null : index.cache(project).files[f];
    final at = kept != null && kept.digest == _digest ? kept.at : null;
    if (at == null || _fetchedAt == null) return _fetchedAt ?? at;
    return math.max(at, _fetchedAt!);
  }

  /// The line above the canvas (C16): where the picture comes from, or since when it has not been seen; and a line
  /// when the center service is too old to have cards. Null when there is nothing to say.
  String? get strip {
    if (_status != CanvasStatus.ready || _bundle == null) return null;
    final dev = _device;
    final w = words();
    String? where;
    if (_stale) {
      final at = fetchedAt;
      where = at == null ? _away(dev) : w.canvasStaleSince(_away(dev), _when(at));
    } else if (dev != null && !local) {
      where = w.canvasFromDevice(projectName, deviceName(dev));
    }
    final old = records.attached && !records.supported ? w.canvasCenterOld : null;
    final lines = [?where, ?old];
    return lines.isEmpty ? null : lines.join('\n');
  }

  /// [strip] has something to tell, not only where the picture comes from: the picture is old (the repo device cannot
  /// be reached), or the center service is too old to have cards. On a computer only then does it stand out (canvas-top).
  bool get stripWarns => _stale || (records.attached && !records.supported);

  /// What the page shows now, `live` included.
  Map<String, Object?>? get shown => _shown;

  // --- Examples (SF-261214-05) ---

  /// The example open in place of a canvas; null when none is.
  String? _example;

  /// The project has no canvas content: no canvas in its repo, or no repo found.
  bool get _bare => _status == CanvasStatus.empty || _status == CanvasStatus.noRepo;

  /// The examples to offer: while the project has no canvas content, those not deleted on this device.
  List<CanvasExample> get examples => examplesIn();

  /// [examples], their words in [w] ([words] when not given).
  List<CanvasExample> examplesIn([PhoneL10n? w]) {
    if (!_bare) return const [];
    final hidden = index.cache(project).hiddenExamples;
    return [for (final e in canvasExamplesIn(w ?? words())) if (!hidden.contains(e.id)) e];
  }

  /// The example shown on the page instead of a canvas; null when none is (or the project has canvas content now).
  String? get example => _bare ? _example : null;

  /// Shows example [id] on the page. Nothing is written anywhere.
  void openExample(String id) {
    if (_disposed || !_bare) return;
    final scene = exampleScene(id, project: _projectOf(), now: clock(), words: words());
    if (scene == null) return;
    _example = id;
    _shown = scene;
    _painted = false;
    _notify();
    unawaited(_set());
  }

  /// Back from an example to the list.
  void closeExample() {
    if (_example == null) return;
    _example = null;
    _shown = null;
    _painted = false;
    _notify();
  }

  /// Example [id] is not offered again on this device.
  void deleteExample(String id) {
    final c = index.cache(project);
    if (!c.hiddenExamples.add(id)) return;
    index.keep(project, c);
    if (_example == id) {
      closeExample();
    } else {
      _notify();
    }
  }

  Project? _projectOf() => index.projects().where((p) => p.id == project).firstOrNull ?? Project(project, projectName);

  /// Starts: draws what was kept, finds the repo device, and keeps fetching until [dispose].
  Future<void> open() async {
    if (_opened || _disposed) return;
    _opened = true;
    records.watch(project);
    _recordsSub = records.changed.listen((p) {
      if (p != project || _disposed) return;
      _needDerive = true;
      _change();
    });
    sessions.addListener(_onSessions);
    final c = index.cache(project);
    _device = c.device;
    _canvasDir = c.canvasDir;
    _canvases = List.unmodifiable(c.canvases);
    _file ??= c.canvases.firstOrNull;
    _fromCache();
    await _round();
  }

  /// Shows canvas [file] of the same project.
  Future<void> switchTo(String file) async {
    if (_disposed || !_opened) return;
    _reset(file);
    await _round();
  }

  /// The app's colours changed.
  Future<void> theme() => _call(() => pane.theme(_theme()));

  /// Writes container [node]'s new place to the canvas file. Null when it was written; otherwise the line for the
  /// person, and the page has been set back.
  Future<String?> place(String node, CanvasRect r) async {
    final dev = _device, file = _file, gen = _gen;
    final w = words();
    if (dev == null || file == null) {
      await _set();
      return w.canvasPlaceNoRepo;
    }
    if (_stale) {
      await _set();
      return w.canvasPlaceFailed(_away(dev));
    }
    try {
      await link.place(dev, project, file, node, r).timeout(timeout);
    } on Exception catch (e) {
      if (gen == _gen) await _set();
      final word = e is CanvasFail ? e.word : 'offline';
      if (word == 'no_link') _noLink = true;
      return switch (word) {
        'offline' || 'no_link' => w.canvasPlaceFailed(_away(dev)),
        'unsupported' => w.canvasPlaceOldApp(deviceName(dev)),
        _ => w.canvasPlaceNotWritten,
      };
    }
    if (gen == _gen && !_disposed) unawaited(_round());
    return null;
  }

  /// Brings [path] (relative to the repo) from the repo device into `files/from/<device>/project/<project>/` under
  /// [dataRoot], to open it there (C13). Throws [CanvasFail]: `outside` for a path that leaves the repo, `offline`
  /// when the repo device cannot be reached, or the device's word.
  Future<ViewFile> fetchFile(String path, {required String dataRoot}) async {
    if (!_inRepo(path)) throw const CanvasFail('outside');
    final dev = _device;
    if (dev == null) throw const CanvasFail('no_dir');
    if (_stale) throw const CanvasFail('offline');
    final Uint8List bytes;
    try {
      bytes = await link.projectFile(dev, project, path).timeout(timeout);
    } on TimeoutException {
      throw const CanvasFail('offline');
    }
    final local = '$dataRoot/files/from/$dev/project/${Uri.encodeComponent(project)}/$path';
    final f = File(local);
    await f.parent.create(recursive: true);
    await f.writeAsBytes(bytes);
    return ViewFile(path: local, source: path, device: dev, deviceName: deviceName(dev));
  }

  @override
  void dispose() {
    if (_disposed) return;
    _disposed = true;
    _gen++;
    _cooldown?.cancel();
    _pollTimer?.cancel();
    unawaited(_events.cancel());
    unawaited(_recordsSub?.cancel());
    if (_opened) {
      records.unwatch(project);
      sessions.removeListener(_onSessions);
    }
    onOpen = null;
    super.dispose();
  }

  // --- Fetching ---

  /// One round: find the repo device when needed, then ask for the files; the next round after [pollLocal] or
  /// [pollRemote]. A round asked for while one runs runs right after it.
  Future<void> _round() async {
    if (_disposed) return;
    if (_polling) {
      _pollAgain = true;
      return;
    }
    _polling = true;
    _pollTimer?.cancel();
    _pollTimer = null;
    final gen = _gen;
    try {
      do {
        _pollAgain = false;
        await _fetch(gen);
      } while (_pollAgain && gen == _gen && !_disposed);
      if (gen == _gen && !_disposed) unawaited(_syncPictures());
    } finally {
      if (gen == _gen && !_disposed) {
        _polling = false;
        final every = _refind || _device == null ? findEvery : (local && !_stale ? pollLocal : pollRemote);
        _pollTimer = Timer(every, () {
          _pollTimer = null;
          unawaited(_round());
        });
        // A derive that failed is tried again once things are quiet.
        if (_needDerive && !_busy && _cooldown == null) _change();
      }
    }
  }

  /// Asks for the canvas's files; [again]: a canvas that is not found is looked for once more in the list.
  Future<void> _fetch(int gen, {bool again = true}) async {
    if (_refind || _device == null) {
      if (!await _locate(gen)) return;
    }
    final dev = _device!, file = _file!;
    final FilesReply got;
    try {
      got = await link.files(dev, project, file, digest: _digest).timeout(timeout);
    } on TimeoutException {
      if (gen == _gen && !_disposed) _lost();
      return;
    } on CanvasFail catch (e) {
      if (gen != _gen || _disposed) return;
      switch (e.word) {
        case 'offline':
          _lost();
        case 'no_link':
          _noLink = true;
          _lost();
        case 'not_found' || 'unsupported' || 'no_dir':
          // Deleted or renamed, or the device no longer can or no longer has the repo: look again.
          _refind = true;
          if (again) await _fetch(gen, again: false);
        case 'too_big':
          if (!_toldTooBig) {
            _toldTooBig = true;
            say(words().canvasFileTooBig);
          }
      }
      return;
    }
    if (gen != _gen || _disposed) return;
    final now = clock().millisecondsSinceEpoch ~/ 1000;
    final was = (_stale, _noLink, _status);
    _fetchedAt = now;
    _stale = false;
    _noLink = false;
    if (_bundle != null) _status = CanvasStatus.ready;
    if (got.bundle case final b?) {
      _bundle = b;
      _digest = got.digest;
      _status = CanvasStatus.ready;
      final c = index.cache(project);
      c.files[file] = CachedBundle(digest: got.digest, bundle: b, at: now);
      index.keep(project, c);
      _needDerive = true;
      _change();
    }
    if (was != (_stale, _noLink, _status)) _notify();
  }

  /// Finds the repo device and its canvases; true when the files can be asked for now.
  Future<bool> _locate(int gen) async {
    ({String device, ListReply list})? hit;
    var timedOut = false;
    try {
      hit = await index.find(project).timeout(timeout);
    } on TimeoutException {
      timedOut = true;
    }
    if (gen != _gen || _disposed) return false;
    if (hit == null) {
      _refind = true;
      final missed = index.missed(project);
      if (timedOut || !hubAlive() || missed == SummaryState.offline) {
        // Away: what was kept from it still draws.
        _device ??= index.cache(project).device;
        if (_bundle != null) {
          _stale = true;
          _status = CanvasStatus.ready;
        } else {
          _status = CanvasStatus.offline;
        }
      } else {
        // Every device answered and none has the repo (or its canvas table): nobody is away.
        _device = null;
        _stale = false;
        _status = missed == SummaryState.none ? CanvasStatus.empty : CanvasStatus.noRepo;
      }
      _notify();
      return false;
    }
    final list = hit.list;
    _device = hit.device;
    _canvasDir = list.canvasDir;
    _canvases = List.unmodifiable(list.canvases);
    final c = index.cache(project);
    if (c.device != hit.device || c.canvasDir != list.canvasDir || !listEquals(c.canvases, list.canvases)) {
      c.device = hit.device;
      c.canvasDir = list.canvasDir;
      c.canvases = List.of(list.canvases);
      c.files.removeWhere((k, _) => !list.canvases.contains(k));
      index.keep(project, c);
    }
    if (list.canvasDir == null || list.canvases.isEmpty) {
      // Looked at again, so a canvas made meanwhile shows; asked for whole when it comes back, even unchanged.
      _refind = true;
      _stale = false;
      _digest = null;
      _status = CanvasStatus.empty;
      _notify();
      return false;
    }
    _refind = false;
    if (!list.canvases.contains(_file)) {
      _reset(list.canvases.first);
      unawaited(_round());
      return false;
    }
    return true;
  }

  /// The repo device cannot be reached: what was kept still draws.
  void _lost() {
    _refind = true;
    if (_bundle != null) {
      _stale = true;
      _status = CanvasStatus.ready;
    } else {
      _status = CanvasStatus.offline;
    }
    _notify();
  }

  /// Another canvas: everything of the one before is dropped, including replies still on the way.
  void _reset(String file) {
    _gen++;
    _file = file;
    _example = null;
    _cooldown?.cancel();
    _cooldown = null;
    _pollTimer?.cancel();
    _pollTimer = null;
    _polling = _pollAgain = _busy = _changed = _needDerive = false;
    _stale = _noLink = _toldTooBig = _painted = false;
    _bundle = _base = _shown = null;
    _pictures.clear();
    _picturing = _picturesAgain = _picturesAll = false;
    _picturesOf = null;
    _digest = null;
    _fetchedAt = null;
    _status = CanvasStatus.finding;
    _fromCache();
    _notify();
  }

  /// Starts from the files kept for the current canvas, if any.
  void _fromCache() {
    final f = _file;
    final kept = f == null ? null : index.cache(project).files[f];
    if (kept == null) return;
    _bundle = kept.bundle;
    _digest = kept.digest;
    _fetchedAt = kept.at;
    _status = CanvasStatus.ready;
    _needDerive = true;
    _change();
  }

  // --- Showing ---

  /// Something changed: handled now when idle, else once at the end of this [merge].
  void _change() {
    _changed = true;
    if (_busy || _cooldown != null || _disposed) return;
    unawaited(_handle());
  }

  Future<void> _handle() async {
    final gen = _gen;
    _busy = true;
    _changed = false;
    try {
      await _step(gen);
    } finally {
      if (gen == _gen && !_disposed) {
        _busy = false;
        _cooldown = Timer(merge, () {
          _cooldown = null;
          if (_changed && !_disposed) unawaited(_handle());
        });
      }
    }
  }

  /// Derives when the files or the records changed (else only `live` did), puts `live` on, and sends the page the
  /// difference.
  Future<void> _step(int gen) async {
    var base = _base;
    final bundle = _bundle;
    if (_needDerive && bundle != null) {
      _needDerive = false;
      try {
        final r = await _serial(() => link.derive(
              bundle: bundle,
              records: records.of(project),
              scope: project,
              now: clock().millisecondsSinceEpoch ~/ 1000,
            ));
        if (gen != _gen || _disposed) return;
        base = _base = r.scene;
      } catch (e) {
        if (gen != _gen || _disposed) return;
        // The last scene stays; the next change or round tries again.
        _needDerive = true;
        debugPrint('rapp: canvas derive: $e');
      }
    }
    if (base == null) return;
    if (_example != null) {
      // The project has a canvas now: it replaces the example whole.
      _example = null;
      _painted = false;
    }
    final next = withLive(base, liveOf);
    final prev = _shown;
    _shown = next;
    _notify();
    if (!_ready) return;
    if (prev == null || !_painted) return _set();
    final Map<String, Object?> patch;
    try {
      patch = await _serial(() => link.diff(prev, next));
    } catch (e) {
      if (gen != _gen || _disposed) return;
      debugPrint('rapp: canvas diff: $e');
      return _set();
    }
    if (gen != _gen || _disposed) return;
    // A picture node that is new in this scene is read now, not at the next round.
    unawaited(_syncPictures());
    if (_emptyPatch(patch)) return;
    await _call(() => pane.patch(patch));
  }

  /// Hub calls one at a time (C9), each with its own [timeout].
  Future<T> _serial<T>(Future<T> Function() f) {
    final run = _hubChain.then((_) => f().timeout(timeout));
    _hubChain = run.then((_) {}, onError: (Object _) {});
    return run;
  }

  /// The whole current scene to the page, with every option (preflight P12).
  Future<void> _set() async {
    final s = _shown;
    if (s == null || !_ready) return;
    _painted = true;
    // An example is only looked at: its containers do not move.
    await _call(() => pane.set(s, CanvasOpts(theme: _theme(), drag: drag && _example == null, touch: touch)));
    // The page may be new (loaded again): it gets every picture again.
    unawaited(_syncPictures(all: true));
  }

  // --- Pictures (WIZ-261224-76) ---

  /// Reads the pictures of the scene's file nodes from the repo device, the way the canvas's files come (this computer's
  /// service, or the hub for another device), and gives the page those that changed (with [all], every one) in a patch's
  /// `images`: the type and the bytes, or the device's word for why not. Each is read again when the canvas's files
  /// change, and after [picturesLocal] or [picturesRemote]; one that could not be read, after [picturesRetry]. While the
  /// repo device is away, what was read stays.
  Future<void> _syncPictures({bool all = false}) async {
    if (_disposed) return;
    _picturesAll |= all;
    if (_picturing) {
      _picturesAgain = true;
      return;
    }
    _picturing = true;
    final gen = _gen;
    try {
      do {
        _picturesAgain = false;
        final every = _picturesAll;
        _picturesAll = false;
        await _readPictures(gen, every);
      } while (_picturesAgain && gen == _gen && !_disposed);
    } finally {
      if (gen == _gen) _picturing = false;
    }
  }

  Future<void> _readPictures(int gen, bool all) async {
    final wanted = _example == null ? picturePaths(_shown) : const <String>{};
    _pictures.removeWhere((k, _) => !wanted.contains(k));
    final out = <String, Object?>{};
    final digest = _digest;
    final filesChanged = digest != _picturesOf;
    for (final path in wanted) {
      final had = _pictures[path];
      final dev = _device;
      final now = clock();
      final again = had == null ||
          filesChanged ||
          now.difference(had.at) >= (had.error != null ? picturesRetry : (local ? picturesLocal : picturesRemote));
      _Picture? next;
      if (again && dev != null && !_stale) {
        try {
          next = _Picture(now, bytes: await link.projectFile(dev, project, path).timeout(timeout));
        } on TimeoutException {
          next = _Picture(now, error: 'offline');
        } on CanvasFail catch (e) {
          next = _Picture(now, error: e.word);
        } on Exception {
          next = _Picture(now, error: 'io');
        }
        if (gen != _gen || _disposed) return;
        // Away since it was read last: what was read stays.
        if (had?.bytes != null && (next.error == 'offline' || next.error == 'no_link')) next = had;
      } else if (had == null) {
        next = _Picture(now, error: dev == null ? 'no_dir' : 'offline');
      }
      if (next != null) {
        _pictures[path] = next;
        if (had == null || !next.same(had)) out[path] = next.answer(path);
      }
      if (all && !out.containsKey(path)) out[path] = _pictures[path]!.answer(path);
    }
    if (!_stale && _device != null) _picturesOf = digest;
    if (out.isEmpty || !_ready || !_painted || gen != _gen || _disposed) return;
    final seq = (_shown?['rapp'] as Map?)?['seq'];
    await _call(() => pane.patch({'v': 1, 'seq': seq is int ? seq : 0, 'images': out}));
  }

  Future<void> _call(Future<void> Function() f) async {
    if (_disposed) return;
    try {
      await f();
    } on PlatformException catch (e) {
      debugPrint('rapp: canvas pane: $e');
    }
  }

  void _onSessions() {
    final base = _base;
    if (base == null || _disposed) return;
    if (!mapEquals(_livesIn(_shown), _livesIn(withLive(base, liveOf)))) _change();
  }

  void _onEvent(CanvasEvent e) {
    if (_disposed) return;
    switch (e) {
      case CanvasReady():
        _ready = true;
        unawaited(_set());
      case CanvasDoUrl(:final url):
        switch (CanvasDo.parse(url)) {
          case CanvasDoOpen(:final node):
            _open(node);
          case CanvasDoPlace(:final node, :final r):
            if (!drag || _example != null) return;
            unawaited(place(node, r).then((w) {
              if (w != null && !_disposed) say(w);
            }));
          // A hold is the round table's (its own page listens); a project's canvas does nothing with it.
          case CanvasDoHold():
          case null:
            break;
        }
      default:
        break;
    }
  }

  /// A tap on node [id]: a working card's terminal, a card's report, a file, a link; anything else does nothing.
  void _open(String id) {
    final cb = onOpen;
    // An example's cards have no records and no sessions behind them.
    if (_example != null) return;
    final nodes = _shown?['nodes'];
    if (cb == null || nodes is! List) return;
    final n = nodes.whereType<Map>().where((n) => n['id'] == id).firstOrNull;
    if (n == null) return;
    final rapp = n['rapp'] is Map ? n['rapp'] as Map : const {};
    final live = rapp['live'];
    final ref = rapp['ref'];
    final s = sessionOf(ref is Map ? ref['session'] : null);
    if (live is Map && s != null) {
      final name = live['name'];
      return cb(OpenTerminal(s.device, s.term, name is String ? name : ''));
    }
    final record = rapp['record'];
    if (rapp['role'] == 'card' && record is String && record.isNotEmpty) {
      final r = records.of(project).where((r) => r['id'] == record).firstOrNull;
      return cb(OpenReport(CanvasReport(node: id, record: r, card: Map<String, Object?>.unmodifiable(n))));
    }
    if (n['type'] == 'file' && n['file'] is String) return cb(OpenFile(n['file'] as String));
    if (n['type'] == 'link' && n['url'] is String) return cb(OpenLink(n['url'] as String));
  }

  /// Why the repo device cannot be asked, for a line: the hub is gone, or the device is away.
  String _away(String? dev) {
    final w = words();
    if (_noLink || !hubAlive()) return w.canvasCantConnect;
    return awayWords(dev == null ? null : deviceName(dev), w);
  }

  String _when(int secs) => canvasTime(secs, clock());

  void _notify() {
    if (!_disposed) notifyListeners();
  }
}

/// [secs] as the page writes times (B5): `HH:MM` on [now]'s day, `MM-DD HH:MM` in its year, else
/// `YYYY-MM-DD HH:MM`.
String canvasTime(int secs, DateTime now) {
  final t = DateTime.fromMillisecondsSinceEpoch(secs * 1000);
  final here = now.toLocal();
  String two(int n) => n.toString().padLeft(2, '0');
  final hm = '${two(t.hour)}:${two(t.minute)}';
  if (t.year != here.year) return '${t.year}-${two(t.month)}-${two(t.day)} $hm';
  if (t.month != here.month || t.day != here.day) return '${two(t.month)}-${two(t.day)} $hm';
  return hm;
}

/// The device with the repo ([name]; null when it is not known) is away, in [words] (the app's language when not given).
String awayWords(String? name, [PhoneL10n? words]) {
  final w = words ?? phoneWordsNow;
  return name == null ? w.canvasRepoDeviceOffline : w.canvasDeviceOffline(name);
}

/// Each card's `live` by node id, as text.
Map<String, String> _livesIn(Map<String, Object?>? scene) {
  final nodes = scene?['nodes'];
  if (nodes is! List) return const {};
  return {
    for (final n in nodes)
      if (n is Map && n['rapp'] is Map && (n['rapp'] as Map)['live'] != null)
        '${n['id']}': jsonEncode((n['rapp'] as Map)['live']),
  };
}

/// Every list of [patch] is empty.
bool _emptyPatch(Map<String, Object?> patch) {
  for (final part in [patch['upsert'], patch['remove']]) {
    if (part is! Map) continue;
    for (final l in part.values) {
      if (l is List && l.isNotEmpty) return false;
    }
  }
  return true;
}

/// A path inside the repo: relative, no empty, `.` or `..` part, no backslash.
bool _inRepo(String path) =>
    path.isNotEmpty &&
    !path.startsWith('/') &&
    !path.contains(r'\') &&
    path.split('/').every((s) => s.isNotEmpty && s != '.' && s != '..');

/// What was last read of one picture: its bytes, or the word for why not, and when.
class _Picture {
  _Picture(this.at, {this.bytes, this.error});
  final DateTime at;
  final Uint8List? bytes;
  final String? error;

  bool same(_Picture o) => error == o.error && (identical(bytes, o.bytes) || (bytes != null && o.bytes != null && listEquals(bytes, o.bytes)));

  /// As the page takes it (images.ts `PictureAnswer`).
  Map<String, Object?> answer(String path) {
    final b = bytes;
    if (b == null) return {'error': error ?? 'io'};
    return {'type': pictureType(path)!, 'data': base64.encode(b)};
  }
}

/// The type a picture is sent to the page with, by its ending (images.ts): null when the path is not a picture's.
String? pictureType(String path) {
  final dot = path.lastIndexOf('.');
  if (dot < 0) return null;
  return switch (path.substring(dot + 1).toLowerCase()) {
    'svg' => 'image/svg+xml',
    'png' => 'image/png',
    'jpg' || 'jpeg' => 'image/jpeg',
    'webp' => 'image/webp',
    _ => null,
  };
}

/// The paths of [scene]'s file nodes that the page shows as pictures (images.ts `picturePath`): JSON Canvas file nodes
/// (not rApp's) whose path is a picture's, relative to the repo and inside it, and no address. What the page refuses is
/// never asked for.
Set<String> picturePaths(Map<String, Object?>? scene) {
  final nodes = scene?['nodes'];
  if (nodes is! List) return const {};
  final out = <String>{};
  for (final n in nodes) {
    if (n is! Map || n['type'] != 'file' || n['rapp'] != null) continue;
    final path = n['file'];
    if (path is! String || pictureType(path) == null || !_inRepo(path) || path.startsWith('~') || _scheme.hasMatch(path)) continue;
    out.add(path);
  }
  return out;
}

final _scheme = RegExp(r'^[A-Za-z][A-Za-z0-9+.-]*:');
