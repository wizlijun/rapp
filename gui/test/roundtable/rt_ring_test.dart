// The round table's rings on the app's side (rt-ring 12-25): what chat_ls says of the first ring and when each Host
// started, the owner's record that tells the derivation, the seats behind the first ring folded, and 「第一圈坐几位」.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_source.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/roundtable/roundtable_scene.dart';
import 'package:rapp/roundtable/rt_first.dart';
import 'package:rapp/ui/tokens.dart';

import 'fake_rt.dart';

final w = lookupChatL10n(const Locale('zh'));

void main() {
  test('chat_ls: the first ring, when each started, a device never connected to', () {
    final b = ChatBoard.fromJson({
      'first': 4,
      'hosts': [
        {...hostJson('a', 0), 'joined': '2026-12-04', 'since': 1798190000},
        {...hostJson('x', 1, status: 'offline'), 'error': 'unknown device'},
      ],
    });
    expect(b.first, 4);
    expect((b.hosts[0].joined, b.hosts[0].since, b.hosts[0].unknownDevice), ('2026-12-04', 1798190000, false));
    expect((b.hosts[1].joined, b.hosts[1].unknownDevice), (null, true));
    // An older service says none: 6; out of 3…8: the nearest.
    expect(ChatBoard.fromJson({'hosts': []}).first, rtFirstDefault);
    expect(ChatBoard.fromJson({'first': 12}).first, rtFirstMax);
    expect(ChatBoard.fromJson({'first': 1}).first, rtFirstMin);
    expect((rtFirstDefault, rtFirstMin, rtFirstMax), (6, 3, 8));
  });

  test('the owner\'s record tells the derivation how many the first ring holds', () {
    final b = ChatBoard.fromJson({'first': 5, 'hosts': [hostJson('a', 0)]});
    final me = rtRecords(board: b, me: 'pad', call: '东家', summary: '都没事', now: 1000).firstWhere((r) => r['key'] == rtMeKey);
    expect(me['fields'], {'seat': -1, 'first': 5});
  });

  test('a seat behind the first ring is folded; a device never connected to says so', () {
    final h = ChatHost.fromJson({...hostJson('a', 7, status: 'news', last: {'at': 990, 'text': '周报写好了。', 'who': 'host'})})!;
    final m = MetricBoard(metrics: const []);
    final now = DateTime.fromMillisecondsSinceEpoch(1000 * 1000);
    expect(rtHostSeat(w, h, m, now).containsKey('fold'), isFalse);
    final s = rtHostSeat(w, h, m, now, behind: true);
    expect((s['fold'], s['line']), (true, '周报写好了。'));
    final x = ChatHost.fromJson({...hostJson('x', 1, status: 'offline'), 'device_name': 'Xiaobu', 'error': 'unknown device'})!;
    expect(rtHostSeat(w, x, m, now)['note'], w.chatWhyNotLinked('Xiaobu'));
    expect(w.chatWhyNotLinked('Xiaobu'), '这台设备没连过 Xiaobu，连上才能说话');
    // A device this phone or tablet does not reach (rt-reach): said so, not 「离线」.
    final y = ChatHost.fromJson({...hostJson('y', 2, status: 'offline'), 'error': 'not reached'})!;
    expect(rtHostSeat(w, y, m, now)['note'], '本机没连上它');
    // Behind: the derivation's ring 1 or more.
    Map<String, Object?> node(Object? ring) => {
          'rapp': {'data': {'ring': {'spot': 'seat', 'ring': ring}}},
        };
    expect([rtBehind(node(0)), rtBehind(node(1)), rtBehind(node(3)), rtBehind(node(null)), rtBehind(null)], [false, true, true, false, false]);
    // rapp.seat of a scene puts fold on the seats behind only.
    final b = ChatBoard.fromJson({'hosts': [hostJson('a', 0), hostJson('b', 6)]});
    Map<String, Object?> seat(String dev, int ring) => {
          'id': 'rt/k/seat:$dev', 'type': 'text', 'x': 0, 'y': 0, 'width': 220, 'height': 216,
          'rapp': {'v': 1, 'role': 'card', 'frame': 'rt', 'key': 'seat:$dev', 'data': {'ring': {'spot': 'seat', 'slot': 0, 'ring': ring}}},
        };
    final scene = {
      'nodes': [
        {'id': 'rt', 'type': 'group', 'x': 0, 'y': 0, 'width': 1480, 'height': 1140,
          'rapp': {'v': 1, 'role': 'frame', 'template': 'roundtable', 'data': {'rings': 3}}},
        seat('a', 0),
        seat('b', 1),
      ],
    };
    final out = rtWithSeats(scene, w: w, board: b, metrics: m, call: '东家', now: now);
    final seats = {for (final n in (out['nodes'] as List).skip(1)) ((n as Map)['rapp'] as Map)['key']: (n['rapp'] as Map)['seat'] as Map};
    expect((seats['seat:a']!['fold'], seats['seat:b']!['fold']), (null, true));
    expect(rtRings(scene), 3);
  });

  testWidgets('第一圈坐几位: asked once, picked, back as it was and why when it did not go', (tester) async {
    final chat = FakeChat([])..firstIs = 5;
    final told = <String>[];
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: Scaffold(body: RtFirstDropdown(source: chat, tell: told.add)),
    ));
    await tester.pump();
    expect(find.text(w.rtFirstIs(5)), findsOneWidget);
    await tester.tap(find.byKey(const Key('rt-first-dropdown')));
    await tester.pumpAndSettle();
    for (var n = rtFirstMin; n <= rtFirstMax; n++) {
      expect(find.text(w.rtFirstSeats(n)), findsWidgets);
    }
    await tester.tap(find.text(w.rtFirstSeats(3)).last);
    await tester.pumpAndSettle();
    expect(chat.firstSet, [3]);
    expect(find.text(w.rtFirstIs(3)), findsOneWidget);
    // An older service: back to 3, and why.
    chat.firstFails = ChatException('old version');
    await tester.tap(find.byKey(const Key('rt-first-dropdown')));
    await tester.pumpAndSettle();
    await tester.tap(find.text(w.rtFirstSeats(8)).last);
    await tester.pumpAndSettle();
    expect(find.text(w.rtFirstIs(3)), findsOneWidget);
    expect(told, [w.rtFirstNot(w.chatWhyOld)]);
    // Nothing to ask: not shown.
    await tester.pumpWidget(MaterialApp(home: Scaffold(body: RtFirstDropdown(source: null, tell: told.add))));
    expect(find.byKey(const Key('rt-first-dropdown')), findsNothing);
  });
}
