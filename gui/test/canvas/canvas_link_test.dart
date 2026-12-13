import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_link.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/service_client.dart';

import '../fakes.dart';

/// A service on this computer (device `m1`) whose canvas calls are answered from [replies], in order.
class _Mon extends ServiceMonitor {
  _Mon() : super(readToken: () async => null) {
    status = ServiceStatus.fromJson({'ok': true, 'id': 'm1'});
  }

  final calls = <Map<String, dynamic>>[];
  final replies = <Object>[];

  @override
  Future<Map<String, dynamic>> canvasCall(Map<String, dynamic> cmd) async {
    calls.add(cmd);
    final r = replies.removeAt(0);
    if (r is Exception) throw r;
    return r as Map<String, dynamic>;
  }
}

void main() {
  late FakeTransport t;
  late HubClient hub;

  setUp(() {
    t = FakeTransport();
    hub = HubClient(t);
  });

  /// Answers the last command sent to the hub with [m].
  void answer(Map<String, dynamic> m) => t.emit({...m, 'req': t.sent.last['req']});

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  group('HubClient', () {
    test("hub canvas commands send plan A's shapes", () async {
      var f = hub.canvasFiles('d1', 'p', 'canvas/进度.canvas', digest: 'ab');
      expect(t.sent.last, {
        'cmd': 'canvas_files', 'id': 'd1', 'project': 'p', 'file': 'canvas/进度.canvas', 'digest': 'ab', 'req': anything,
      });
      answer({'event': 'canvas_files', 'id': 'd1', 'digest': 'ab', 'unchanged': true});
      expect(await f, {'id': 'd1', 'digest': 'ab', 'unchanged': true});

      f = hub.canvasFiles('d1', 'p', 'canvas/进度.canvas');
      expect(t.sent.last, {'cmd': 'canvas_files', 'id': 'd1', 'project': 'p', 'file': 'canvas/进度.canvas', 'req': anything});
      answer({'event': 'canvas_files', 'id': 'd1', 'digest': 'x', 'bundle': {}});
      await f;

      f = hub.canvasPlace('d1', 'p', 'canvas/进度.canvas', 'c1', -40, 0, 960, 320);
      expect(t.sent.last, {
        'cmd': 'canvas_place', 'id': 'd1', 'project': 'p', 'file': 'canvas/进度.canvas', 'node': 'c1',
        'x': -40, 'y': 0, 'width': 960, 'height': 320, 'req': anything,
      });
      answer({'event': 'canvas_place', 'id': 'd1', 'digest': 'y'});
      expect(await f, {'id': 'd1', 'digest': 'y'});

      f = hub.canvasList('d1', 'p');
      expect(t.sent.last, {'cmd': 'canvas_list', 'id': 'd1', 'project': 'p', 'req': anything});
      answer({'event': 'canvas_list', 'id': 'd1', 'canvas_dir': 'canvas/', 'canvases': []});
      await f;

      f = hub.projectFile('d1', 'p', 'docs/a.md');
      expect(t.sent.last, {'cmd': 'project_file', 'id': 'd1', 'project': 'p', 'path': 'docs/a.md', 'req': anything});
      answer({'event': 'project_file', 'id': 'd1', 'path': 'docs/a.md', 'size': 0, 'data': ''});
      await f;

      f = hub.canvasDerive(bundle: {'source': {}}, records: [{'id': 'r1'}], scope: 'p', now: 1797164000);
      expect(t.sent.last, {
        'cmd': 'canvas_derive', 'bundle': {'source': {}}, 'records': [{'id': 'r1'}], 'scope': 'p', 'now': 1797164000,
        'req': anything,
      });
      answer({'event': 'canvas_derive', 'scene': {'nodes': []}, 'problems': []});
      expect(await f, {'scene': {'nodes': []}, 'problems': []});

      f = hub.canvasDiff({'nodes': []}, {'nodes': [], 'edges': []});
      expect(t.sent.last, {'cmd': 'canvas_diff', 'prev': {'nodes': []}, 'next': {'nodes': [], 'edges': []}, 'req': anything});
      answer({'event': 'canvas_diff', 'patch': {'v': 1}});
      expect(await f, {'patch': {'v': 1}});
    });
  });

  group('AppCanvasLink', () {
    late _Mon mon;
    late bool hubThere;
    late AppCanvasLink link;

    setUp(() {
      mon = _Mon();
      hubThere = true;
      link = AppCanvasLink(hub: () => hubThere ? hub : null, monitor: () => mon, online: (id) => id == 'd1');
    });
    tearDown(() => mon.dispose());

    Matcher fails(String word) => throwsA(isA<CanvasFail>().having((e) => e.word, 'word', word));

    test('an old device is unsupported', () async {
      var f = link.files('d1', 'p', 'canvas/a.canvas');
      answer({'event': 'canvas_files', 'id': 'd1', 'unsupported': true});
      await expectLater(f, fails('unsupported'));

      f = link.files('d1', 'p', 'canvas/a.canvas');
      answer({'event': 'error', 'error': 'offline'});
      await expectLater(f, fails('offline'));

      // A device's refusal comes back as the hub's error event, in the service's words (C6 asks the next one).
      final l = link.list('d1', 'p');
      answer({'event': 'error', 'error': 'no_dir'});
      await expectLater(l, fails('no_dir'));

      // The hub went away before it answered.
      f = link.files('d1', 'p', 'canvas/a.canvas');
      await t.die();
      await expectLater(f, fails('offline'));
    });

    test('no hub and not this computer: no link', () async {
      hubThere = false;
      await expectLater(link.list('d2', 'p'), fails('no_link'));
      await expectLater(link.diff({}, {}), fails('no_link'));
    });

    test('the local device goes through the service', () async {
      expect(link.localId, 'm1');
      expect((link.online('m1'), link.online('d1'), link.online('d2')), (true, true, false));
      mon.replies.add({'ok': false, 'error': 'no_dir'});
      await expectLater(link.files('m1', 'p', 'canvas/a.canvas', digest: 'x'), fails('no_dir'));
      expect(mon.calls.single, {'cmd': 'canvas_files', 'project': 'p', 'file': 'canvas/a.canvas', 'digest': 'x'});
      expect(t.sent, isEmpty);

      mon.replies.add({'ok': true, 'digest': 'x', 'unchanged': true});
      final r = await link.files('m1', 'p', 'canvas/a.canvas', digest: 'x');
      expect((r.unchanged, r.digest), (true, 'x'));

      mon.replies.add({'ok': true, 'digest': 'y', 'bundle': {'source': {'path': 'canvas/a.canvas', 'text': '{}'}}});
      final b = await link.files('m1', 'p', 'canvas/a.canvas', digest: 'x');
      expect((b.unchanged, b.digest), (false, 'y'));
      expect(b.bundle, {'source': {'path': 'canvas/a.canvas', 'text': '{}'}});

      mon.replies.add({'ok': true, 'canvas_dir': 'canvas/', 'canvases': ['canvas/a.canvas', 'canvas/b.canvas']});
      final l = await link.list('m1', 'p');
      expect(l.canvasDir, 'canvas/');
      expect(l.canvases, ['canvas/a.canvas', 'canvas/b.canvas']);
      expect(mon.calls.last, {'cmd': 'canvas_list', 'project': 'p'});

      mon.replies.add({'ok': true, 'digest': 'z'});
      expect(await link.place('m1', 'p', 'canvas/a.canvas', 'c1', const CanvasRect(-40, 0, 960, 320)), 'z');
      expect(mon.calls.last, {
        'cmd': 'canvas_place', 'project': 'p', 'file': 'canvas/a.canvas', 'node': 'c1', 'x': -40, 'y': 0, 'width': 960, 'height': 320,
      });

      // An older service does not know the command; a broken connection is offline.
      mon.replies.add({'ok': false, 'error': 'unknown cmd'});
      await expectLater(link.list('m1', 'p'), fails('unsupported'));
      mon.replies.add(ServiceException('unknown cmd'));
      await expectLater(link.list('m1', 'p'), fails('unsupported'));
      mon.replies.add(ServiceException('service connection closed'));
      await expectLater(link.list('m1', 'p'), fails('offline'));
      expect(t.sent, isEmpty);
    });

    test('a remote list reads canvas_dir, null when the repo has none', () async {
      var f = link.list('d1', 'p');
      answer({'event': 'canvas_list', 'id': 'd1', 'canvas_dir': 'canvas/', 'canvases': ['canvas/a.canvas']});
      var l = await f;
      expect(l.canvasDir, 'canvas/');
      expect(l.canvases, ['canvas/a.canvas']);
      f = link.list('d1', 'p');
      answer({'event': 'canvas_list', 'id': 'd1', 'canvas_dir': null, 'canvases': []});
      l = await f;
      expect(l.canvasDir, isNull);
      expect(l.canvases, isEmpty);
    });

    test('project file comes back as bytes', () async {
      final f = link.projectFile('d1', 'p', 'docs/a.md');
      answer({'event': 'project_file', 'id': 'd1', 'path': 'docs/a.md', 'size': 9, 'data': base64.encode(utf8.encode('# 标题'))});
      expect(utf8.decode(await f), '# 标题');
    });

    test('derive and diff go through the hub, also for the local device', () async {
      final d = link.derive(bundle: {'source': {}}, records: const [], scope: 'p', now: 1797164000);
      await flush();
      expect(t.sent.last['cmd'], 'canvas_derive');
      answer({
        'event': 'canvas_derive', 'scene': {'nodes': [], 'edges': []}, 'problems': [{'node': 'n1', 'why': 'x'}],
      });
      final got = await d;
      expect(got.scene, {'nodes': [], 'edges': []});
      expect(got.problems, [{'node': 'n1', 'why': 'x'}]);

      final p = link.diff({'nodes': []}, {'nodes': []});
      await flush();
      answer({'event': 'canvas_diff', 'patch': {'v': 1, 'seq': 0}});
      expect(await p, {'v': 1, 'seq': 0});
      expect(mon.calls, isEmpty);

      final bad = link.derive(bundle: {}, records: const [], scope: 'p', now: 1);
      await flush();
      answer({'event': 'error', 'error': 'bad bundle'});
      await expectLater(bad, fails('bad bundle'));
    });
  });
}
