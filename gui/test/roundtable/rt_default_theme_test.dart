// rt-entry (12-25): the round table always shows in the default theme, whatever the person picked for the app; the
// rest of the app keeps theirs, and their setting is not touched.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/roundtable/roundtable_page.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

void main() {
  testWidgets('Paper outside, the default theme on the round table; Paper again after it closes', (tester) async {
    final tmp = Directory.systemTemp.createTempSync('rt_theme_test');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final s = MainState(hub: null, data: DataDir(tmp.path), prefs: UiPrefs()..theme = RappTheme.paper);
    addTearDown(s.dispose);
    final paper = tokensFor(RappTheme.paper), def = tokensFor(defaultTheme);
    expect(def.bg, isNot(paper.bg));
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(s.prefs.theme),
      // As the app does: Paper's bold words and stillness over everything.
      builder: (context, child) => paperScope(context, s.prefs.theme, child!),
      home: Scaffold(
        body: Builder(
          builder: (context) => TextButton(key: const Key('go'), onPressed: () => openRoundtable(context, s), child: const Text('go')),
        ),
      ),
    ));
    await tester.tap(find.byKey(const Key('go')));
    await tester.pumpAndSettle();
    final inside = tester.element(find.byKey(const Key('rt-no-source')));
    final t = RappTokens.of(inside);
    expect(t.bg, def.bg);
    expect(t.eink, isFalse);
    expect(Theme.of(inside).brightness, Brightness.dark);
    // The canvas and the scene take their colours from the same tokens.
    expect(canvasTheme(t), canvasTheme(def.copyWith(textSize: t.textSize)));
    // Paper's bold words are Paper's, not the round table's.
    expect(MediaQuery.boldTextOf(inside), isFalse);
    expect(s.prefs.theme, RappTheme.paper);

    await tester.tap(find.byKey(const Key('rt-back')));
    await tester.pumpAndSettle();
    final outside = tester.element(find.byKey(const Key('go')));
    expect(RappTokens.of(outside).bg, paper.bg);
    expect(RappTokens.of(outside).eink, isTrue);
    expect(MediaQuery.boldTextOf(outside), isTrue);
    expect(s.prefs.theme, RappTheme.paper);
  });
}
