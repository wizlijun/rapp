import 'dart:convert';
import 'dart:io';
import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/roundtable/roundtable_scene.dart';

import 'fake_rt.dart';

final w = lookupChatL10n(const Locale('zh'));

void main() {
  test('records_follow_contract_1', () {
    final b = ChatBoard.fromJson({
      'hosts': [
        hostJson('m1', 1, name: '阿远', last: {'at': 90, 'text': '在改登录页。', 'who': 'host'}),
        hostJson('m0', 0, name: '森·太一', fromHost: {'device': 'm1', 'label': '阿远', 'num': 'term:pty:m1', 'at': 950}),
        // A line from a terminal on its own device, and one too old: no line.
        hostJson('m2', 2, fromHost: {'device': null, 'label': '小弟', 'num': 'term:pty:9', 'at': 990}),
        hostJson('m3', 3, fromHost: {'device': 'm0', 'label': 'x', 'num': 'term:pty:m0', 'at': 1000 - 601}),
        {...hostJson('gone', 0), 'seat': null},
      ],
    });
    final rs = rtRecords(board: b, me: 'pad', call: '东家', summary: '都没事', now: 1000);
    for (final r in rs) {
      expect(r['scope'], '~roundtable');
      expect(r['layer'], 'personal');
      expect(r['by'], {'device': 'pad', 'who': 'program'});
      expect(r['at'], 1000);
    }
    final seats = [for (final r in rs) if (r['kind'] == 'seat' && r['key'] != 'me') r];
    expect([for (final r in seats) r['id']], ['seat:m0', 'seat:m1', 'seat:m2', 'seat:m3'], reason: 'near to far; no seat, no record');
    final a = seats[1];
    expect(a['key'], 'seat:m1');
    expect(a['title'], '阿远');
    expect(a['text'], '在改登录页。');
    expect(a['fields'], {'seat': 1});
    final me = rs.singleWhere((r) => r['id'] == 'me');
    expect(me['kind'], 'seat');
    expect(me['key'], 'me');
    expect(me['title'], '东家');
    expect(me['fields'], {'seat': -1});
    final sum = rs.singleWhere((r) => r['id'] == 'summary');
    expect([sum['kind'], sum['key'], sum['title']], ['summary', 'summary', '都没事']);
    final links = [for (final r in rs) if (r['type'] == 'link') r];
    expect(links, hasLength(1));
    expect(links.single['id'], 'line:m1:m0');
    expect(links.single['link'], {'from': 'seat:m1', 'to': 'seat:m0', 'rel': 'says'});
    // The time is not part of what changes.
    expect(rtRecordsSig(rs), rtRecordsSig(rtRecords(board: b, me: 'pad', call: '东家', summary: '都没事', now: 1003)));
  });

  test('rapp_seat_follows_contract_3', () {
    final now = DateTime.fromMillisecondsSinceEpoch(10000 * 1000);
    final b = ChatBoard.fromJson({
      'hosts': [
        {...hostJson('m0', 0, name: '森·太一', status: 'news', last: {'at': 9990, 'text': '周报写好了。', 'who': 'host'}), 'honor': true, 'lead': true},
        hostJson('m1', 1, name: 'abe', status: 'offline', staleAt: 10000 - 3 * 3600),
      ],
    });
    final m = MetricBoard.fromJson({
      'metrics': [
        {'who': 'm0', 'name': 'load', 'abbr': 'LD', 'value': 64.4, 'level': 'warn', 'at': 9000, 'ttl': 600, 'from': 'builtin'},
        {'who': 'm0', 'name': 'quota', 'abbr': 'TK', 'value': 10, 'level': 'danger', 'at': 10000 - 7200, 'ttl': 60, 'stale': true},
      ],
      'pick': {},
    });
    final scene = <String, Object?>{
      'nodes': [
        {'id': 'rt', 'type': 'group', 'x': 0, 'y': 0, 'width': 1480, 'height': 1140},
        for (final k in ['seat:m0', 'seat:m1', 'me', 'summary', 'seat:zz'])
          {'id': 'rt/k/$k', 'type': 'text', 'x': 0, 'y': 0, 'width': 10, 'height': 10, 'rapp': {'v': 1, 'key': k}},
      ],
      'edges': [],
    };
    final out = rtWithSeats(scene, w: w, board: b, metrics: m, call: '老板', now: now, holding: 'm1');
    Map node(String k) => (out['nodes'] as List).singleWhere((n) => (n as Map)['id'] == 'rt/k/$k') as Map;
    Map seat(String k) => (node(k)['rapp'] as Map)['seat'] as Map;
    expect(seat('seat:m0'), {
      'kind': 'host',
      'status': 'news',
      'initial': '森',
      'name': '森·太一',
      'device': 'dev-m0',
      'line': '周报写好了。',
      'strong': true,
      'marks': ['上位', '接话'],
      'bars': [
        {'abbr': 'LD', 'value': 64, 'level': 'warn'},
        {'abbr': 'TK', 'value': 10, 'level': 'danger', 'stale': true, 'words': '2 小时前'},
      ],
      'dim': true,
    });
    final off = seat('seat:m1');
    expect(off['status'], 'offline');
    expect(off['initial'], 'A');
    expect(off['note'], '离线 · 3 小时前');
    expect(off.containsKey('dim'), isFalse, reason: 'the held seat is not dimmed');
    expect(off['bars'], [
      {'abbr': 'LD', 'value': null, 'level': 'ok', 'words': '还没接入'},
      {'abbr': 'TK', 'value': null, 'level': 'ok', 'words': '还没接入'},
    ]);
    final me = seat('me');
    expect([me['kind'], me['name'], me['initial'], me['dim']], ['me', '老板', '老', true]);
    expect(seat('summary'), {'kind': 'summary', 'initial': '', 'name': '', 'text': '1 位有话说', 'enabled': true, 'rings': 1});
    expect(off['device'], 'dev-m1', reason: 'the device by its shown name');
    // A seat whose Host is not in the list keeps no rapp.seat; nothing of the source is lost.
    expect((node('seat:zz')['rapp'] as Map).containsKey('seat'), isFalse);
    expect((scene['nodes'] as List).length, (out['nodes'] as List).length);
  });

  test('the summary says how many rings the template laid the table out in', () {
    final b = ChatBoard.fromJson({'hosts': [hostJson('a', 0)]});
    Map<String, Object?> scene(Object? data) => {
          'nodes': [
            {'id': 'rt', 'type': 'group', 'x': 0, 'y': 0, 'width': 1480, 'height': 1140, 'rapp': {'v': 1, 'role': 'frame', 'template': 'roundtable', 'data': ?data}},
            {'id': 'rt/k/summary', 'type': 'text', 'x': 0, 'y': 0, 'width': 400, 'height': 60, 'rapp': {'v': 1, 'key': 'summary'}},
          ],
          'edges': [],
        };
    int rings(Object? data) {
      final out = rtWithSeats(scene(data), w: w, board: b, metrics: const MetricBoard(), call: '你', now: DateTime(2026));
      final n = (out['nodes'] as List).singleWhere((n) => (n as Map)['id'] == 'rt/k/summary') as Map;
      return ((n['rapp'] as Map)['seat'] as Map)['rings'] as int;
    }

    expect(rings({'rings': 2}), 2);
    expect(rings({'rings': 1}), 1);
    expect(rings(null), 1, reason: 'none said: one ring');
  });

  test('the summary says how many, or that all is quiet', () {
    ChatBoard b(List<String> s) => ChatBoard.fromJson({'hosts': [for (final (i, x) in s.indexed) hostJson('d$i', i, status: x)]});
    expect(rtSummary(w, b(['idle', 'working'])), (text: '都没事', enabled: false));
    expect(rtSummary(w, b(['needs_you', 'news', 'news'])).text, '1 件等你 · 2 位有话说');
    expect(rtSummary(w, b(['needs_you', 'needs_you'])).text, '2 件等你');
  });

  test('the owner is called as the seat of honour calls them, else the other side, else 你', () {
    final b = ChatBoard.fromJson({
      'hosts': [hostJson('a', 0), hostJson('b', 1), hostJson('c', 2)],
      'honor': 'a',
    });
    expect(rtCall(b, (d) => {'a': '峻哥', 'b': '老板'}[d], '你'), '峻哥');
    expect(rtCall(b, (d) => {'c': '同侧', 'b': '老板'}[d], '你'), '老板');
    expect(rtCall(b, (d) => {'c': '同侧'}[d], '你'), '你');
  });

  test('the default source is the example file', () {
    expect(jsonDecode(rtSourceText), isA<Map>());
    // Written by S4's group A; on a branch without it this test has nothing to compare with.
    final f = File('../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/roundtable.canvas');
    if (!f.existsSync()) {
      markTestSkipped('examples/roundtable.canvas is not on this branch yet (S4 group A writes it)');
      return;
    }
    expect(f.readAsStringSync().trimRight(), rtSourceText.trimRight());
  });

  test('a tap on a node is about its key; its side is the template\'s', () {
    final s = <String, Object?>{
      'nodes': [
        {'id': 'rt/k/seat:a', 'x': 100, 'width': 200, 'rapp': {'key': 'seat:a', 'data': {'ring': {'side': 'right'}}}},
        {'id': 'rt/k/seat:b', 'x': 100, 'width': 200, 'rapp': {'key': 'seat:b'}},
        {'id': 'rt/k/seat:c', 'x': 1100, 'width': 200, 'rapp': {'key': 'seat:c'}},
        {'id': 'rt', 'type': 'group', 'x': 0, 'width': 1480, 'rapp': {'template': 'roundtable'}},
      ],
      'edges': [],
    };
    expect(rtKeyOf(s, 'rt/k/seat:a'), 'seat:a');
    expect(rtKeyOf(s, 'rt/l/line:a:b'), 'line:a:b');
    expect(rtKeyOf(s, 'summary'), 'summary');
    expect(rtOnRight(s, 'seat:a'), isTrue, reason: 'ring.side says right');
    expect(rtOnRight(s, 'seat:b'), isFalse);
    expect(rtOnRight(s, 'seat:c'), isTrue);
    expect(rtOnRight(s, 'seat:d'), isNull);
  });
}
