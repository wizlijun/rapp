// 今日算力's menu (SF-261213-23): 刷新 makes every device read again; the menu opens under the block, to the right
// when there is room.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ai_usage_model.dart' show aiUnix;
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/ai_usage_detail.dart' show AiUsageDetail;
import 'package:rapp/ui/compute_today.dart' show computeTip;
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';

import '../ai_usage_fixture.dart';
import '../fakes.dart';
import 'helpers.dart';

void main() {
  late FakeTransport t;
  late MainState s;
  late Directory tmp;
  final epoch = DateTime(2026, 12, 13, 15);
  final nowU = aiUnix(epoch);
  // Refreshes the hub was asked for, answered by the test.
  final refreshes = <Map<String, dynamic>>[];
  Future<void> flush() => Future<void>.delayed(Duration.zero);

  // A snapshot of today (the viewer's day) made at [at].
  Map<String, dynamic> snap(int at, {int busy = 372, int work = 744}) {
    final base = aiSnapshot(at: at);
    return {
      ...base,
      'today': {...(base['today'] as Map<String, dynamic>), 'date': '2026-12-13', 'busy_min': busy, 'work_min': work},
    };
  }

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('compute_menu_test');
    refreshes.clear();
  });

  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Future<void> boot(WidgetTester tester, List<Map<String, String>> hosts, {double width = 1194}) async {
    tester.view.physicalSize = Size(width, 834);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    t = FakeTransport();
    t.onSend = (m) {
      switch (m['cmd']) {
        case 'hosts':
          t.emit({'event': 'hosts', 'req': m['req'], 'hosts': hosts});
        case 'apps':
          t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
        case 'ai_usage_tasks':
          t.emit({'event': 'ai_usage_tasks', 'req': m['req'], 'id': m['id'], 'tasks': []});
        case 'ai_usage_refresh':
          refreshes.add(m);
      }
    };
    s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => epoch);
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
    });
    for (final h in hosts) {
      t.emit({'event': 'ai_usage', 'id': h['id'], ...snap(nowU - 60)});
    }
    await tester.runAsync(() async {
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    s.toggleOverview();
    await tester.pumpWidget(wrap(SizedBox(width: width, height: 700, child: Overview(state: s))));
    await tester.pump();
  }

  Future<void> settle(WidgetTester tester) async {
    await tester.runAsync(() async {
      for (var i = 0; i < 6; i++) {
        await flush();
      }
    });
    await tester.pump();
  }

  Future<void> open(WidgetTester tester) async {
    await tester.tap(find.byKey(const Key('count-compute')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
  }

  String word(WidgetTester tester) => tester.widget<Text>(find.byKey(const Key('compute-refresh-word'))).data!;

  testWidgets('刷新 asks every device to read again, turns while it waits, and names the one it could not read',
      (tester) async {
    await boot(tester, [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'air'},
    ]);
    await open(tester);
    expect(find.byKey(const Key('compute-menu')), findsOneWidget);
    expect(find.byKey(const Key('compute-device-m1')), findsOneWidget);
    expect(find.byKey(const Key('compute-device-m2')), findsOneWidget);
    expect(find.byKey(const Key('compute-summed')), findsOneWidget, reason: 'two devices: said to be added up');
    final before = word(tester);
    expect(before, '刷新 · 最后更新 14:59');

    await tester.tap(find.byKey(const Key('compute-refresh')));
    await tester.pump();
    expect({for (final r in refreshes) r['id']}, {'m1', 'm2'}, reason: 'each device is asked to read again');
    expect(find.byKey(const Key('compute-refreshing')), findsOneWidget);
    expect(word(tester), '正在刷新…');

    // mini answers with numbers made now; air cannot be reached.
    final m1 = refreshes.firstWhere((r) => r['id'] == 'm1'), m2 = refreshes.firstWhere((r) => r['id'] == 'm2');
    t.emit({'event': 'ai_usage', 'req': m1['req'], 'id': 'm1', ...snap(nowU, busy: 400)});
    t.emit({'event': 'error', 'req': m2['req'], 'error': 'connect timed out'});
    await settle(tester);
    expect(find.byKey(const Key('compute-refreshing')), findsNothing);
    expect(tester.widget<Text>(find.byKey(const Key('compute-failed'))).data, '读不到：air');
    expect(word(tester), '刷新 · 最后更新 15:00');
    expect(word(tester), isNot(before));
    // Its tasks were fetched again too (to count a session once).
    expect(t.sent.where((m) => m['cmd'] == 'ai_usage_tasks' && m['id'] == 'm1'), isNotEmpty);
  });

  Rect rectOf(WidgetTester tester, Finder f) => tester.getRect(f);

  testWidgets('with room on the right the menu drops from the block\'s bottom-left corner to the right', (tester) async {
    await boot(tester, [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'air'},
    ]);
    await open(tester);
    final cell = rectOf(tester, find.byKey(const Key('count-compute')));
    final menu = rectOf(tester, find.byKey(const Key('compute-menu')));
    expect(menu.left, greaterThanOrEqualTo(cell.left));
    expect(menu.left, cell.left);
    expect(menu.top, greaterThanOrEqualTo(cell.bottom));
    expect(menu.right, greaterThan(cell.right), reason: 'it opens to the right');
    // A device's row opens its detail.
    await tester.tap(find.byKey(const Key('compute-device-m2')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.byKey(const Key('compute-menu')), findsNothing);
    expect(find.byType(AiUsageDetail), findsOneWidget);
  });

  testWidgets('without room on the right it opens to the left, still under the block', (tester) async {
    await boot(tester, [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'air'},
    ], width: 640);
    await open(tester);
    final cell = rectOf(tester, find.byKey(const Key('count-compute')));
    final menu = rectOf(tester, find.byKey(const Key('compute-menu')));
    expect(menu.left, lessThan(cell.left));
    expect(menu.right, closeTo(cell.right, 0.5));
    expect(menu.top, greaterThanOrEqualTo(cell.bottom));
    expect(menu.right, lessThanOrEqualTo(640));
  });

  testWidgets('one device opens its detail at once', (tester) async {
    await boot(tester, [
      {'id': 'm1', 'name': 'mini'},
    ]);
    await open(tester);
    expect(find.byKey(const Key('compute-menu')), findsNothing);
    expect(find.byType(AiUsageDetail), findsOneWidget);
  });

  // SF-261213-27: 工时 / 忙碌.
  String textOf(WidgetTester tester, String key) => tester.widget<Text>(find.byKey(Key(key))).data!;

  // The words the block shows under its value (the one Text inside its sub line).
  String subOf(WidgetTester tester) => tester
      .widget<Text>(find.descendant(of: find.byKey(const Key('count-compute-sub')), matching: find.byType(Text)))
      .data!;

  testWidgets('the block says 工时 / 忙碌, 工时 first, with the words under it and what they mean on a hover', (tester) async {
    await boot(tester, [
      {'id': 'm1', 'name': 'mini'},
    ]);
    expect(textOf(tester, 'count-compute-value'), '12.4h / 6.2h');
    // The words beside the title say what the two numbers are; the line under them keeps the tasks first.
    expect(textOf(tester, 'count-compute-note'), '工时 / 忙碌');
    expect(subOf(tester), startsWith('7 个任务'));
    final tip = tester.widget<Tooltip>(
        find.ancestor(of: find.byKey(const Key('count-compute')), matching: find.byType(Tooltip)).first);
    expect(tip.message, computeTip);
    expect(computeTip, contains('工时是各任务时长相加'));
    expect(computeTip, contains('忙碌是有任务在跑的真实时间'));
  });

  testWidgets('every row of the menu has both numbers, the offline one and the out-of-date one too', (tester) async {
    await boot(tester, [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'air'},
      {'id': 'm3', 'name': 'linux'},
    ]);
    // air's numbers are 45 minutes old; linux went offline with its numbers of today.
    t.emit({'event': 'ai_usage', 'id': 'm2', ...snap(nowU - 45 * 60, busy: 300, work: 600)});
    t.emit({'event': 'ai_usage', 'id': 'm3', 'gone': true});
    await settle(tester);
    // Counted: mini and linux, 744 + 744 min of 工时, 372 + 372 of 忙碌.
    expect(textOf(tester, 'count-compute-value'), '24.8h / 12.4h');
    await open(tester);
    expect(textOf(tester, 'compute-head'), '工时 / 忙碌');
    expect(textOf(tester, 'compute-pair-m1'), '12.4h / 6.2h');
    expect(textOf(tester, 'compute-pair-m2'), '10.0h / 5.0h');
    expect(textOf(tester, 'compute-line-m2'), contains('没算'));
    expect(textOf(tester, 'compute-pair-m3'), '12.4h / 6.2h');
    expect(textOf(tester, 'compute-line-m3'), contains('离线'));
    // The numbers sit on the row's first line, whole, inside the menu.
    final menu = tester.getRect(find.byKey(const Key('compute-menu')));
    for (final id in ['m1', 'm2', 'm3']) {
      final r = tester.getRect(find.byKey(Key('compute-pair-$id')));
      expect(menu.contains(r.topLeft) && menu.contains(r.bottomRight - const Offset(0.01, 0.01)), isTrue, reason: id);
    }
  });

  for (final width in [320.0, 390.0]) {
    testWidgets('at ${width.toInt()} wide both numbers show whole: no ellipsis, no overflow', (tester) async {
      await boot(tester, [
        {'id': 'm1', 'name': 'mini'},
      ], width: width);
      expect(tester.takeException(), isNull);
      // The first row scrolls sideways this narrow: bring 今日算力 into view.
      await tester.dragUntilVisible(find.byKey(const Key('count-compute')),
          find.descendant(of: find.byKey(const Key('counts')), matching: find.byType(Scrollable)), const Offset(-80, 0));
      await tester.pump();
      final value = find.byKey(const Key('count-compute-value'));
      expect(tester.widget<Text>(value).data, '12.4h / 6.2h');
      expect(tester.widget<Text>(value).overflow, isNot(TextOverflow.ellipsis));
      // Drawn inside its block (shrunk when it must be, never cut).
      final cell = tester.getRect(find.byKey(const Key('count-compute')));
      final drawn = tester.getRect(value);
      expect(drawn.left, greaterThanOrEqualTo(cell.left));
      expect(drawn.right, lessThanOrEqualTo(cell.right));
      // 「工时 / 忙碌」 still says what they are; the line under them drops what does not fit, whole parts only.
      expect(textOf(tester, 'count-compute-note'), '工时 / 忙碌');
      final note = tester.getRect(find.byKey(const Key('count-compute-note')));
      expect(note.right, lessThanOrEqualTo(cell.right));
      final sub = subOf(tester);
      expect(sub, isNot(contains('…')));
      expect(r'7 个任务 · ≈$41.3'.startsWith(sub), isTrue, reason: sub);
      expect(sub, startsWith('7 个任务'));
      final subRect = tester.getRect(find.descendant(of: find.byKey(const Key('count-compute-sub')), matching: find.byType(Text)));
      expect(subRect.right, lessThanOrEqualTo(cell.right));
    });
  }

  testWidgets('a block too narrow for the tasks and the cost drops the cost first, the numbers stay whole', (tester) async {
    // The blocks share the width down to 108 each (below that they scroll sideways at 150): 6 blocks just over it.
    await boot(tester, [
      {'id': 'm1', 'name': 'mini'},
    ], width: 7 * 12 + 6 * 108.5);
    expect(tester.takeException(), isNull);
    final sub = subOf(tester);
    expect(sub, '7 个任务', reason: 'the cost goes first');
    expect(textOf(tester, 'count-compute-note'), '工时 / 忙碌');
    expect(textOf(tester, 'count-compute-value'), '12.4h / 6.2h');
  });
}
