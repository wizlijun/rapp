import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/phone_shell.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/main_window.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/unlock.dart';

import '../fakes.dart';
import 'main_window_test.dart' show FakeFullscreen;

/// The Pad form in a landscape phone window with the soft keyboard up (spec §5.4): menus and dialogs with a text
/// field keep to what the keyboard leaves, and scroll if they need more.
void main() {
  const sizes = [Size(640, 360), Size(780, 360), Size(844, 390), Size(915, 412), Size(932, 430), Size(797, 411)];
  // A landscape IME on the emulator takes about 260 dp of a 412 dp window; 200 is a slimmer keyboard.
  const keyboards = [200.0, 260.0];

  for (final theme in themeOrder) {
    for (final size in sizes) {
      for (final kb in keyboards) {
        testWidgets('${theme.name} ${size.width.toInt()}x${size.height.toInt()} keyboard=$kb: open-apps menu, unlock prompt, label dialog, panel', (tester) async {
          final tmp = Directory.systemTemp.createTempSync('short_pad_kb_test');
          final t = FakeTransport();
          final port = FakeSessionPort();
          var sid = 0;
          t.onSend = (m) {
            if (m['cmd'] == 'hosts') {
              t.emit({'event': 'hosts', 'req': m['req'], 'hosts': [{'id': '111', 'name': 'mini'}]});
            } else if (m['cmd'] == 'apps') {
              t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': [
                {'app': 'desktop:', 'name': '桌面'},
                {'app': 'com.x.Notes', 'name': 'Notes'},
                {'app': 'com.x.Safari', 'name': 'Safari'},
              ]});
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
          tester.view.padding = const FakeViewPadding(top: 24);
          addTearDown(() {
            tester.view.reset();
            tester.view.resetPadding();
            tester.view.resetViewInsets();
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
          port.emit(const ReadyEvent(1, 'Safari'));
          await tester.pump();

          Future<void> keyboardUp() async {
            tester.view.viewInsets = FakeViewPadding(bottom: kb);
            await tester.pump(const Duration(milliseconds: 300));
          }

          void clean(String screen) => expect(tester.takeException(), isNull, reason: screen);

          // The overview's 打开应用 menu, then the typing into its filter.
          s.toggleOverview();
          await tester.pump(const Duration(milliseconds: 200));
          // The default 终端 and 桌面 cards push it below a short screen: scroll to it, as a finger would.
          await tester.ensureVisible(find.byKey(const Key('open-apps-111')));
          await tester.pump();
          await tester.tap(find.byKey(const Key('open-apps-111')));
          await tester.pump();
          await tester.runAsync(() async {
            for (var i = 0; i < 6; i++) {
              await Future<void>.delayed(Duration.zero);
            }
          });
          await tester.pump();
          expect(find.byKey(const Key('open-apps-menu')), findsOneWidget);
          // The user taps a field first, then the keyboard comes up: the field keeps its focus while the menu
          // goes tight, and the typing lands in it.
          bool focused(String key) => tester
              .widget<EditableText>(find.descendant(of: find.byKey(Key(key)), matching: find.byType(EditableText)))
              .focusNode
              .hasFocus;
          String typed(String key) => tester.widget<TextField>(find.byKey(Key(key))).controller!.text;
          await tester.showKeyboard(find.byKey(const Key('open-apps-filter')));
          await tester.pump();
          await keyboardUp();
          clean('open-apps menu, keyboard up');
          expect(focused('open-apps-filter'), isTrue, reason: 'filter still focused after keyboard up');
          tester.testTextInput.enterText('sa');
          await tester.pump(const Duration(milliseconds: 100));
          clean('open-apps menu, typed');
          expect(typed('open-apps-filter'), 'sa');
          tester.view.resetViewInsets();
          await tester.pump(const Duration(milliseconds: 300));
          await tester.showKeyboard(find.byKey(const Key('open-apps-bundle')));
          await tester.pump();
          await keyboardUp();
          expect(focused('open-apps-bundle'), isTrue, reason: 'bundle field still focused after keyboard up');
          tester.testTextInput.enterText('com.x.Mail');
          await tester.pump(const Duration(milliseconds: 100));
          expect(typed('open-apps-bundle'), 'com.x.Mail');
          // Every part of the menu can be reached: the bundle field and 设备详情 scroll into view.
          await tester.ensureVisible(find.byKey(const Key('open-apps-details')));
          await tester.pump();
          clean('open-apps menu, scrolled');
          await tester.sendKeyEvent(LogicalKeyboardKey.escape);
          await tester.pump(const Duration(milliseconds: 200));
          expect(find.byKey(const Key('open-apps-menu')), findsNothing);
          tester.view.resetViewInsets();
          await tester.pump();

          // The label dialog (two text fields).
          unawaited(showDialog<void>(
            context: tester.element(find.byType(MainWindow)),
            builder: (_) => LabelDialog(edit: LabelEdit(
              label: null, defaultTitle: 'Safari', save: (a, b) async {}, reset: () async {}, say: (_) {})),
          ));
          await tester.pump(const Duration(milliseconds: 200));
          await keyboardUp();
          clean('label dialog');
          Navigator.of(tester.element(find.byType(LabelDialog))).pop();
          await tester.pump(const Duration(milliseconds: 200));
          tester.view.resetViewInsets();
          await tester.pump();

          // The lock prompt: its password field is focused, so the keyboard comes up with it.
          s.toggleOverview();
          await tester.pump(const Duration(milliseconds: 200));
          port.emit(ScreenLockedEvent(1, true));
          await tester.runAsync(() => Future<void>.delayed(Duration.zero));
          await tester.pump();
          await keyboardUp();
          await tester.pump(const Duration(milliseconds: 300));
          expect(find.byType(UnlockDialog), findsOneWidget);
          clean('lock prompt');
          await tester.tap(find.text('取消'));
          await tester.pump(const Duration(milliseconds: 300));
          tester.view.resetViewInsets();
          await tester.pump();

          // The side panel with the keyboard up.
          for (final tab in [PanelTab.sessions, PanelTab.devices]) {
            s.togglePanel(tab);
            await tester.pump(const Duration(milliseconds: 200));
            await keyboardUp();
            clean('panel $tab');
            s.closePanel();
            tester.view.resetViewInsets();
            await tester.pump(const Duration(milliseconds: 200));
          }
          await tester.pump(const Duration(seconds: 1));
          await tester.pumpWidget(const SizedBox());
        });
      }
    }
  }
}
