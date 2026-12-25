import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/live.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/labels.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/term/term_id.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/term_status.dart';

import '../fakes.dart';

Map<String, Object?> _frame(String id, {num x = 0}) => {
      'id': id,
      'type': 'group',
      'x': x,
      'y': 0,
      'width': 600,
      'height': 300,
      'label': id,
      'rapp': {'v': 1, 'role': 'frame', 'template': 'board', 'source': {'gather': {}}},
    };

Map<String, Object?> _card(String id, String frame,
        {num? at, Object? session, String record = 'r', Object? live, bool ref = true}) =>
    {
      'id': id,
      'type': 'text',
      'x': 10,
      'y': 20,
      'width': 220,
      'height': 64,
      'text': id,
      'rapp': {
        'v': 1,
        'role': 'card',
        'frame': frame,
        'record': record,
        'data': {'title': id, 'at': ?at},
        if (ref) 'ref': {'session': ?session},
        'live': ?live,
      },
    };

Map<String, Object?> _scene(List<Map<String, Object?>> nodes) => {
      'nodes': nodes,
      'edges': <Object?>[],
      'rapp': {'from': 'progress.canvas'},
    };

Map<String, Object?> _node(Map<String, Object?> scene, String id) =>
    (scene['nodes'] as List).cast<Map<String, Object?>>().firstWhere((n) => n['id'] == id);

Object? _liveOf(Map<String, Object?> scene, String id) => (_node(scene, id)['rapp'] as Map)['live'];

const _working = CanvasLive(state: 'working', name: 'canvas-derive', word: '在干活', device: 'mini');

void main() {
  group('withLive', () {
    test('three records of one session: only the newest is live', () {
      final scene = _scene([
        _frame('c1'),
        _card('c1/r/a', 'c1', at: 100, session: 'd1/term:pty:1'),
        _card('c1/r/b', 'c1', at: 300, session: 'd1/term:pty:1'),
        _card('c1/r/c', 'c1', at: 200, session: 'd1/term:pty:1'),
      ]);
      final asked = <String>[];
      final out = withLive(scene, (d, t) {
        asked.add('$d/$t');
        return _working;
      });
      expect(asked, ['d1/term:pty:1']);
      expect(_liveOf(out, 'c1/r/a'), isNull);
      expect(_liveOf(out, 'c1/r/c'), isNull);
      expect((_liveOf(out, 'c1/r/b') as Map)['state'], 'working');
      for (final id in ['c1/r/a', 'c1/r/b', 'c1/r/c']) {
        final a = _node(scene, id), b = _node(out, id);
        expect([b['x'], b['y'], b['width'], b['height']], [a['x'], a['y'], a['width'], a['height']], reason: id);
      }

      // The same time: the larger node id.
      final tie = withLive(
          _scene([
            _card('c1/r/a', 'c1', at: 100, session: 'd1/term:pty:1'),
            _card('c1/r/b', 'c1', at: 100, session: 'd1/term:pty:1'),
          ]),
          (_, _) => _working);
      expect(_liveOf(tie, 'c1/r/a'), isNull);
      expect(_liveOf(tie, 'c1/r/b'), isNotNull);
    });

    test('live goes to the newest card shown in each frame', () {
      final scene = _scene([
        _frame('c1'),
        _frame('c2', x: 700),
        _card('c1/r/a', 'c1', at: 100, session: 'd1/term:pty:1'),
        _card('c2/r/a', 'c2', at: 50, session: 'd1/term:pty:1'),
      ]);
      final out = withLive(scene, (_, _) => _working);
      expect(_liveOf(out, 'c1/r/a'), isNotNull);
      expect(_liveOf(out, 'c2/r/a'), isNotNull);
      // The record at 300 was `gone`, so the scene has no card of it: the newest shown in c1 still is.
      final older = withLive(
          _scene([
            _frame('c1'),
            _card('c1/r/a', 'c1', at: 100, session: 'd1/term:pty:1'),
            _card('c1/r/z', 'c1', at: 40, session: 'd1/term:pty:1'),
          ]),
          (_, _) => _working);
      expect(_liveOf(older, 'c1/r/a'), isNotNull);
      expect(_liveOf(older, 'c1/r/z'), isNull);
    });

    test('an offline device gives no live', () {
      final scene = _scene([
        _card('c1/r/a', 'c1', at: 100, session: 'd1/term:pty:1'),
        _card('c1/r/b', 'c1', at: 100, session: 'd2/term:pty:1'),
        _card('c1/r/c', 'c1', at: 200, session: 'd2/term:pty:2'),
      ]);
      final out = withLive(scene, (d, _) => d == 'd2' ? null : _working);
      expect(_liveOf(out, 'c1/r/a'), isNotNull);
      expect(_liveOf(out, 'c1/r/b'), isNull);
      expect(_liveOf(out, 'c1/r/c'), isNull);
    });

    test('a session that ended drops an old live', () {
      final scene = _scene([
        _card('c1/r/a', 'c1', at: 100, session: 'd1/term:pty:1', live: _working.toJson()),
        _card('c1/r/b', 'c1', at: 50, session: 'd1/term:pty:9', live: _working.toJson()),
      ]);
      final before = jsonEncode(scene);
      // The session moved on in c1/r/a's place: c1/r/b's old live goes, c1/r/a gets the new one.
      const blocked = CanvasLive(state: 'blocked', name: 'n', word: '等确认', device: 'mini');
      final out = withLive(scene, (_, t) => t == 'term:pty:1' ? blocked : null);
      expect((_liveOf(out, 'c1/r/a') as Map)['state'], 'blocked');
      expect(_liveOf(out, 'c1/r/b'), isNull);
      expect((_node(out, 'c1/r/b')['rapp'] as Map).containsKey('live'), isFalse);
      final ended = withLive(scene, (_, _) => null);
      expect(_liveOf(ended, 'c1/r/a'), isNull);
      expect(jsonEncode(scene), before, reason: 'the scene handed in is not changed');
    });

    test('cards without a session and the +N card are left alone', () {
      final bar = {
        'id': 'c1/h',
        'type': 'text',
        'x': 0,
        'y': 0,
        'width': 600,
        'height': 30,
        'text': '进度',
        'rapp': {'v': 1, 'role': 'lane', 'frame': 'c1'},
      };
      final diagram = {
        'id': 'c1/d',
        'type': 'text',
        'x': 0,
        'y': 40,
        'width': 600,
        'height': 200,
        'text': 'flowchart LR',
        'rapp': {'v': 1, 'role': 'diagram', 'frame': 'c1', 'data': {}},
      };
      final scene = _scene([
        _frame('c1'),
        bar,
        diagram,
        _card('c1/r/a', 'c1', at: 100, ref: false),
        _card('c1/r/b', 'c1', at: 100, session: 'abc'),
        _card('c1/r/c', 'c1', at: 100, session: '/term:pty:1'),
        _card('c1/more', 'c1', record: '', session: 'd1/term:pty:1'),
      ]);
      final asked = <String>[];
      final out = withLive(scene, (d, t) {
        asked.add('$d/$t');
        return _working;
      });
      expect(asked, isEmpty);
      for (final id in ['c1/r/a', 'c1/r/b', 'c1/r/c', 'c1/more']) {
        expect(_liveOf(out, id), isNull, reason: id);
      }
      for (final id in ['c1', 'c1/h', 'c1/d']) {
        expect(jsonEncode(_node(out, id)), jsonEncode(_node(scene, id)), reason: id);
      }
      expect(out['rapp'], scene['rapp']);
      expect(out['edges'], scene['edges']);
    });

    test('sessionOf splits at the first slash', () {
      expect(sessionOf('d1/term:pty:1'), (device: 'd1', term: 'term:pty:1'));
      expect(sessionOf('d1/term:tmux:a/b'), (device: 'd1', term: 'term:tmux:a/b'));
      for (final bad in [null, 3, 'abc', '/x', 'x/', '']) {
        expect(sessionOf(bad), isNull, reason: '$bad');
      }
    });
  });

  test('live json writes only what is there', () {
    final j = const CanvasLive(state: 'idle', name: 'x', word: '空闲', device: 'mini').toJson();
    expect(j, {'state': 'idle', 'name': 'x', 'word': '空闲', 'device': 'mini'});
    final all = const CanvasLive(
            state: 'blocked', kind: 'permission', name: 'x', msg: '改文件？', word: '等确认', app: 'claude', device: 'mini')
        .toJson();
    expect(all.keys, ['state', 'kind', 'name', 'msg', 'word', 'app', 'device']);
  });

  test('live is equal by its words', () {
    const a = CanvasLive(state: 'working', kind: null, name: 'n', msg: 'm', word: '在干活', app: 'claude', device: 'mini');
    expect(a, const CanvasLive(state: 'working', name: 'n', msg: 'm', word: '在干活', app: 'claude', device: 'mini'));
    expect(a.hashCode,
        const CanvasLive(state: 'working', name: 'n', msg: 'm', word: '在干活', app: 'claude', device: 'mini').hashCode);
    for (final b in const [
      CanvasLive(state: 'blocked', name: 'n', msg: 'm', word: '在干活', app: 'claude', device: 'mini'),
      CanvasLive(state: 'working', kind: 'auth', name: 'n', msg: 'm', word: '在干活', app: 'claude', device: 'mini'),
      CanvasLive(state: 'working', name: 'x', msg: 'm', word: '在干活', app: 'claude', device: 'mini'),
      CanvasLive(state: 'working', name: 'n', msg: 'x', word: '在干活', app: 'claude', device: 'mini'),
      CanvasLive(state: 'working', name: 'n', msg: 'm', word: '在干活 40%', app: 'claude', device: 'mini'),
      CanvasLive(state: 'working', name: 'n', msg: 'm', word: '在干活', app: 'codex', device: 'mini'),
      CanvasLive(state: 'working', name: 'n', msg: 'm', word: '在干活', app: 'claude', device: 'box'),
    ]) {
      expect(a == b, isFalse, reason: '$b');
    }
  });

  group('canvasLive', () {
    late FakeTransport t;
    late HubClient hub;
    late Directory tmp;
    late MainState st;
    final now = DateTime(2026, 12, 14, 9);
    final nowSecs = now.millisecondsSinceEpoch ~/ 1000;

    Future<void> pump() => Future<void>.delayed(Duration.zero);

    TermRow row(String id, {TermPs? ps, bool dead = false, String? host, int activity = 0, String? fg}) =>
        TermRow(id, id.substring(9), 'zsh', host, 1, 0, activity, dead, false, ps: ps, fg: fg);

    Future<void> boot({ServiceMonitor? monitor}) async {
      t = FakeTransport();
      var sid = 0;
      t.onSend = (m) {
        if (m['cmd'] == 'open') {
          t.emit({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'req': m['req']});
        }
      };
      hub = HubClient(t);
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': 'd1', 'name': 'mini'},
        ],
      });
      await pump();
      st = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => now, monitor: monitor);
      addTearDown(st.dispose);
      t.emit({'event': 'presence', 'id': 'd1', 'online': true});
      await pump();
    }

    setUp(() {
      tmp = Directory.systemTemp.createTempSync('canvas_live_test');
      final saved = caps;
      addTearDown(() => caps = saved);
      caps = PlatformCaps.forOs('ios');
    });

    tearDown(() => tmp.deleteSync(recursive: true));

    test('canvasLive matches the overview words', () async {
      await boot();
      const blocked = TermPs('blocked', kind: 'permission', app: 'claude', msg: '改 main.rs？');
      const working = TermPs('working', progress: 40, app: 'claude');
      hub.termLists['d1'] = TermList('d1', terms: [
        row('term:pty:1', ps: blocked),
        row('term:pty:2', ps: working),
        row('term:pty:3', host: 'box', activity: nowSecs - 3),
        row('term:pty:4', dead: true, ps: working),
        row('term:pty:5', ps: working, fg: 'codex'),
      ]);
      expect(st.deviceOnline('d1'), isTrue);

      final b = st.canvasLive('d1', 'term:pty:1')!;
      expect(b.word, programPart(blocked).text);
      expect(b.word, '等确认');
      expect((b.state, b.kind, b.msg, b.app), ('blocked', 'permission', '改 main.rs？', 'claude'));
      expect(b.device, st.deviceName('d1'));
      expect(b.device, 'mini');

      final w = st.canvasLive('d1', 'term:pty:2')!;
      expect((w.state, w.word, w.app), ('working', '在干活 40%', 'claude'));
      // What the program said goes to the page only while it waits for you (§10.1.1 behaviour 5).
      hub.termLists['d1'] = TermList('d1', terms: [
        ...hub.termLists['d1']!.terms,
        row('term:pty:6', ps: const TermPs('working', app: 'claude', msg: '在跑测试')),
        row('term:pty:7', ps: const TermPs('done', app: 'claude', msg: '做完了')),
      ]);
      expect(st.canvasLive('d1', 'term:pty:6')!.msg, isNull);
      expect(st.canvasLive('d1', 'term:pty:7')!.msg, isNull);
      expect(st.canvasLive('d1', 'term:pty:1')!.msg, '改 main.rs？');
      // The program in front, as the overview's program line has it.
      expect(st.canvasLive('d1', 'term:pty:5')!.app, 'codex');

      final r3 = hub.termLists['d1']!.terms[2];
      final i = st.canvasLive('d1', 'term:pty:3')!;
      expect(i.state, 'idle');
      expect(i.kind, isNull);
      expect(i.word, lampWord(termLamp(r3, nowSecs)));
      expect(i.name, termDisplayName(r3.shown, r3.host));
      expect(i.name, '3 @box');

      // The label names a session that is not open.
      hub.labels['d1'] = const LabelTable(1, {'term:pty:3': SessionLabel(title: '发版')});
      expect(st.canvasLive('d1', 'term:pty:3')!.name, '发版');

      // An open session goes by its overview card's title.
      await st.openOrSwitch('d1', 'term:pty:3', '3');
      await pump();
      final open = st.entryFor('d1/term:pty:3');
      expect(open, isNotNull);
      hub.labels['d1'] = const LabelTable(2, {'term:pty:3': SessionLabel(title: '新名字')});
      expect(open!.title, isNot('新名字'));
      expect(st.canvasLive('d1', 'term:pty:3')!.name, open.title);

      expect(st.canvasLive('d1', 'term:pty:4'), isNull, reason: 'dead');
      expect(st.canvasLive('d1', 'term:pty:9'), isNull, reason: 'not listed');
      expect(st.canvasLive('d1', 'desktop:'), isNull, reason: 'no terminal');
      expect(st.canvasLive('d2', 'term:pty:1'), isNull, reason: 'never seen');

      t.emit({'event': 'presence', 'id': 'd1', 'online': false});
      await pump();
      expect(st.deviceOnline('d1'), isFalse);
      expect(st.canvasLive('d1', 'term:pty:1'), isNull, reason: 'offline');
    });

    test('canvasLive takes this machine\'s terminals from its service', () async {
      caps = PlatformCaps.forOs('macos');
      final mon = ServiceMonitor(readToken: () async => null)
        ..status = const ServiceStatus(id: 'me', name: 'Mac')
        ..localTerms = TermList('local', terms: [row('term:pty:7', ps: const TermPs('done')), row('term:pty:8')])
        ..labels = const LabelTable(1, {'term:pty:7': SessionLabel(title: '本机的')});
      addTearDown(mon.dispose);
      await boot(monitor: mon);
      expect(st.deviceOnline('me'), isTrue);
      final l = st.canvasLive('me', 'term:pty:7')!;
      expect((l.state, l.word, l.name), ('done', '完成', '本机的'));
      // No program status: the 本机 column's lamp, not the overview's quiet-time one.
      final r8 = mon.localTerms!.terms[1];
      final q = st.canvasLive('me', 'term:pty:8')!;
      expect((q.state, q.word), ('idle', lampWord(MainState.localTermLamp(r8))));
      expect(q.word, isNot(lampWord(termLamp(r8, nowSecs))));
      expect(st.canvasLive('d1', 'term:pty:7'), isNull, reason: "d1's list does not have it");
    });
  });
}
