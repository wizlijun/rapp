import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/pages/sec_page.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/settings_page.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/side_panel.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import '../pages/sec_fixture.dart';
import 'platform_helpers.dart';

/// 全局设置 → 安全巡检 (security patrol spec §5.2), and the phone's 设置 → 安全巡检: the page reads the devices the hub knows.
void main() {
  late FakeTransport t;
  late HubClient hub;
  late MainState s;
  late Directory tmp;
  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('sec_side_panel_test');
    t = FakeTransport();
    hub = HubClient(t);
    t.onSend = (c) {
      if (c['cmd'] == 'sec_ls') t.emit({...secLsFixture()..remove('ok'), 'event': 'sec_ls', 'req': c['req'], 'id': c['id']});
    };
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '123456789', 'name': 'Brece M4'},
      ],
    });
    await flush();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
  });

  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  testWidgets('全局设置: sec-settings opens 安全巡检', (tester) async {
    await onPlatform(TargetPlatform.macOS, () async {
      await tester.binding.setSurfaceSize(const Size(900, 1400));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix, platform: TargetPlatform.macOS),
        home: Scaffold(body: SidePanel(state: s, devicesTab: const Text('devices-body'))),
      ));
      final row = find.byKey(const Key('sec-settings'));
      await tester.ensureVisible(row);
      expect(find.descendant(of: row, matching: find.text('安全巡检')), findsOneWidget);
      await tester.tap(row);
      await tester.runAsync(flush);
      await tester.pumpAndSettle();
      expect(find.byType(SecPage), findsOneWidget);
      expect(t.sent.where((c) => c['cmd'] == 'sec_ls').map((c) => c['id']), ['123456789']);
      expect(find.text('安全巡检：昨天 0 件高、2 件中、5 件低。还在熟悉你的设备'), findsOneWidget);
    });
  });

  testWidgets('the phone: 设置 has 安全巡检, and its page has no switch', (tester) async {
    await onPlatform(TargetPlatform.iOS, () async {
      tester.view.physicalSize = const Size(390, 844);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final nav = PhoneNav(s);
      addTearDown(nav.dispose);
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix, platform: TargetPlatform.iOS),
        home: Scaffold(body: SettingsPage(state: s, nav: nav)),
      ));
      final row = find.byKey(const Key('sec-settings'));
      await tester.scrollUntilVisible(row, 200, scrollable: find.byType(Scrollable).first);
      await tester.ensureVisible(row);
      await tester.pump();
      await tester.tap(row);
      await tester.runAsync(flush);
      await tester.pumpAndSettle();
      expect(find.byType(SecPage), findsOneWidget);
      expect(find.byKey(const Key('sec-switch')), findsNothing);
      expect(find.byKey(const Key('sec-scan')), findsOneWidget);
    });
  });
}
