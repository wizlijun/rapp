import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/layout/peek_bar.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';
import '../ui/helpers.dart';

void main() {
  late Directory tmp;
  late FakeTransport t;
  late HubClient hub;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  Map<String, dynamic> row(String name) => {'id': 'term:pty:$name', 'name': name, 'command': 'zsh', 'activity': 1};

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('peek_bar_test');
    t = FakeTransport();
    hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await flush();
    // ⌘T makes term:pty:n beside the one it is pressed on; a and n are listed.
    t.onSend = (m) {
      final req = m['req'];
      switch (m['cmd']) {
        case 'open':
          t.emit({'event': 'opened', 'req': req, 'sid': m['app'] == 'term:pty:a' ? 1 : 2, 'id': m['id'],
            'app': m['app'], 'path': 'lan'});
        case 'open_term':
          t.emit({'event': 'term_created', 'req': req, 'id': '111', 'term': 'term:pty:n'});
        case 'terms':
          t.emit({
            'event': 'terms',
            'req': req,
            'id': '111',
            'terms': [row('a'), row('n')],
            'hosts': [
              {'host': null, 'launchers': ['Terminal']},
            ],
          });
      }
    };
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  /// A widget test that lets the layout's saves (a second's wait) run before it ends.
  void testBar(String name, Future<void> Function(WidgetTester tester) body) => testWidgets(name, (tester) async {
        await body(tester);
        await tester.pump(const Duration(seconds: 2));
      });

  String? refOf(MainState s, int n) => cellOf(s.loadedLayout!, n)?.ref?.key;

  /// Terminal a open on 111, in cell 1 of a left/right layout (cell 2 empty), focus on [focus].
  Future<MainState> withA(WidgetTester tester, {int focus = 1}) async {
    final s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
    addTearDown(s.dispose);
    await tester.runAsync(() async {
      t.emit({
        'event': 'terms',
        'id': '111',
        'path': 'lan',
        'terms': [row('a')],
        'hosts': [
          {'host': null, 'launchers': ['Terminal']},
        ],
      });
      await flush();
      await s.openOrSwitch('111', 'term:pty:a', 'a');
      await flush();
    });
    expect(s.currentKey, '111/term:pty:a');
    s.newLayout(LayoutPreset.leftRight);
    s.focusCellN(focus);
    return s;
  }

  /// ⌘T on terminal a, waited for.
  Future<void> newTerm(WidgetTester tester, MainState s) => tester.runAsync(() async {
        await s.newTermFrom('111', 'term:pty:a');
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      });

  Future<void> showBar(WidgetTester tester, MainState s) async {
    await tester.pumpWidget(wrap(ListenableBuilder(
      listenable: s,
      builder: (context, _) => SizedBox(width: 800, child: PeekBar(s)),
    )));
    await tester.pump();
  }

  testBar('new term opens in peek; 放进第 2 格 places it and focuses 2', (tester) async {
    final s = await withA(tester);
    await newTerm(tester, s);
    expect(s.peekKey, '111/term:pty:n');
    expect(s.currentKey, '111/term:pty:n');
    expect(refOf(s, 1), '111/term:pty:a');
    expect(refOf(s, 2), isNull);
    await showBar(tester, s);
    expect(find.textContaining('临时查看 · '), findsOneWidget);
    expect(find.text('回到布局'), findsOneWidget);
    expect(find.text('放进格子 ▾'), findsOneWidget);
    await tester.tap(find.byKey(const Key('peek-place')));
    await tester.pumpAndSettle();
    // One row per cell of the layout: its session's title, or 空.
    expect(find.byKey(const Key('peek-cell-1')), findsOneWidget);
    expect(find.byKey(const Key('peek-cell-2')), findsOneWidget);
    expect(find.byKey(const Key('peek-cell-3')), findsNothing);
    expect(find.text('放进第 1 格 · ${s.entryFor('111/term:pty:a')!.title}'), findsOneWidget);
    expect(find.text('放进第 2 格 · 空'), findsOneWidget);
    await tester.tap(find.byKey(const Key('peek-cell-2')));
    await tester.pumpAndSettle();
    expect(refOf(s, 2), '111/term:pty:n');
    expect(refOf(s, 1), '111/term:pty:a');
    expect(s.focusCell, 2);
    expect(s.peekKey, isNull);
    expect(s.currentKey, '111/term:pty:n');
    expect(find.byKey(const Key('peek-bar')), findsNothing);
  });

  testBar('new term goes straight into an empty focus cell', (tester) async {
    final s = await withA(tester, focus: 2);
    expect(s.currentKey, isNull);
    await newTerm(tester, s);
    expect(s.peekKey, isNull);
    expect(refOf(s, 2), '111/term:pty:n');
    expect(refOf(s, 1), '111/term:pty:a');
    expect(s.focusCell, 2);
    expect(s.currentKey, '111/term:pty:n');
  });

  testBar('placing over a full cell replaces it; 回到布局 ends the peek', (tester) async {
    final s = await withA(tester);
    await newTerm(tester, s);
    await showBar(tester, s);
    await tester.tap(find.byKey(const Key('peek-place')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('peek-cell-1')));
    await tester.pumpAndSettle();
    expect(refOf(s, 1), '111/term:pty:n');
    expect(s.focusCell, 1);
    expect(s.peekKey, isNull);
    // Peek at a again (now in no cell), then back.
    s.select('111/term:pty:a');
    await tester.pump();
    expect(s.peekKey, '111/term:pty:a');
    await tester.tap(find.text('回到布局'));
    await tester.pump();
    expect(s.peekKey, isNull);
    expect(s.currentKey, '111/term:pty:n');
  });
}
