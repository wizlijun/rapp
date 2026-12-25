// rt-theme (12-25): the round table follows the theme the person picked for the app (Terminal, Hologram, Paper…), Paper's
// bold words and stillness included. Its canvas takes the app theme's own look, never 画布's 浅色/深色 (prefs.canvasLook).
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/roundtable/roundtable_page.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../canvas/fake_canvas.dart' show FakePane;
import '../fakes.dart';

void main() {
  Future<void> flush() => Future<void>.delayed(Duration.zero);

  MainState newState(WidgetTester tester, RappTheme theme, {HubClient? hub}) {
    final tmp = Directory.systemTemp.createTempSync('rt_theme_test');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs()..theme = theme);
    addTearDown(s.dispose);
    return s;
  }

  /// The app as main.dart builds it: [theme]'s ThemeData, Paper's scope over everything, a button that opens the table.
  Widget app(MainState s, ValueNotifier<RappTheme> theme) => ValueListenableBuilder(
        valueListenable: theme,
        builder: (_, th, _) => MaterialApp(
          theme: themeDataFor(th),
          builder: (context, child) => paperScope(context, th, child!),
          home: Scaffold(
            body: Builder(
              builder: (context) =>
                  TextButton(key: const Key('go'), onPressed: () => openRoundtable(context, s), child: const Text('go')),
            ),
          ),
        ),
      );

  Future<BuildContext> open(WidgetTester tester) async {
    await tester.tap(find.byKey(const Key('go')));
    await tester.pumpAndSettle();
    return tester.element(find.byKey(const Key('rt-back')));
  }

  testWidgets('Paper for the app, Paper on the round table: its bold words and stillness too', (tester) async {
    final s = newState(tester, RappTheme.paper);
    await tester.pumpWidget(app(s, ValueNotifier(RappTheme.paper)));
    final inside = await open(tester);
    final t = RappTokens.of(inside), paper = tokensFor(RappTheme.paper);
    expect(t.bg, paper.bg);
    expect(t.eink, isTrue);
    expect(Theme.of(inside).brightness, themeDataFor(RappTheme.paper).brightness);
    expect(MediaQuery.boldTextOf(inside), isTrue);
    expect(MediaQuery.disableAnimationsOf(inside), isTrue);
    expect(s.prefs.theme, RappTheme.paper);
  });

  testWidgets('Hologram for the app, Hologram on the round table', (tester) async {
    final s = newState(tester, RappTheme.avatar);
    await tester.pumpWidget(app(s, ValueNotifier(RappTheme.avatar)));
    final inside = await open(tester);
    final t = RappTokens.of(inside), holo = tokensFor(RappTheme.avatar);
    expect(holo.bg, isNot(tokensFor(defaultTheme).bg));
    expect(t.bg, holo.bg);
    expect(t.eink, isFalse);
    expect(MediaQuery.boldTextOf(inside), isFalse);
  });

  testWidgets('the canvas takes the app theme, not 画布\'s 浅色', (tester) async {
    final savedPane = newCanvasPane;
    addTearDown(() => newCanvasPane = savedPane);
    final panes = <FakePane>[];
    newCanvasPane = () {
      final p = FakePane(() => Duration.zero);
      panes.add(p);
      return p;
    };
    final tr = FakeTransport();
    tr.onSend = (m) {
      if (m['req'] is int) tr.emit({'event': 'error', 'req': m['req'], 'error': 'test'});
    };
    final s = newState(tester, RappTheme.matrix, hub: HubClient(tr));
    s.setCanvasLook(CanvasLook.light);
    final theme = ValueNotifier(RappTheme.matrix);
    await tester.pumpWidget(app(s, theme));
    await open(tester);
    await tester.runAsync(flush);
    final pane = panes.single;
    // The app goes Hologram while the table is up: the canvas hears Hologram's own look.
    theme.value = RappTheme.avatar;
    await tester.pumpAndSettle();
    final inside = tester.element(find.byKey(const Key('rt-back')));
    final t = RappTokens.of(inside);
    expect(t.bg, tokensFor(RappTheme.avatar).bg);
    expect(canvasTheme(t, CanvasLook.light), isNot(canvasTheme(t)));
    expect(pane.themes.last, canvasTheme(t));
    expect(pane.themes.last, isNot(canvasTheme(t, CanvasLook.light)));
    // 画布 set to 深色 meanwhile: the table's canvas is told nothing.
    final told = pane.themes.length;
    s.setCanvasLook(CanvasLook.dark);
    await tester.pumpAndSettle();
    expect(pane.themes.length, told);
    expect(s.prefs.canvasLook, CanvasLook.dark);
  });
}
