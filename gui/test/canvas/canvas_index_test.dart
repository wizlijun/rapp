import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:fake_async/fake_async.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_index.dart';
import 'package:rapp/canvas/canvas_link.dart';
import 'package:rapp/canvas/gather_records.dart';
import 'package:rapp/ui/workspace_store.dart';

/// Devices that are up or not, and what each answers; every call noted.
class FakeLink implements CanvasLink {
  @override
  String? localId;
  final up = <String>{};

  /// By device: a [ListReply] or the [CanvasFail] it throws; a device not here says no_dir.
  final lists = <String, Object>{};

  /// By device: the [FilesReply]s (or [CanvasFail]s) it gives, in order; the last one again when they run out.
  final filesBy = <String, List<Object>>{};
  final calls = <String>[];

  /// While set, a files call waits for it.
  Completer<void>? gate;

  @override
  bool online(String device) => device == localId || up.contains(device);

  @override
  Future<ListReply> list(String device, String project) async {
    calls.add('list $device $project');
    final r = lists[device] ?? const CanvasFail('no_dir');
    if (r is CanvasFail) throw r;
    return r as ListReply;
  }

  @override
  Future<FilesReply> files(String device, String project, String file, {String? digest}) async {
    calls.add('files $device $project $file ${digest ?? '-'}');
    final l = filesBy[device] ?? [const CanvasFail('not_found')];
    final r = l.length > 1 ? l.removeAt(0) : l.first;
    await gate?.future;
    if (r is Exception) throw r;
    return r as FilesReply;
  }

  @override
  Future<Uint8List> projectFile(String device, String project, String path) => throw UnimplementedError();

  @override
  Future<String> place(String device, String project, String file, String node, CanvasRect r) => throw UnimplementedError();

  @override
  Future<({Map<String, Object?> scene, List<Map<String, Object?>> problems})> derive({
    required Map<String, Object?> bundle,
    required List<Map<String, Object?>> records,
    required String scope,
    required int now,
  }) =>
      throw UnimplementedError();

  @override
  Future<Map<String, Object?>> diff(Map<String, Object?> prev, Map<String, Object?> next) => throw UnimplementedError();
}

/// Counts watches; [latestAt] is every project's newest card.
class FakeRecords extends GatherRecords {
  FakeRecords(String dir) : super(localDir: dir);
  final watching = <String, int>{};
  int? latestAt;
  final _changes = StreamController<String>.broadcast();

  @override
  void watch(String project) => watching[project] = (watching[project] ?? 0) + 1;

  @override
  void unwatch(String project) {
    final n = (watching[project] ?? 0) - 1;
    n > 0 ? watching[project] = n : watching.remove(project);
  }

  @override
  int? latest(String project) => latestAt;

  @override
  Stream<String> get changed => _changes.stream;

  void change(String project) => _changes.add(project);
}

/// A canvas source with [frames] containers and one card.
Map<String, Object?> bundle(int frames, {String file = 'canvas/进度.canvas'}) => {
      'source': {
        'path': file,
        'text': jsonEncode({
          'nodes': [
            for (var i = 0; i < frames; i++)
              {'id': 'f$i', 'type': 'group', 'x': 0, 'y': 0, 'width': 10, 'height': 10, 'rapp': {'v': 1, 'role': 'frame'}},
            {'id': 'c', 'type': 'text', 'text': '', 'x': 0, 'y': 0, 'width': 1, 'height': 1, 'rapp': {'v': 1, 'role': 'card', 'frame': 'f0'}},
          ],
          'edges': [],
        }),
      },
      'templates': {},
      'files': {},
    };

int lists(FakeLink link) => link.calls.where((c) => c.startsWith('list')).length;

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('canvas_index_'));
  tearDown(() => tmp.deleteSync(recursive: true));

  CanvasIndex make(FakeLink link, GatherRecords records, List<Project> projects,
          {Map<String, List<String>> context = const {}, DateTime Function()? clock}) =>
      CanvasIndex(
        link: link,
        records: records,
        localDir: tmp.path,
        context: () async => context,
        projects: () => projects,
        clock: clock ?? DateTime.now,
      );

  test('contextDevicesOf reads string ids only', () {
    final m = contextDevicesOf({
      'v': 1,
      'projects': {
        'a': {'repo': 'r', 'devices': ['1', 2, '3']},
        'b': {'devices': 'x'},
      },
    });
    expect(m['a'], ['1', '3']);
    expect(m['b'] ?? const <String>[], isEmpty);
    expect(contextDevicesOf(null), isEmpty);
    expect(contextDevicesOf([]), isEmpty);
    expect(contextDevicesOf({'projects': []}), isEmpty);
  });

  test('candidates put this device first then context then tags without repeats', () {
    expect(repoCandidates(project: 'p', localId: 'm', context: {'p': ['x', 'm']}, tagged: ['y', 'x']), ['m', 'x', 'y']);
    expect(repoCandidates(project: 'p', context: {'p': ['x', 'm']}, tagged: ['y', 'x']), ['x', 'm', 'y']);
    expect(repoCandidates(project: 'p', context: {'q': ['x']}, tagged: []), isEmpty);
  });

  test('the device the canvases came from goes after context and before tags', () {
    expect(repoCandidates(project: 'p', localId: 'm', context: {'p': ['x']}, cached: 'c', tagged: ['y', 'c']), ['m', 'x', 'c', 'y']);
    expect(repoCandidates(project: 'p', context: {}, cached: 'c', tagged: []), ['c']);
    expect(repoCandidates(project: 'p', context: {'p': ['c']}, cached: 'c', tagged: []), ['c']);
  });

  test('with the center away, an untagged project is still found on the device it came from', () async {
    final link = FakeLink()
      ..up.add('w')
      ..lists['w'] = const ListReply('canvas/', ['canvas/进度.canvas'])
      ..filesBy['w'] = [FilesReply('d1', bundle(3))];
    final projects = [Project('p', 'P')];
    final first = make(link, FakeRecords(tmp.path), projects, context: {'p': ['w']});
    await first.refresh();
    expect(first.cache('p').device, 'w');
    first.stop();

    // A restart while the center service cannot be reached: no `context`, and nothing tagged.
    link.calls.clear();
    final index = make(link, FakeRecords(tmp.path), projects);
    index.start();
    await index.refresh();
    expect(link.calls.first, 'list w p');
    expect(index.of('p')!.state, SummaryState.ready);
    expect((await index.find('p'))?.device, 'w');
    index.stop();
  });

  test('canvasName drops the directory and the extension', () {
    expect(canvasName('canvas/进度.canvas'), '进度');
    expect(canvasName('发布.canvas'), '发布');
  });

  test('an offline device is skipped and no_dir falls through', () async {
    final link = FakeLink()
      ..up.addAll(['y', 'z', 'w'])
      ..lists['y'] = const CanvasFail('no_dir')
      ..lists['z'] = const CanvasFail('unsupported')
      ..lists['w'] = const ListReply('canvas/', ['canvas/进度.canvas']);
    final records = FakeRecords(tmp.path);
    final index = make(link, records, [Project('p', 'P', null, false, ['z', 'w'])], context: {'p': ['x', 'y']});
    final hit = await index.find('p');
    expect(hit?.device, 'w');
    expect(hit?.list.canvases, ['canvas/进度.canvas']);
    expect(link.calls, ['list y p', 'list z p', 'list w p']);
  });

  test('summary words come from the first canvas and the records', () async {
    final link = FakeLink()
      ..up.add('w')
      ..lists['w'] = const ListReply('canvas/', ['canvas/进度.canvas', 'canvas/发布.canvas'])
      ..filesBy['w'] = [FilesReply('d1', bundle(3))];
    final records = FakeRecords(tmp.path)..latestAt = 1797164000;
    final index = make(link, records, [Project('p', 'P', null, false, ['w'])]);
    await index.refresh();
    final s = index.of('p')!;
    expect(s.state, SummaryState.ready);
    expect(s.device, 'w');
    expect(s.canvases, ['canvas/进度.canvas', 'canvas/发布.canvas']);
    expect(s.frames, 3);
    expect(s.latest, 1797164000);
    expect(link.calls, ['list w p', 'files w p canvas/进度.canvas -']);
    expect(records.watching, {'p': 1});

    // A second refresh does not watch again; a newer record moves latest.
    var told = 0;
    index.addListener(() => told++);
    await index.refresh();
    expect(records.watching, {'p': 1});
    records.latestAt = 1797165000;
    records.change('p');
    await Future<void>.delayed(Duration.zero);
    expect(index.of('p')!.latest, 1797165000);
    expect(told, greaterThan(0));

    // The canvases gone: no more watching.
    link.lists['w'] = const ListReply('canvas/', []);
    await index.refresh();
    expect(index.of('p')!.state, SummaryState.none);
    expect(records.watching, isEmpty);
  });

  test('withCanvases lists only projects with canvases', () async {
    final link = FakeLink()
      ..up.addAll(['w', 'v'])
      ..lists['w'] = const ListReply('canvas/', ['canvas/进度.canvas'])
      ..filesBy['w'] = [FilesReply('d1', bundle(2))]
      ..lists['v'] = const ListReply(null, []);
    final records = FakeRecords(tmp.path);
    final index = make(link, records, [
      Project('r', 'R', null, false, []),
      Project('q', 'Q', null, false, ['v']),
      Project('p', 'P', null, false, ['w']),
    ]);
    await index.refresh();
    expect(index.of('q')!.state, SummaryState.none);
    expect(index.of('r')!.state, SummaryState.noRepo);
    expect(index.withCanvases.map((s) => s.project), ['p']);
  });

  test('bad_table alone is an empty canvas, an offline candidate is offline', () async {
    final link = FakeLink()
      ..up.add('t')
      ..lists['t'] = const CanvasFail('bad_table');
    final index = make(link, FakeRecords(tmp.path), [
      Project('p', 'P', null, false, ['t']),
      Project('q', 'Q', null, false, ['x']),
    ]);
    await index.refresh();
    expect(index.of('p')!.state, SummaryState.none);
    expect(index.of('q')!.state, SummaryState.offline);
    expect(index.of('q')!.canvases, isEmpty);
  });

  test('cache survives a restart and an offline device', () async {
    final link = FakeLink()
      ..up.add('w')
      ..lists['w'] = const ListReply('canvas/', ['canvas/进度.canvas'])
      ..filesBy['w'] = [FilesReply('d1', bundle(3))];
    final projects = [Project('p', 'P', null, false, ['w'])];
    final first = make(link, FakeRecords(tmp.path), projects, clock: () => DateTime.fromMillisecondsSinceEpoch(1797164000 * 1000));
    await first.refresh();
    first.stop();

    final down = FakeLink();
    final records = FakeRecords(tmp.path);
    final index = make(down, records, projects);
    index.start();
    expect(index.of('p')!.canvases, ['canvas/进度.canvas'], reason: 'there at start, from disk');
    await index.refresh();
    expect(index.of('p')!.state, SummaryState.ready, reason: 'w not seen yet this run: the kept summary stays');
    // Seen, then away.
    down
      ..up.add('w')
      ..lists['w'] = const CanvasFail('offline');
    await index.refresh();
    final s = index.of('p')!;
    expect(s.state, SummaryState.offline);
    expect(index.withCanvases.map((s) => s.project), ['p'], reason: 'kept canvases are still listed (D27)');
    expect(s.device, 'w');
    expect(s.canvases, ['canvas/进度.canvas']);
    expect(s.frames, 3);
    final c = index.cache('p');
    expect(c.device, 'w');
    expect(c.canvasDir, 'canvas/');
    expect(c.files['canvas/进度.canvas']!.bundle, bundle(3));
    expect(c.files['canvas/进度.canvas']!.digest, 'd1');
    expect(c.files['canvas/进度.canvas']!.at, 1797164000);
    expect(records.watching, {'p': 1});
    index.stop();
    expect(records.watching, isEmpty);
  });

  test('unchanged files keep the bundle', () async {
    var now = DateTime.fromMillisecondsSinceEpoch(1797164000 * 1000);
    final link = FakeLink()
      ..up.add('w')
      ..lists['w'] = const ListReply('canvas/', ['canvas/进度.canvas'])
      ..filesBy['w'] = [FilesReply('d1', bundle(3)), const FilesReply('d1', null)];
    final index = make(link, FakeRecords(tmp.path), [Project('p', 'P', null, false, ['w'])], clock: () => now);
    await index.refresh();
    final kept = File('${tmp.path}/canvas-cache/p.json');
    expect(kept.existsSync(), isTrue);
    kept.deleteSync();
    now = now.add(const Duration(seconds: 90));
    await index.refresh();
    expect(link.calls.last, 'files w p canvas/进度.canvas d1');
    expect(kept.existsSync(), isFalse, reason: 'nothing changed: nothing written');
    final f = index.cache('p').files['canvas/进度.canvas']!;
    expect(f.bundle, bundle(3));
    expect(f.at, 1797164090);
  });

  test('keep stores what it is given', () async {
    final index = make(FakeLink(), FakeRecords(tmp.path), [Project('p', 'P')]);
    index.keep('p', CanvasCache(device: 'w', canvasDir: 'canvas/', canvases: ['canvas/a.canvas'], files: {
      'canvas/a.canvas': CachedBundle(digest: 'd', bundle: bundle(1), at: 5),
    }));
    final again = make(FakeLink(), FakeRecords(tmp.path), [Project('p', 'P')]);
    again.start();
    addTearDown(again.stop);
    expect(again.cache('p').files['canvas/a.canvas']!.digest, 'd');
    expect(again.of('p')!.frames, 1);
  });

  test("a kept summary waits for this computer's id", () async {
    final link = FakeLink();
    final projects = [Project('p', 'P')];
    make(link, FakeRecords(tmp.path), projects).keep('p', CanvasCache(device: 'm', canvasDir: 'canvas/', canvases: [
      'canvas/a.canvas',
    ], files: {'canvas/a.canvas': CachedBundle(digest: 'd', bundle: bundle(2), at: 5)}));
    final index = make(link, FakeRecords(tmp.path), projects);
    index.start();
    addTearDown(index.stop);
    await index.refresh();
    expect(index.of('p')!.state, SummaryState.ready);
    expect(index.of('p')!.frames, 2);
    link
      ..localId = 'm'
      ..lists['m'] = const ListReply('canvas/', ['canvas/a.canvas'])
      ..filesBy['m'] = [const FilesReply('d', null)];
    await index.refresh();
    expect(link.calls.last, 'files m p canvas/a.canvas d');
    expect(index.of('p')!.state, SummaryState.ready);
  });

  test('refreshSoon waits for things to settle, and only once started', () {
    fakeAsync((fa) {
      final link = FakeLink()
        ..up.add('w')
        ..lists['w'] = const ListReply('canvas/', []);
      final index = make(link, FakeRecords(tmp.path), [Project('p', 'P', null, false, ['w'])]);
      index.refreshSoon();
      fa.elapse(const Duration(seconds: 10));
      expect(lists(link), 0);
      index.start();
      fa.flushMicrotasks();
      expect(lists(link), 1);
      index.refreshSoon();
      fa.elapse(const Duration(seconds: 1));
      index.refreshSoon();
      fa.elapse(const Duration(milliseconds: 1500));
      expect(lists(link), 1);
      fa.elapse(const Duration(seconds: 1));
      expect(lists(link), 2);
      index.stop();
    });
  });

  test('no_dir from the device it came from forgets that device', () async {
    final link = FakeLink()
      ..up.add('w')
      ..lists['w'] = const ListReply('canvas/', ['canvas/进度.canvas'])
      ..filesBy['w'] = [FilesReply('d1', bundle(3))];
    final index = make(link, FakeRecords(tmp.path), [Project('p', 'P', null, false, ['w'])]);
    await index.refresh();
    link.lists['w'] = const CanvasFail('no_dir');
    await index.refresh();
    expect(index.cache('p').device, isNull);
    expect(index.of('p')!.state, SummaryState.noRepo);
    expect(index.withCanvases, isEmpty);
  });

  test('a keep while the files come is not written over', () async {
    final link = FakeLink()
      ..up.add('w')
      ..lists['w'] = const ListReply('canvas/', ['canvas/进度.canvas'])
      ..filesBy['w'] = [FilesReply('d1', bundle(3))]
      ..gate = Completer<void>();
    final index = make(link, FakeRecords(tmp.path), [Project('p', 'P', null, false, ['w'])]);
    final done = index.refresh();
    await Future<void>.delayed(Duration.zero);
    expect(link.calls.last, startsWith('files'));
    index.keep('p', CanvasCache(device: 'w', canvasDir: 'canvas/', canvases: ['canvas/进度.canvas'], files: {
      'canvas/进度.canvas': CachedBundle(digest: 'k', bundle: bundle(1), at: 9),
    }));
    link.gate!.complete();
    await done;
    expect(index.cache('p').files['canvas/进度.canvas']!.digest, 'k');
    expect(index.of('p')!.frames, 1);
  });

  test('any failure fetching the files keeps the summary', () async {
    final link = FakeLink()
      ..up.add('w')
      ..lists['w'] = const ListReply('canvas/', ['canvas/进度.canvas'])
      ..filesBy['w'] = [Exception('boom')];
    final index = make(link, FakeRecords(tmp.path), [Project('p', 'P', null, false, ['w'])]);
    await index.refresh();
    expect(index.of('p')!.state, SummaryState.ready);
    expect(index.of('p')!.frames, 0);
  });

  test('refreshes every 60 s', () {
    fakeAsync((fa) {
      final link = FakeLink()
        ..up.add('w')
        ..lists['w'] = const ListReply('canvas/', []);
      final index = make(link, FakeRecords(tmp.path), [Project('p', 'P', null, false, ['w'])]);
      index.start();
      fa.flushMicrotasks();
      expect(lists(link), 1);
      fa.elapse(const Duration(seconds: 59));
      expect(lists(link), 1);
      fa.elapse(const Duration(seconds: 2));
      expect(lists(link), 2);
      index.stop();
      fa.elapse(const Duration(seconds: 120));
      expect(lists(link), 2);
    });
  });
}
