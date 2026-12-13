// 「汇报位置」开关和它下面那一行（pos report spec §5.1–§5.3）。
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/pos/pos_reporter.dart';
import 'package:rapp/pos/pos_settings_row.dart';

import '../ui/helpers.dart';
import 'pos_reporter_test.dart' show FakeSource;

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('pos_row_test'));
  tearDown(() => tmp.deleteSync(recursive: true));

  PosReporter make(FakeSource src, {String os = 'ios'}) => PosReporter(
        localDir: tmp.path,
        device: () => '537063009',
        os: os,
        source: src,
        canFetch: () => true,
        clock: () => DateTime(2026, 12, 14, 14, 30),
      );

  Future<void> pump(WidgetTester tester, PosReporter r) async {
    await tester.pumpWidget(wrap(SizedBox(width: 600, child: PosSettingsRow(reporter: r))));
  }

  testWidgets('off: the switch and what it does', (tester) async {
    final r = make(FakeSource());
    await pump(tester, r);
    expect(find.text('汇报位置'), findsOneWidget);
    expect(find.text('打开后，你点卡片时顺带记下所在位置，交给中心服务。30 分钟最多记一次，没挪地方不重复交。'), findsOneWidget);
    expect(find.text('去设置'), findsNothing);
  });

  testWidgets('no permission: red reason and 去设置', (tester) async {
    final src = FakeSource([FakeSource.fail('denied')]);
    final r = make(src);
    await tester.runAsync(() => r.setEnabled(true));
    await pump(tester, r);
    final line = tester.widget<Text>(find.text('取不到位置：没给 rApp 定位权限'));
    expect(line.style?.color, isNot(tester.widget<Text>(find.text('汇报位置')).style?.color));
    expect(find.text('去设置'), findsOneWidget);
    await tester.tap(find.text('去设置'));
    await tester.pump();
    expect(src.settings, 1);
  });

  testWidgets('location services off on a Mac: says Mac, with 去设置', (tester) async {
    final r = make(FakeSource([FakeSource.fail('off')]), os: 'macos');
    await tester.runAsync(() => r.setEnabled(true));
    await pump(tester, r);
    expect(find.text('取不到位置：这台 Mac 的定位服务关着'), findsOneWidget);
    expect(find.text('去设置'), findsOneWidget);
  });

  testWidgets('timeout: no 去设置', (tester) async {
    final r = make(FakeSource([FakeSource.fail('timeout')]));
    await tester.runAsync(() => r.setEnabled(true));
    await pump(tester, r);
    expect(find.text('取不到位置：15 秒没定到，换个地方再试'), findsOneWidget);
    expect(find.text('去设置'), findsNothing);
  });

  testWidgets('the switch turns it on and the line follows', (tester) async {
    final r = make(FakeSource());
    await pump(tester, r);
    await tester.tap(find.byKey(const Key('pos-switch')));
    await tester.runAsync(() async {
      // The save and the fake fetch are real async work: let them land.
      for (var i = 0; i < 50 && !(r.enabled && r.status is! PosIdle && !r.busy); i++) {
        await Future<void>.delayed(const Duration(milliseconds: 10));
      }
      await r.settled();
    });
    await tester.pump();
    expect(r.enabled, isTrue);
    expect(find.text('14:30 记下了，还没交给中心服务（攒了 1 条）'), findsOneWidget);
  });
}
