import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/composer_panel.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/phone_shell.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/main_window.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/side_panel.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/top_bar.dart';
import 'package:rapp/ui/unlock.dart';

import '../fakes.dart';
import 'main_window_test.dart' show FakeFullscreen;

/// 600 wide is the narrowest a window can show the Pad form (the top bar never gets under it there).
/// The Pad form inside a landscape phone window (360 to 430 tall), as the manual 「平板」 button shows it (spec §5.4).
void main() {
  const sizes = [Size(640, 360), Size(780, 360), Size(600, 390), Size(844, 390), Size(852, 393), Size(915, 412), Size(932, 430), Size(797, 411)];

  for (final theme in themeOrder) {
    for (final size in sizes) {
      for (final top in [0.0, 24.0]) {
        testWidgets('${theme.name} ${size.width.toInt()}x${size.height.toInt()} top=$top: overview, panel, stage with composer', (tester) async {
          final tmp = Directory.systemTemp.createTempSync('short_pad_test');
          final t = FakeTransport();
          final port = FakeSessionPort();
          var sid = 0;
          t.onSend = (m) {
            if (m['cmd'] == 'hosts') {
              t.emit({'event': 'hosts', 'req': m['req'], 'hosts': [{'id': '111', 'name': 'mini'}]});
            } else if (m['cmd'] == 'open') {
              t.emit({'event': 'opened', 'req': m['req'], 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'port': 5001, 'token': 'tk'});
            }
          };
          final s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), port: port, unlockStore: UnlockStore(supported: false, memory: false));
          final nav = PhoneNav(s);
          addTearDown(() {
            nav.dispose();
            s.dispose();
            tmp.deleteSync(recursive: true);
          });
          s.setTheme(theme);
          tester.view.physicalSize = size;
          tester.view.devicePixelRatio = 1;
          tester.view.padding = FakeViewPadding(top: top);
          addTearDown(() {
            tester.view.reset();
            tester.view.resetPadding();
          });
          await tester.runAsync(() async {
            await s.openOrSwitch('111', 'Safari', 'Safari');
            for (var i = 0; i < 4; i++) {
              await Future<void>.delayed(Duration.zero);
            }
          });
          await tester.pumpWidget(MaterialApp(
            theme: themeDataFor(theme),
            home: phoneFormSwitch(
              state: s,
              nav: nav,
              data: DataDir(tmp.path),
              pad: (_) => MainWindow(state: s, monitor: null, control: null, fullscreen: FakeFullscreen(), formChoice: nav.form),
            ),
          ));
          await tester.pump();
          nav.form.wantPad();
          await tester.pump();
          await tester.pump(const Duration(milliseconds: 500));
          expect(find.byType(MainWindow), findsOneWidget);
          expect(find.byKey(const Key('phone-form-button')), findsOneWidget);
          port.emit(const ReadyEvent(1, 'Safari'));
          port.emit(WindowsEvent(1, [
            const RemoteWindow(
              id: 5, parent: 0, kind: WindowKind.normal, title: 'w', rect: Rect.fromLTWH(0, 0, 800, 600),
              titleBar: 28, resizable: true, focused: true, texture: 42, visible: Rect.fromLTWH(0, 0, 1, 1),
            ),
          ]));
          await tester.pump();
          await tester.pump();

          void clean(String screen) {
            expect(tester.takeException(), isNull, reason: screen);
            // Every tappable control of the top bar is as big as the Pad's standard (48).
            final bar = find.descendant(of: find.byType(TopBar), matching: find.byWidgetPredicate((w) => w is IconButton || w is ButtonStyleButton));
            for (final e in bar.evaluate()) {
              final sz = tester.getSize(find.byElementPredicate((x) => x == e));
              expect(sz.height, greaterThanOrEqualTo(48), reason: '$screen ${e.widget.key}');
              expect(sz.width, greaterThanOrEqualTo(48), reason: '$screen ${e.widget.key}');
            }
            for (final k in ['phone-form-button']) {
              final sz = tester.getSize(find.byKey(Key(k)));
              expect(sz.shortestSide, greaterThanOrEqualTo(48), reason: '$screen $k');
            }
          }

          // The stage with the composer open.
          clean('stage');
          await tester.tap(find.byKey(const Key('composer-open')));
          await tester.pump(const Duration(milliseconds: 200));
          expect(find.byType(ComposerPanel), findsOneWidget);
          clean('composer');
          // The side panel, both tabs.
          for (final tab in [PanelTab.sessions, PanelTab.devices]) {
            s.togglePanel(tab);
            await tester.pump(const Duration(milliseconds: 200));
            expect(find.byType(SidePanel), findsOneWidget);
            clean('panel $tab');
            s.closePanel();
            await tester.pump(const Duration(milliseconds: 200));
          }
          // The overview.
          s.toggleOverview();
          await tester.pump(const Duration(milliseconds: 200));
          clean('overview');
          await tester.pump(const Duration(seconds: 1));
          await tester.pumpWidget(const SizedBox());
        });
      }
    }
  }
}
