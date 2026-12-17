import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/pages/trust_page.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/trust_model.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/side_panel.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import 'platform_helpers.dart';

/// SF-261213-08: the computer's 「放行」 reaches other devices through its own hub.
void main() {
  group('the computer\'s 放行', () {
    late FakeTransport t;
    late HubClient hub;
    late MainState s;
    late Directory tmp;
    Future<void> flush() => Future<void>.delayed(Duration.zero);

    setUp(() async {
      tmp = Directory.systemTemp.createTempSync('trust_devices_side_panel_test');
      Directory('${tmp.path}/local').createSync();
      File('${tmp.path}/local/service.json').writeAsStringSync('{"id":"dev1"}');
      t = FakeTransport();
      hub = HubClient(t);
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': '111', 'name': 'mini'},
        ],
      });
      await flush();
      s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
    });

    tearDown(() {
      s.dispose();
      tmp.deleteSync(recursive: true);
    });

    /// Answers the hub's last `cmd` with an empty page.
    Future<Map<String, dynamic>> answerLast(WidgetTester tester, String cmd) async {
      await tester.runAsync(flush);
      final sent = t.sent.lastWhere((m) => m['cmd'] == cmd);
      t.emit({'event': 'trust', 'req': sent['req'], 'page': {'ok': true, 'open': <Object>[]}});
      await tester.runAsync(flush);
      await tester.pumpAndSettle();
      return sent;
    }

    testWidgets('with another device the hub knows, pick it first; opening a kind there goes through the hub',
        (tester) async {
      await onPlatform(TargetPlatform.macOS, () async {
        await tester.binding.setSurfaceSize(const Size(900, 1400));
        addTearDown(() => tester.binding.setSurfaceSize(null));
        await tester.pumpWidget(MaterialApp(
          theme: themeDataFor(RappTheme.matrix, platform: TargetPlatform.macOS),
          home: Scaffold(body: SidePanel(state: s, devicesTab: const Text('devices-body'))),
        ));
        final row = find.byKey(const Key('trust-settings'));
        await tester.ensureVisible(row);
        await tester.tap(row);
        await tester.pumpAndSettle();
        expect(find.byType(TrustDevicesPage), findsOneWidget);
        await tester.tap(find.byKey(const Key('trust-device-mini')));
        await tester.pumpAndSettle();
        await answerLast(tester, 'trust');
        final kind = trustBuiltin.first.$1;
        await tester.tap(find.byKey(Key('trust-builtin-$kind')));
        final sent = await answerLast(tester, 'set_trust');
        expect((sent['id'], sent['kind'], sent['open']), ('111', kind, true));
      });
    });
  });
}
