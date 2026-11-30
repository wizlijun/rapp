import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/layout/peek_menu.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';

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

  testBar('new term opens in peek; 放进第 2 格 places it and focuses 2', (tester) async {
    final s = await withA(tester);
    await newTerm(tester, s);
    expect(s.peekKey, '111/term:pty:n');
    expect(s.currentKey, '111/term:pty:n');
    expect(refOf(s, 1), '111/term:pty:a');
    expect(refOf(s, 2), isNull);
    // One row per cell of the layout: its session's title, or 空; none for a session that is not the peek.
    expect(peekCells(s, '111/term:pty:n'), [
      (1, '放进第 1 格 · ${s.entryFor('111/term:pty:a')!.title}'),
      (2, '放进第 2 格 · 空'),
    ]);
    expect(peekCells(s, '111/term:pty:a'), isNull);
    placePeek(s, '111/term:pty:n', 2);
    expect(refOf(s, 2), '111/term:pty:n');
    expect(refOf(s, 1), '111/term:pty:a');
    expect(s.focusCell, 2);
    expect(s.peekKey, isNull);
    expect(s.currentKey, '111/term:pty:n');
    expect(peekCells(s, '111/term:pty:n'), isNull);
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

  testBar('placing over a full cell replaces it; a stale pick does nothing; 回到布局 ends the peek', (tester) async {
    final s = await withA(tester);
    await newTerm(tester, s);
    placePeek(s, '111/term:pty:n', 1);
    expect(refOf(s, 1), '111/term:pty:n');
    expect(s.focusCell, 1);
    expect(s.peekKey, isNull);
    // Peek at a again (now in no cell), then back.
    s.select('111/term:pty:a');
    expect(s.peekKey, '111/term:pty:a');
    // A stale pick (the peek moved on) does nothing.
    placePeek(s, '111/term:pty:n', 2);
    expect(refOf(s, 2), isNull);
    s.endPeek();
    expect(s.peekKey, isNull);
    expect(s.currentKey, '111/term:pty:n');
  });
}
