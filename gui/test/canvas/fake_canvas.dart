// Fakes for the canvas controller's tests: a [CanvasLink] whose derive makes one card per record and whose diff compares
// whole nodes, and a [CanvasPane] that keeps what it was told. Every call is noted with the time it came.
import 'dart:async';
import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:rapp/canvas/canvas_link.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/canvas/gather_records.dart';

/// One call to a fake: what, when, and its arguments.
typedef Call = ({String op, Duration at, List<Object?> args});

/// A package whose source is [path] with container `c1` and [nodes].
Map<String, Object?> bundleOf(String path, {List<Map<String, Object?>> nodes = const []}) => {
      'source': {
        'path': path,
        'text': jsonEncode({
          'nodes': [
            {'id': 'c1', 'type': 'group', 'x': 0, 'y': 0, 'width': 1200, 'height': 300, 'rapp': {'v': 1, 'role': 'frame'}},
            ...nodes,
          ],
          'edges': [],
        }),
      },
      'templates': {},
      'files': {},
    };

/// A record of project `p`; [session] is its `ref.session`.
Map<String, Object?> recordOf(String id, int seq, {int at = 100, String? session}) => {
      'id': id,
      'seq': seq,
      'at': at,
      'scope': 'p',
      'kind': 'task',
      'title': id,
      if (session != null) 'ref': {'session': session},
    };

class FakeCanvasLink implements CanvasLink {
  FakeCanvasLink(this.elapsed);
  final Duration Function() elapsed;

  @override
  String? localId;
  final up = <String>{};

  /// By device: a [ListReply] or the [CanvasFail] it throws; a device not here says no_dir.
  final lists = <String, Object>{};

  /// By canvas file: its digest and package now.
  final canvases = <String, ({String digest, Map<String, Object?> bundle})>{};

  /// By device: what its files calls throw instead.
  final filesFail = <String, CanvasFail>{};

  /// What place throws; null: it writes.
  CanvasFail? placeFail;

  /// What projectFile throws; null: it gives the file.
  CanvasFail? projectFileFail;

  /// By path: the bytes projectFile gives, or the [CanvasFail] it throws; a path not here is `# <path>`.
  final projectFiles = <String, Object>{};
  final calls = <Call>[];

  /// While set, a files (derive) call waits for it.
  Completer<void>? filesGate, deriveGate;

  List<Call> of(String op) => [for (final c in calls) if (c.op == op) c];

  @override
  bool online(String device) => device == localId || up.contains(device);

  @override
  Future<ListReply> list(String device, String project) async {
    calls.add((op: 'list', at: elapsed(), args: [device, project]));
    final r = lists[device] ?? const CanvasFail('no_dir');
    if (r is CanvasFail) throw r;
    return r as ListReply;
  }

  @override
  Future<FilesReply> files(String device, String project, String file, {String? digest}) async {
    calls.add((op: 'files', at: elapsed(), args: [device, project, file, digest]));
    final gate = filesGate;
    if (gate != null) await gate.future;
    if (filesFail[device] case final f?) throw f;
    final c = canvases[file];
    if (c == null) throw const CanvasFail('not_found');
    return FilesReply(c.digest, c.digest == digest ? null : c.bundle);
  }

  @override
  Future<Uint8List> projectFile(String device, String project, String path) async {
    calls.add((op: 'projectFile', at: elapsed(), args: [device, project, path]));
    if (projectFileFail case final f?) throw f;
    switch (projectFiles[path]) {
      case final CanvasFail f:
        throw f;
      case final Uint8List b:
        return b;
    }
    return Uint8List.fromList(utf8.encode('# $path'));
  }

  @override
  Future<String> place(String device, String project, String file, String node, CanvasRect r) async {
    calls.add((op: 'place', at: elapsed(), args: [device, project, file, node, r.x, r.y, r.width, r.height]));
    if (placeFail case final f?) throw f;
    return 'placed';
  }

  @override
  Future<({Map<String, Object?> scene, List<Map<String, Object?>> problems})> derive({
    required Map<String, Object?> bundle,
    required List<Map<String, Object?>> records,
    required String scope,
    required int now,
  }) async {
    calls.add((op: 'derive', at: elapsed(), args: [scope, now, records.length]));
    final gate = deriveGate;
    if (gate != null) await gate.future;
    final source = bundle['source'] as Map;
    final doc = jsonDecode(source['text'] as String) as Map;
    return (
      scene: <String, Object?>{
        'nodes': <Object?>[
          ...doc['nodes'] as List,
          for (final r in records)
            {
              'id': 'c1/r/${r['id']}',
              'type': 'text',
              'text': r['title'],
              'x': 10,
              'y': (r['seq'] as int) * 10,
              'width': 200,
              'height': 60,
              'rapp': {
                'v': 1,
                'role': 'card',
                'frame': 'c1',
                'record': r['id'],
                'ref': ?r['ref'],
                'data': {'at': r['at']},
              },
            },
        ],
        'edges': <Object?>[],
        'rapp': {'v': 1, 'kind': 'scene', 'from': source['path']},
      },
      problems: const <Map<String, Object?>>[],
    );
  }

  int _seq = 0;

  @override
  Future<Map<String, Object?>> diff(Map<String, Object?> prev, Map<String, Object?> next) async {
    calls.add((op: 'diff', at: elapsed(), args: const []));
    Map<String, String> byId(Map<String, Object?> s) =>
        {for (final n in s['nodes'] as List) (n as Map)['id'] as String: jsonEncode(n)};
    final a = byId(prev), b = byId(next);
    return {
      'v': 1,
      'seq': ++_seq,
      'upsert': {
        'nodes': [for (final n in next['nodes'] as List) if (a[(n as Map)['id']] != b[n['id']]) n],
        'edges': <Object?>[],
      },
      'remove': {
        'nodes': [for (final id in a.keys) if (!b.containsKey(id)) id],
        'edges': <Object?>[],
      },
    };
  }
}

/// Records kept by hand; [change] says project [project] changed.
class FakeRecords extends GatherRecords {
  FakeRecords(String dir) : super(localDir: dir);
  final byProject = <String, List<Map<String, Object?>>>{};
  final watching = <String, int>{};
  bool has = true, linked = true;
  final _changes = StreamController<String>.broadcast();

  void add(Map<String, Object?> r, {String project = 'p'}) {
    (byProject[project] ??= []).add(r);
    _changes.add(project);
  }

  @override
  List<Map<String, Object?>> of(String project) => List.unmodifiable(byProject[project] ?? const []);

  @override
  bool get supported => linked && has;

  @override
  bool get attached => linked;

  @override
  void watch(String project) => watching[project] = (watching[project] ?? 0) + 1;

  @override
  void unwatch(String project) {
    final n = (watching[project] ?? 0) - 1;
    n > 0 ? watching[project] = n : watching.remove(project);
  }

  @override
  Stream<String> get changed => _changes.stream;
}

class FakePane implements CanvasPane {
  FakePane(this.elapsed);
  final Duration Function() elapsed;
  final _events = StreamController<CanvasEvent>.broadcast();
  final sets = <({Map<String, Object?> scene, CanvasOpts opts, Duration at})>[];
  final patches = <({Map<String, Object?> patch, Duration at})>[];
  final themes = <Map<String, String>>[];

  /// Every call, by name.
  final calls = <String>[];

  /// The calls throw, as a channel with no web view behind it does.
  bool broken = false;

  /// What select and detach were called with.
  final selects = <String?>[];
  final detachTitles = <String>[];

  @override
  bool detached = false;

  @override
  CanvasFailed? failed;

  void emit(CanvasEvent e) {
    if (e is CanvasDetached) detached = e.detached;
    if (e is CanvasWindowClosed) detached = false;
    if (e is CanvasFailed) failed = e;
    if (e is CanvasReady) failed = null;
    _events.add(e);
  }

  void _note(String what) {
    calls.add(what);
    if (broken) throw PlatformException(code: 'gone');
  }

  @override
  Widget view() => const SizedBox(key: Key('fake-pane'));

  @override
  Stream<CanvasEvent> get events => _events.stream;

  @override
  Future<void> set(Map<String, Object?> scene, CanvasOpts opts) async {
    _note('set');
    sets.add((scene: scene, opts: opts, at: elapsed()));
  }

  @override
  Future<void> patch(Map<String, Object?> p) async {
    _note('patch');
    patches.add((patch: p, at: elapsed()));
  }

  @override
  Future<void> theme(Map<String, String> t) async {
    _note('theme');
    themes.add(t);
  }

  @override
  Future<void> fit() async => _note('fit');

  @override
  Future<void> select(String? node) async {
    selects.add(node);
    _note('select');
  }

  @override
  bool canDetach = false;

  @override
  Future<void> detach(String title) async {
    detachTitles.add(title);
    _note('detach');
  }

  @override
  Future<void> attach() async => _note('attach');

  @override
  Future<void> raise() async => _note('raise');

  @override
  Future<void> showMain() async => _note('showMain');

  @override
  Future<void> close() async {
    _note('close');
    await _events.close();
  }
}

/// The ids of a scene's or a patch list's nodes.
List<String> idsOf(Object? nodes) => [for (final n in nodes as List) (n as Map)['id'] as String];
