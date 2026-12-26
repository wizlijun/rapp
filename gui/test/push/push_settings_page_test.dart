import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/push/push_coordinator.dart';
import 'package:rapp/push/push_native.dart';
import 'package:rapp/push/push_settings_page.dart';

import '../ui/helpers.dart';
import 'push_fakes.dart';

void main() {
  late Directory dir;
  late FakeNative native;
  setUp(() {
    log.clear();
    dir = Directory.systemTemp.createTempSync('push-page');
    native = FakeNative();
  });
  tearDown(() => dir.deleteSync(recursive: true));

  PushCoordinator make({required bool ios}) => PushCoordinator(
        ios: ios,
        file: '${dir.path}/push-phone.json',
        native: native,
        gateway: FakeGateway(),
        hub: FakeHub(),
        online: () => const ['d1'],
        muted: () => const {},
        go: (_, _) async {},
        needsList: () {},
      );

  Future<void> show(WidgetTester tester, PushCoordinator c) =>
      tester.pumpWidget(wrap(SizedBox(width: 600, child: SingleChildScrollView(child: PushSettingsBody(push: c)))));

  testWidgets('iOS: off, with what it sends; nothing asked until it is switched on', (tester) async {
    final c = make(ios: true);
    await show(tester, c);
    expect(find.text('推送通知'), findsOneWidget);
    expect(find.textContaining('只带件数，不带命令、会话名、电脑名'), findsOneWidget);
    expect(find.text('安静时段'), findsNothing);
    expect(log, isEmpty);
    native.tokenError = const PushNativeError('no_entitlement');
    await tester.runAsync(() => c.setOn(true));
    await tester.pump();
    expect(find.text('这个版本还收不到推送。'), findsOneWidget);
  });

  testWidgets('iOS on: quiet hours, 23:00 to 08:00 once switched on', (tester) async {
    final c = make(ios: true);
    await tester.runAsync(() => c.setOn(true));
    await show(tester, c);
    expect(find.text('安静时段'), findsOneWidget);
    await tester.tap(find.byKey(const Key('push-quiet')));
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
    await tester.pump();
    expect(c.settings.quietOn, isTrue);
    expect(find.text('23:00–08:00 不弹通知。'), findsOneWidget);
    expect(find.byKey(const Key('push-vendor')), findsNothing);
  });

  testWidgets('Android: 后台提醒, and the way to the phone maker\'s background settings', (tester) async {
    final c = make(ios: false);
    await show(tester, c);
    expect(find.text('后台提醒'), findsOneWidget);
    expect(find.textContaining('会多耗电'), findsOneWidget);
    await tester.tap(find.byKey(const Key('push-switch')));
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
    await tester.pump();
    expect(c.settings.on, isTrue);
    await tester.tap(find.byKey(const Key('push-vendor')));
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
    expect(log, contains('native:vendor'));
  });
}
