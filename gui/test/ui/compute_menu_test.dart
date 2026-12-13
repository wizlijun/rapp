// 今日算力's menu (SF-261213-23): 刷新 makes every device read again; the menu opens under the block, to the right
// when there is room.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ai_usage_model.dart' show aiUnix;
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/ai_usage_detail.dart' show AiUsageDetail;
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
  Map<String, dynamic> snap(int at, {int busy = 372}) {
    final base = aiSnapshot(at: at);
    return {...base, 'today': {...(base['today'] as Map<String, dynamic>), 'date': '2026-12-13', 'busy_min': busy}};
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
}
