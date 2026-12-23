import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:fake_async/fake_async.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_controller.dart';
import 'package:rapp/canvas/canvas_index.dart';
import 'package:rapp/canvas/canvas_link.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/canvas/live.dart';
import 'package:rapp/ui/workspace_store.dart';

import 'fake_canvas.dart';

const progress = 'canvas/进度.canvas';
const release = 'canvas/发布.canvas';

/// 09:40 on the day of the tests; the cache was confirmed at 09:30.
final start = DateTime(2026, 12, 14, 9, 40);
int secs(DateTime t) => t.millisecondsSinceEpoch ~/ 1000;
final cachedAt = secs(DateTime(2026, 12, 14, 9, 30));

class Sessions extends ChangeNotifier {
  void ping() => notifyListeners();
}

CanvasLive live(String state, {String name = '修 bug'}) =>
    CanvasLive(state: state, name: name, word: state == 'blocked' ? '等确认' : '在干活', device: 'mini-mac');

/// One project `p` (「rapp」) whose repo is on d1 (「mini-mac」), the `context` device for it.
class Rig {
  Rig(this.async, this.dir, {String? local, Set<String> up = const {'d1'}}) {
    Duration elapsed() => async?.elapsed ?? Duration.zero;
    link = FakeCanvasLink(elapsed)
      ..localId = local
      ..up.addAll(up)
      ..lists['d1'] = const ListReply('canvas/', [progress, release]);
    records = FakeRecords(dir);
    index = CanvasIndex(
      link: link,
      records: records,
      localDir: dir,
      context: () async => {
        'p': ['d1'],
      },
      projects: () => [Project('p', 'rapp')],
    );
    pane = FakePane(elapsed);
  }

  /// Null in a test that runs in real time.
  final FakeAsync? async;
  final String dir;
  late final FakeCanvasLink link;
  late final FakeRecords records;
  late final CanvasIndex index;
  late final FakePane pane;
  final lives = <String, CanvasLive>{};
  final sessions = Sessions();
  final said = <String>[];
  final opened = <CanvasOpen>[];
  bool hubAlive = true;

  DateTime now() => start.add(async?.elapsed ?? Duration.zero);

  void canvas(String file, Map<String, Object?> bundle, {String digest = 'v1'}) =>
      link.canvases[file] = (digest: digest, bundle: bundle);

  void cache(String file, Map<String, Object?> bundle, {String digest = 'v0'}) => index.keep(
        'p',
        CanvasCache(
          device: 'd1',
          canvasDir: 'canvas/',
          canvases: [progress, release],
          files: {file: CachedBundle(digest: digest, bundle: bundle, at: cachedAt)},
        ),
      );

  CanvasController make({String? file, bool drag = true, bool touch = false}) {
    final c = CanvasController(
      project: 'p',
      projectName: 'rapp',
      file: file,
      link: link,
      records: records,
      index: index,
      liveOf: (d, t) => lives['$d/$t'],
      sessions: sessions,
      pane: pane,
      drag: drag,
      touch: touch,
      theme: () => const {'bg': '#000000'},
      deviceName: (id) => const {'d1': 'mini-mac', 'd2': 'pad'}[id] ?? id,
      say: said.add,
      clock: now,
      hubAlive: () => hubAlive,
    );
    c.onOpen = opened.add;
    return c;
  }

  /// Made, the page ready, opened, and [settle] later.
  CanvasController opened_({String? file, bool drag = true, Duration settle = const Duration(seconds: 5)}) {
    final c = make(file: file, drag: drag);
    pane.emit(const CanvasReady());
    unawaited(c.open());
    async!.elapse(settle);
    return c;
  }
}

/// Keeps the controller's log lines out of the test output.
void quiet() {
  final was = debugPrint;
  debugPrint = (String? message, {int? wrapWidth}) {};
  addTearDown(() => debugPrint = was);
}

List<Map<String, Object?>> nodesOf(Map<String, Object?>? scene) =>
    [for (final n in scene!['nodes'] as List) (n as Map).cast<String, Object?>()];

Map<String, Object?> nodeOf(Map<String, Object?>? scene, String id) => nodesOf(scene).firstWhere((n) => n['id'] == id);

Map<String, Object?>? liveIn(Map<String, Object?> node) => (node['rapp'] as Map)['live'] as Map<String, Object?>?;

List<String> cardIds(Map<String, Object?>? scene) => [
      for (final n in nodesOf(scene))
        if ((n['rapp'] as Map?)?['role'] == 'card') n['id'] as String,
    ];

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('canvas_controller_'));
  tearDown(() => tmp.deleteSync(recursive: true));

  final n2 = <String, Object?>{'id': 'n2', 'type': 'text', 'text': '新', 'x': 0, 'y': 400, 'width': 10, 'height': 10};

  test('opens from the cache at once then from the repo device', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.cache(progress, bundleOf(progress));
      r.canvas(progress, bundleOf(progress, nodes: [n2]));
      r.records.byProject['p'] = [recordOf('a', 1)];
      final c = r.opened_();
      expect(r.pane.sets, hasLength(1));
      expect(idsOf(r.pane.sets.first.scene['nodes']), ['c1', 'c1/r/a'], reason: 'the cached files first');
      expect(r.pane.patches, hasLength(1));
      expect(idsOf((r.pane.patches.first.patch['upsert'] as Map)['nodes']), ['n2']);
      expect(c.status, CanvasStatus.ready);
      expect(c.stale, isFalse);
      expect(r.link.of('derive').first.args[1], secs(start), reason: 'now goes in seconds (P2)');
      expect(r.index.cache('p').files[progress]?.digest, 'v1', reason: 'the new files are kept');
      c.dispose();
    });
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress, nodes: [n2]));
      final c = r.opened_(file: progress);
      expect(r.pane.sets, hasLength(1));
      expect(idsOf(r.pane.sets.first.scene['nodes']), ['c1', 'n2']);
      expect(r.pane.patches, isEmpty);
      expect(r.pane.sets.first.opts.toJson(), {
        'theme': {'bg': '#000000'},
        'drag': true,
        'touch': false,
      });
      c.dispose();
    });
  });

  test('events are heard from the time the controller is made', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      final c = r.make();
      // The page loads before the view is even placed, and the shell never says ready again.
      r.pane.emit(const CanvasReady());
      async.flushMicrotasks();
      unawaited(c.open());
      async.elapse(const Duration(seconds: 2));
      expect(r.pane.sets, hasLength(1));
      c.dispose();
    });
  });

  test('a new record shows within 3 s and moves nothing else', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      r.records.byProject['p'] = [recordOf('a', 1)];
      final c = r.opened_();
      final before = r.pane.patches.length;
      r.records.add(recordOf('b', 2));
      async.elapse(const Duration(seconds: 3));
      final got = r.pane.patches.sublist(before);
      expect(got, hasLength(1));
      expect(idsOf((got.single.patch['upsert'] as Map)['nodes']), ['c1/r/b']);
      expect((got.single.patch['remove'] as Map)['nodes'], isEmpty);
      c.dispose();
    });
  });

  test('a burst of records is merged into one patch a second', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      final c = r.opened_();
      final derives = r.link.of('derive').length;
      final patches = r.pane.patches.length;
      for (var i = 0; i < 50; i++) {
        r.records.add(recordOf('b$i', 10 + i));
        async.elapse(const Duration(milliseconds: 40));
      }
      async.elapse(const Duration(seconds: 3));
      expect(r.link.of('derive').length - derives, lessThanOrEqualTo(3));
      final at = [for (final p in r.pane.patches.sublist(patches)) p.at];
      expect(at, isNotEmpty);
      for (var i = 1; i < at.length; i++) {
        expect(at[i] - at[i - 1], greaterThanOrEqualTo(const Duration(seconds: 1)));
      }
      expect(cardIds(c.shown).toSet(), {for (var i = 0; i < 50; i++) 'c1/r/b$i'});
      c.dispose();
    });
  });

  test('a state change patches only that card\'s live', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      r.records.byProject['p'] = [
        recordOf('a', 1, session: 'd1/term:pty:1'),
        recordOf('b', 2, session: 'd1/term:pty:2'),
      ];
      r.lives['d1/term:pty:1'] = live('working');
      r.lives['d1/term:pty:2'] = live('working', name: '写文档');
      final c = r.opened_();
      final was = nodeOf(c.shown, 'c1/r/a');
      expect(liveIn(was)?['state'], 'working');
      final derives = r.link.of('derive').length;
      final patches = r.pane.patches.length;
      r.lives['d1/term:pty:1'] = live('blocked');
      r.sessions.ping();
      async.elapse(const Duration(seconds: 3));
      final got = r.pane.patches.sublist(patches);
      expect(got, hasLength(1));
      final up = (got.single.patch['upsert'] as Map)['nodes'] as List;
      expect(idsOf(up), ['c1/r/a']);
      final node = (up.single as Map).cast<String, Object?>();
      expect(liveIn(node)?['state'], 'blocked');
      expect((node['x'], node['y']), (was['x'], was['y']));
      expect(r.link.of('derive').length, derives, reason: 'only live changed: no derive');

      // Nothing new: no patch.
      r.sessions.ping();
      async.elapse(const Duration(seconds: 3));
      expect(r.pane.patches.length, patches + 1);
      c.dispose();
    });
  });

  test('a session that ends loses its live within 3 s', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      r.records.byProject['p'] = [recordOf('a', 1, session: 'd1/term:pty:1')];
      r.lives['d1/term:pty:1'] = live('working');
      final c = r.opened_();
      final patches = r.pane.patches.length;
      r.lives.remove('d1/term:pty:1');
      r.sessions.ping();
      async.elapse(const Duration(seconds: 3));
      final got = r.pane.patches.sublist(patches);
      expect(got, hasLength(1));
      final up = (got.single.patch['upsert'] as Map)['nodes'] as List;
      expect(idsOf(up), ['c1/r/a']);
      expect(liveIn((up.single as Map).cast<String, Object?>()), isNull);
      c.dispose();
    });
  });

  test('three records of one session show one live card', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      r.records.byProject['p'] = [
        recordOf('a', 1, at: 100, session: 'd1/term:pty:1'),
        recordOf('b', 2, at: 200, session: 'd1/term:pty:1'),
        recordOf('c', 3, at: 150, session: 'd1/term:pty:1'),
      ];
      r.lives['d1/term:pty:1'] = live('working');
      final c = r.opened_();
      expect([for (final n in nodesOf(c.shown)) if ((n['rapp'] as Map?)?['live'] != null) n['id']], ['c1/r/b']);
      c.dispose();
    });
  });

  test('offline repo device keeps the cached canvas and updates it from records', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path, up: const {});
      r.cache(progress, bundleOf(progress));
      final c = r.opened_();
      expect(c.status, CanvasStatus.ready);
      expect(c.stale, isTrue);
      expect(c.device, 'd1');
      expect(c.fetchedAt, cachedAt);
      expect(c.strip, 'mini-mac 不在线，这是 09:30 的样子');
      expect(r.pane.sets, hasLength(1));
      final patches = r.pane.patches.length;
      r.records.add(recordOf('a', 1));
      async.elapse(const Duration(seconds: 3));
      expect(r.pane.patches.length, patches + 1);

      String? said;
      unawaited(c.place('c1', const CanvasRect(0, 0, 1200, 300)).then((w) => said = w));
      async.flushMicrotasks();
      expect(said, '没放成：mini-mac 不在线');
      expect(r.link.of('place'), isEmpty);
      expect(r.pane.sets, hasLength(2));
      expect(r.pane.sets.last.scene, c.shown);

      // It comes back: the next round finds it and the strip says where the picture comes from.
      r.link.up.add('d1');
      r.canvas(progress, bundleOf(progress));
      async.elapse(const Duration(seconds: 16));
      expect(c.stale, isFalse);
      expect(c.strip, 'rapp 的画布 · 画面来自 mini-mac');
      c.dispose();
    });
  });

  test('place writes to the repo device and a failure sets the scene again', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      final c = r.opened_();
      final files = r.link.of('files').length;
      String? got = 'x';
      unawaited(c.place('c1', const CanvasRect(0, 0, 1200, 300)).then((w) => got = w));
      async.flushMicrotasks();
      expect(got, isNull);
      expect(r.link.of('place').single.args, ['d1', 'p', progress, 'c1', 0, 0, 1200, 300]);
      expect(r.link.of('files').length, files + 1, reason: 'files at once, not at the next round');
      expect(r.link.of('files').last.at, r.link.of('place').single.at);

      final sets = r.pane.sets.length;
      r.link.placeFail = const CanvasFail('io');
      r.pane.emit(const CanvasDoUrl('rapp-do:place?node=c1&x=5&y=6&width=1200&height=300'));
      async.flushMicrotasks();
      expect(r.said, ['没放成：画布文件没改成']);
      expect(r.pane.sets.length, sets + 1);
      expect(r.pane.sets.last.scene, c.shown);
      expect(r.pane.sets.last.opts.drag, isTrue, reason: 'always the whole opts (P12)');

      for (final (word, says) in [('offline', '没放成：mini-mac 不在线'), ('unsupported', '没放成：mini-mac 上的 rApp 版本旧')]) {
        r.link.placeFail = CanvasFail(word);
        String? w;
        unawaited(c.place('c1', const CanvasRect(0, 0, 10, 10)).then((v) => w = v));
        async.flushMicrotasks();
        expect(w, says);
      }
      c.dispose();
    });
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      final c = r.opened_(drag: false);
      r.pane.emit(const CanvasDoUrl('rapp-do:place?node=c1&x=5&y=6&width=1200&height=300'));
      async.elapse(const Duration(seconds: 1));
      expect(r.link.of('place'), isEmpty);
      expect(r.said, isEmpty);
      c.dispose();
    });
  });

  test('open routes each kind of node', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(
        progress,
        bundleOf(progress, nodes: [
          {'id': 'f1', 'type': 'file', 'file': 'docs/a.md', 'x': 0, 'y': 0, 'width': 10, 'height': 10},
          {'id': 'l1', 'type': 'link', 'url': 'https://x', 'x': 0, 'y': 0, 'width': 10, 'height': 10},
          {
            'id': 'c1/more', 'type': 'text', 'text': '+3', 'x': 0, 'y': 0, 'width': 10, 'height': 10,
            'rapp': {'v': 1, 'role': 'card', 'frame': 'c1', 'record': ''},
          },
        ]),
      );
      final b = recordOf('b', 2);
      r.records.byProject['p'] = [recordOf('a', 1, session: 'd1/term:pty:1'), b];
      r.lives['d1/term:pty:1'] = live('working');
      final c = r.opened_();
      void tap(String id) {
        r.pane.emit(CanvasDoUrl('rapp-do:open?node=${Uri.encodeQueryComponent(id)}'));
        async.flushMicrotasks();
      }

      tap('c1/r/a');
      final t = r.opened.single as OpenTerminal;
      expect((t.device, t.term, t.name), ('d1', 'term:pty:1', '修 bug'));
      tap('c1/r/b');
      final rep = (r.opened.last as OpenReport).report;
      expect(rep.node, 'c1/r/b');
      expect(rep.record, b);
      expect(rep.card['id'], 'c1/r/b');
      tap('f1');
      expect((r.opened.last as OpenFile).path, 'docs/a.md');
      tap('l1');
      expect((r.opened.last as OpenLink).url, 'https://x');
      final n = r.opened.length;
      tap('c1/more');
      tap('nope');
      expect(r.opened.length, n);

      // A record that has gone from the service: the report still opens, with no record.
      r.records.byProject['p'] = [recordOf('a', 1, session: 'd1/term:pty:1')];
      tap('c1/r/b');
      expect((r.opened.last as OpenReport).report.record, isNull);
      c.dispose();
    });
  });

  test('a reply for the canvas left behind is dropped', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      r.canvas(release, bundleOf(release));
      final gate = Completer<void>();
      r.link.filesGate = gate;
      final c = r.opened_(file: progress, settle: const Duration(milliseconds: 100));
      expect(r.link.of('files'), hasLength(1));
      r.link.filesGate = null;
      unawaited(c.switchTo(release));
      async.elapse(const Duration(milliseconds: 100));
      gate.complete();
      async.elapse(const Duration(seconds: 2));
      expect(c.file, release);
      expect(r.pane.sets, isNotEmpty);
      for (final s in r.pane.sets) {
        expect((s.scene['rapp'] as Map)['from'], release);
      }
      expect((c.shown!['rapp'] as Map)['from'], release);
      c.dispose();
    });
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      final gate = Completer<void>();
      r.link.deriveGate = gate;
      final c = r.opened_(settle: const Duration(milliseconds: 100));
      expect(r.link.of('derive'), hasLength(1));
      final calls = r.pane.calls.length;
      c.dispose();
      expect(r.records.watching, isEmpty);
      gate.complete();
      r.records.add(recordOf('a', 1));
      r.sessions.ping();
      r.pane.emit(const CanvasReady());
      async.elapse(const Duration(seconds: 10));
      expect(r.pane.calls.length, calls);
      expect(r.link.of('files'), hasLength(1));
    });
  });

  test('no canvas dir is the empty state; no repo device is noRepo', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.link.lists['d1'] = const ListReply(null, []);
      final c = r.opened_();
      expect(c.status, CanvasStatus.empty);
      expect(c.canvasDir, isNull);
      expect(r.pane.sets, isEmpty);
      c.dispose();
    });
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.link.lists.remove('d1');
      final c = r.opened_();
      expect(c.status, CanvasStatus.noRepo);
      c.dispose();
    });
    fakeAsync((async) {
      final r = Rig(async, tmp.path, up: const {});
      final c = r.opened_();
      expect(c.status, CanvasStatus.offline);
      c.dispose();
    });
  });

  test('a canvas that went away switches to the first one left', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(release, bundleOf(release));
      r.link.lists['d1'] = const ListReply('canvas/', [progress, release]);
      final gate = Completer<void>();
      r.link.filesGate = gate;
      final c = r.opened_(file: progress, settle: const Duration(milliseconds: 100));
      expect(r.link.of('files').single.args[2], progress);
      // 进度 was listed, but its files are gone by the time they are asked for.
      r.link.lists['d1'] = const ListReply('canvas/', [release]);
      r.link.filesGate = null;
      gate.complete();
      async.elapse(const Duration(seconds: 2));
      expect(c.file, release);
      expect(c.canvases, [release]);
      expect((r.pane.sets.last.scene['rapp'] as Map)['from'], release);

      r.link.canvases.remove(release);
      r.link.lists['d1'] = const ListReply('canvas/', []);
      async.elapse(const Duration(seconds: 4));
      expect(c.status, CanvasStatus.empty);
      c.dispose();
    });
  });

  test('a canvas too big to fetch keeps what was kept and says so once', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.cache(progress, bundleOf(progress));
      r.link.filesFail['d1'] = const CanvasFail('too_big');
      final c = r.opened_(settle: const Duration(seconds: 10));
      expect(r.link.of('files').length, greaterThan(1));
      expect(r.said, ['这张画布的文件太大，打不开']);
      expect(c.status, CanvasStatus.ready);
      expect(r.pane.sets, hasLength(1));
      c.dispose();
    });
  });

  test('polls local every second and remote every 3 s while open', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path, local: 'd1');
      r.canvas(progress, bundleOf(progress));
      final c = r.opened_(settle: const Duration(seconds: 10));
      expect(c.local, isTrue);
      expect(r.link.of('files').length, inInclusiveRange(9, 11));
      c.dispose();
      final n = r.link.of('files').length;
      async.elapse(const Duration(seconds: 10));
      expect(r.link.of('files').length, n);
    });
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      final c = r.opened_(settle: const Duration(seconds: 10));
      expect(c.local, isFalse);
      expect(r.link.of('files').length, inInclusiveRange(3, 4));
      c.dispose();
      final n = r.link.of('files').length;
      async.elapse(const Duration(seconds: 10));
      expect(r.link.of('files').length, n);
    });
  });

  test('ready again sets the whole scene again', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      r.records.byProject['p'] = [recordOf('a', 1)];
      final c = r.opened_();
      expect(r.pane.sets, hasLength(1));
      r.pane.emit(const CanvasReady());
      async.flushMicrotasks();
      expect(r.pane.sets, hasLength(2));
      expect(r.pane.sets.last.scene, c.shown);
      c.dispose();
    });
  });

  test('strip words', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path, local: 'd1');
      r.canvas(progress, bundleOf(progress));
      final c = r.opened_();
      expect(c.local, isTrue);
      expect(c.strip, isNull);
      c.dispose();
    });
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      final c = r.opened_();
      expect(c.strip, 'rapp 的画布 · 画面来自 mini-mac');
      r.records.has = false;
      expect(c.strip, 'rapp 的画布 · 画面来自 mini-mac\n中心服务要升级，画布上才有卡片');
      // No center service at all is not an old one.
      r.records.linked = false;
      expect(c.strip, 'rapp 的画布 · 画面来自 mini-mac');
      c.dispose();
    });
  });

  test('when the hub itself is gone the strip does not blame the device', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.cache(progress, bundleOf(progress));
      r.link.filesFail['d1'] = const CanvasFail('no_link');
      final c = r.opened_();
      expect(c.stale, isTrue);
      expect(c.strip, '现在连不上，这是 09:30 的样子');
      c.dispose();
    });
    fakeAsync((async) {
      final r = Rig(async, tmp.path, up: const {});
      r.hubAlive = false;
      r.cache(progress, bundleOf(progress));
      final c = r.opened_();
      expect(c.stale, isTrue);
      expect(c.strip, '现在连不上，这是 09:30 的样子');
      c.dispose();
    });
  });

  test('a hung call times out: files count as offline, derive keeps the last scene', () {
    quiet();
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.cache(progress, bundleOf(progress));
      r.link.filesGate = Completer<void>();
      final c = r.opened_(settle: const Duration(seconds: 1));
      expect(c.stale, isFalse);
      async.elapse(const Duration(seconds: 10));
      expect(c.stale, isTrue);
      expect(c.strip, 'mini-mac 不在线，这是 09:30 的样子');
      c.dispose();
    });
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      final c = r.opened_();
      final was = c.shown;
      r.link.deriveGate = Completer<void>();
      r.records.add(recordOf('a', 1));
      async.elapse(const Duration(seconds: 12));
      expect(c.shown, was, reason: 'the last scene stays');
      r.link.deriveGate = null;
      r.records.add(recordOf('b', 2));
      async.elapse(const Duration(seconds: 3));
      expect(cardIds(c.shown), ['c1/r/a', 'c1/r/b'], reason: 'one hung call does not stall the ones after it');
      c.dispose();
    });
  });

  test('a pane that throws does not stop the canvas', () {
    quiet();
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      r.pane.broken = true;
      final c = r.opened_();
      r.records.add(recordOf('a', 1));
      async.elapse(const Duration(seconds: 3));
      r.pane.broken = false;
      r.pane.emit(const CanvasReady());
      async.flushMicrotasks();
      expect(r.pane.sets, isNotEmpty);
      expect(cardIds(r.pane.sets.last.scene), ['c1/r/a']);
      c.dispose();
    });
  });

  test('a canvas directory that comes back unchanged shows again', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      final c = r.opened_();
      expect(c.status, CanvasStatus.ready);
      final kept = r.link.canvases.remove(progress)!;
      r.link.lists['d1'] = const ListReply(null, []);
      async.elapse(const Duration(seconds: 4));
      expect(c.status, CanvasStatus.empty);
      // Back as it was, the same digest.
      r.link.canvases[progress] = kept;
      r.link.lists['d1'] = const ListReply('canvas/', [progress, release]);
      async.elapse(const Duration(seconds: 16));
      expect(c.status, CanvasStatus.ready);
      expect(c.file, progress);
      c.dispose();
    });
  });

  test('a device that no longer has the repo is not called offline', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.canvas(progress, bundleOf(progress));
      final c = r.opened_();
      expect(c.strip, 'rapp 的画布 · 画面来自 mini-mac');
      // The repo moved away from d1: it answers no_dir.
      r.link.filesFail['d1'] = const CanvasFail('no_dir');
      r.link.lists.remove('d1');
      async.elapse(const Duration(seconds: 4));
      expect(c.status, CanvasStatus.noRepo);
      expect(c.stale, isFalse);
      expect(c.strip, isNull);
      String? said;
      unawaited(c.place('c1', const CanvasRect(0, 0, 1200, 300)).then((w) => said = w));
      async.flushMicrotasks();
      expect(said, '没放成：找不到这个项目的仓库');
      expect(r.link.of('place'), isEmpty);
      c.dispose();
    });
  });

  test('looks for the repo device every 15 s while there is none', () {
    fakeAsync((async) {
      final r = Rig(async, tmp.path);
      r.link.lists.remove('d1');
      final c = r.opened_(settle: const Duration(seconds: 30));
      expect(c.status, CanvasStatus.noRepo);
      expect(r.link.of('list').length, inInclusiveRange(2, 3));
      c.dispose();
    });
  });

  test('fetchFile brings a repo file into the data root and refuses paths out of it', () async {
    final r = Rig(null, tmp.path);
    r.canvas(progress, bundleOf(progress));
    final c = r.make();
    addTearDown(c.dispose);
    await c.open();
    final v = await c.fetchFile('docs/a.md', dataRoot: '${tmp.path}/data');
    expect(v.path, '${tmp.path}/data/files/from/d1/project/p/docs/a.md');
    expect(v.source, 'docs/a.md');
    expect(v.device, 'd1');
    expect(v.deviceName, 'mini-mac');
    expect(File(v.path).readAsStringSync(), '# docs/a.md');
    for (final bad in ['../x', 'docs/../../x', '/etc/x', 'a//b', r'a\b', '']) {
      await expectLater(c.fetchFile(bad, dataRoot: '${tmp.path}/data'), throwsA(isA<CanvasFail>()), reason: bad);
    }
    expect(r.link.of('projectFile'), hasLength(1));
  });

  group('pictures in file nodes (WIZ-261224-76)', () {
    final svg = Uint8List.fromList(utf8.encode('<svg xmlns="http://www.w3.org/2000/svg"/>'));
    final png = Uint8List.fromList([0x89, 0x50, 0x4e, 0x47]);
    Map<String, Object?> fileNode(String id, String path, {int y = 400}) =>
        {'id': id, 'type': 'file', 'file': path, 'x': 0, 'y': y, 'width': 400, 'height': 300};
    final nodes = [
      fileNode('m', 'docs/model/m.svg'),
      fileNode('p', 'docs/p.png', y: 800),
      fileNode('up', '../secret.svg', y: 1200),
      fileNode('abs', '/etc/x.svg', y: 1600),
      fileNode('url', 'https://e.test/x.svg', y: 2000),
      fileNode('md', 'docs/a.md', y: 2400),
    ];
    List<Map<String, Object?>> imagePatches(Rig rig) =>
        [for (final p in rig.pane.patches) if (p.patch['images'] is Map) (p.patch['images'] as Map).cast<String, Object?>()];

    test('are read from the repo device, the same way as the canvas, and given to the page; refused paths are never asked for', () {
      fakeAsync((async) {
        final rig = Rig(async, tmp.path);
        rig.canvas(progress, bundleOf(progress, nodes: nodes));
        rig.link.projectFiles['docs/model/m.svg'] = svg;
        rig.link.projectFiles['docs/p.png'] = png;
        rig.opened_(file: progress);
        final asked = [for (final c in rig.link.of('projectFile')) c.args[2]];
        expect(asked.toSet(), {'docs/model/m.svg', 'docs/p.png'});
        expect(rig.link.of('projectFile').every((c) => c.args[0] == 'd1' && c.args[1] == 'p'), isTrue);
        final sent = imagePatches(rig);
        expect(sent, hasLength(1));
        expect(sent.single, {
          'docs/model/m.svg': {'type': 'image/svg+xml', 'data': base64.encode(svg)},
          'docs/p.png': {'type': 'image/png', 'data': base64.encode(png)},
        });
        // The images come after the scene, which they are no part of.
        expect(rig.pane.sets.single.scene['images'], isNull);
      });
    });

    test('a picture that is gone says so within a round; one unchanged is not sent again; the others stay', () {
      fakeAsync((async) {
        final rig = Rig(async, tmp.path, local: 'd1');
        rig.canvas(progress, bundleOf(progress, nodes: nodes));
        rig.link.projectFiles['docs/model/m.svg'] = svg;
        rig.link.projectFiles['docs/p.png'] = png;
        rig.opened_(file: progress);
        expect(imagePatches(rig), hasLength(1));
        // Not read again for a while: the repo device writes a line in its log for each read.
        async.elapse(const Duration(minutes: 4));
        expect(rig.link.of('projectFile').length, 2);
        // Read again after 5 min on this computer: nothing changed, nothing sent.
        async.elapse(const Duration(minutes: 1, seconds: 2));
        expect(rig.link.of('projectFile').length, 4);
        expect(imagePatches(rig), hasLength(1));
        rig.link.projectFiles['docs/model/m.svg'] = const CanvasFail('not_found');
        async.elapse(const Duration(minutes: 5, seconds: 2));
        expect(imagePatches(rig).last, {'docs/model/m.svg': {'error': 'not_found'}});
        // One that cannot be read is tried again every minute, not every round.
        final failed = rig.link.of('projectFile').length;
        async.elapse(const Duration(seconds: 30));
        expect(rig.link.of('projectFile').length, failed);
        rig.link.projectFiles['docs/model/m.svg'] = svg;
        async.elapse(const Duration(seconds: 32));
        expect(imagePatches(rig).last, {'docs/model/m.svg': {'type': 'image/svg+xml', 'data': base64.encode(svg)}});
      });
    });

    test('the canvas file changed: every picture is read again at once', () {
      fakeAsync((async) {
        final rig = Rig(async, tmp.path, local: 'd1');
        rig.canvas(progress, bundleOf(progress, nodes: nodes));
        rig.link.projectFiles['docs/model/m.svg'] = svg;
        rig.opened_(file: progress);
        final before = rig.link.of('projectFile').length, sentBefore = imagePatches(rig).length;
        rig.link.projectFiles['docs/model/m.svg'] = const CanvasFail('not_found');
        rig.canvas(progress, bundleOf(progress, nodes: [...nodes, fileNode('q', 'docs/q.svg', y: 2800)]), digest: 'v2');
        async.elapse(const Duration(seconds: 3));
        final asked = [for (final c in rig.link.of('projectFile').skip(before)) c.args[2]];
        expect(asked.toSet(), {'docs/model/m.svg', 'docs/p.png', 'docs/q.svg'});
        final sent = {for (final p in imagePatches(rig).skip(sentBefore)) ...p};
        expect(sent['docs/model/m.svg'], {'error': 'not_found'});
        expect(sent['docs/q.svg'], {'type': 'image/svg+xml', 'data': base64.encode(utf8.encode('# docs/q.svg'))});
        // The one unchanged is not sent again.
        expect(sent.containsKey('docs/p.png'), isFalse);
      });
    });

    test('a page loaded again gets every picture again', () {
      fakeAsync((async) {
        final rig = Rig(async, tmp.path);
        rig.canvas(progress, bundleOf(progress, nodes: nodes));
        rig.link.projectFiles['docs/model/m.svg'] = svg;
        rig.link.projectFiles['docs/p.png'] = const CanvasFail('too_big');
        rig.opened_(file: progress);
        final before = rig.link.of('projectFile').length;
        rig.pane.emit(const CanvasReady());
        async.elapse(const Duration(milliseconds: 10));
        expect(imagePatches(rig).last.keys.toSet(), {'docs/model/m.svg', 'docs/p.png'});
        expect(imagePatches(rig).last['docs/p.png'], {'error': 'too_big'});
        // Sent from what was read, not read again (the one that failed is tried again on its round).
        expect(rig.link.of('projectFile').where((c) => c.args[2] == 'docs/model/m.svg').length, 1);
        expect(rig.link.of('projectFile').length - before, lessThanOrEqualTo(1));
      });
    });

    test('while the repo device is away what was read stays; never read is said offline', () {
      fakeAsync((async) {
        final rig = Rig(async, tmp.path);
        rig.canvas(progress, bundleOf(progress, nodes: nodes));
        rig.link.projectFiles['docs/model/m.svg'] = svg;
        rig.link.projectFiles['docs/p.png'] = const CanvasFail('offline');
        rig.opened_(file: progress);
        expect(imagePatches(rig).single['docs/p.png'], {'error': 'offline'});
        rig.link.projectFiles['docs/model/m.svg'] = const CanvasFail('offline');
        async.elapse(const Duration(seconds: 70));
        for (final p in imagePatches(rig).skip(1)) {
          expect(p.containsKey('docs/model/m.svg'), isFalse);
        }
      });
    });

    test('picturePaths takes what the page shows and nothing it refuses', () {
      expect(picturePaths({'nodes': [...nodes, {'id': 'r', 'type': 'file', 'file': 'x.svg', 'rapp': {'v': 1, 'role': 'card'}}]}),
          {'docs/model/m.svg', 'docs/p.png'});
      for (final bad in ['../a.svg', 'a/../b.svg', '/a.svg', 'C:/a.png', r'C:\a.png', '~/a.png', 'file:///a.svg', 'http://e/a.png', 'a//b.svg', './a.svg']) {
        expect(picturePaths({'nodes': [fileNode('x', bad)]}), isEmpty, reason: bad);
      }
      expect(pictureType('a.JPEG'), 'image/jpeg');
      expect(pictureType('a.webp'), 'image/webp');
      expect(pictureType('a.gif'), isNull);
    });
  });
}
