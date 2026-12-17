import 'dart:io';
import 'dart:ui' show Tristate;

import 'package:rapp/paths.dart';
import 'package:flutter/foundation.dart' show debugDefaultTargetPlatformOverride;
import 'package:flutter/gestures.dart' show kSecondaryButton;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/embed/stream_menu.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/keyboard_attached.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/embed/app_profile.dart';
import 'package:rapp/ui/app_profile_store.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/needs_you.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/project_menu.dart';
import 'package:rapp/ui/scope.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/session_model.dart';
import 'package:rapp/ui/session_switcher.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/top_bar.dart';
import 'package:rapp/ui/window_menu.dart';
import 'package:rapp/ui/workspace_store.dart';
import 'package:rapp/state/state_sync.dart';

import '../fakes.dart';
import 'helpers.dart';
import 'platform_helpers.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  late MainState s;
  late Directory tmp;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('top_bar_test');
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

  Future<void> open(WidgetTester tester, int sid, String app) async {
    t.emit({'event': 'opened', 'sid': sid, 'id': '111', 'app': app, 'path': 'lan'});
    await tester.runAsync(flush);
    await tester.pump();
  }

  Widget bar({bool fullscreen = false}) => SizedBox(
        width: 800,
        child: TopBar(state: s, fullscreen: fullscreen, onToggleFullscreen: () {}),
      );

  testWidgets('top bar shows current session name, device and path', (tester) async {
    await tester.pumpWidget(wrap(bar()));
    expect(find.text('没有选中的会话'), findsOneWidget);
    await tester.runAsync(() async {
      t.emit({'event': 'opened', 'sid': 1, 'id': '111', 'app': 'Safari', 'path': 'lan'});
      await flush();
    });
    s.select('111/Safari');
    await tester.pump();
    expect(find.text('Safari'), findsOneWidget);
    expect(find.text('mini · 局域网'), findsOneWidget);
  });

  testWidgets('后退 / 前进 are off with nothing viewed before or after', (tester) async {
    await tester.pumpWidget(wrap(bar()));
    await open(tester, 1, 'Safari');
    await open(tester, 2, 'Mail');
    s.select('111/Safari');
    await tester.pump();
    IconButton b(String k) => tester.widget<IconButton>(find.byKey(Key(k)));
    expect(b('prev').onPressed, isNull, reason: 'Mail is open but was never viewed before Safari');
    expect(b('next').onPressed, isNull);
    expect(find.byTooltip('后退'), findsOneWidget);
    expect(find.byTooltip('前进'), findsOneWidget);
    expect(find.byTooltip('面板'), findsOneWidget);
    expect(find.byTooltip('进入全屏'), findsOneWidget);
  });

  testWidgets('后退 goes to the session viewed before, 前进 comes back', (tester) async {
    await tester.pumpWidget(wrap(bar(fullscreen: true)));
    await open(tester, 1, 'Mail');
    await open(tester, 2, 'Safari');
    await open(tester, 3, 'Notes');
    s.select('111/Notes');
    s.select('111/Mail');
    await tester.pump();
    IconButton b(String k) => tester.widget<IconButton>(find.byKey(Key(k)));
    expect((b('prev').onPressed != null, b('next').onPressed != null), (true, false));
    await tester.tap(find.byKey(const Key('prev')));
    await tester.pump();
    expect(s.currentKey, '111/Notes', reason: 'the one viewed before, not the next in the list');
    expect(b('next').onPressed, isNotNull);
    await tester.tap(find.byKey(const Key('next')));
    await tester.pump();
    expect(s.currentKey, '111/Mail');
    expect(b('next').onPressed, isNull);
    expect(find.byTooltip('退出全屏'), findsOneWidget);
  });

  testWidgets('panel button toggles the panel', (tester) async {
    await tester.pumpWidget(wrap(bar()));
    await tester.tap(find.byKey(const Key('panel-button')));
    expect(s.panel, isNotNull);
  });

  testWidgets('the panel button shows the sidebar icon', (tester) async {
    await tester.pumpWidget(wrap(bar()));
    final panel = find.byKey(const Key('panel-button'));
    expect(find.descendant(of: panel, matching: find.byIcon(Icons.view_sidebar_outlined)), findsOneWidget);
    expect(find.byIcon(Icons.menu), findsNothing);
  });

  group('session switcher', () {
    Widget top({double width = 800}) => SizedBox(
          width: width,
          height: 600,
          child: Align(
            alignment: Alignment.topLeft,
            child: TopBar(state: s, fullscreen: false, onToggleFullscreen: () {}),
          ),
        );

    Future<void> three(WidgetTester tester) async {
      await tester.runAsync(() async {
        t.emit({
          'event': 'hosts',
          'hosts': [
            {'id': '111', 'name': 'mini'},
            {'id': '222', 'name': 'studio'},
          ],
        });
        t.emit({'event': 'opened', 'sid': 1, 'id': '111', 'app': 'Mail', 'path': 'lan'});
        t.emit({'event': 'opened', 'sid': 2, 'id': '111', 'app': 'Safari', 'path': 'lan'});
        t.emit({'event': 'opened', 'sid': 3, 'id': '222', 'app': 'Notes', 'path': 'lan'});
        await flush();
      });
      s.select('111/Mail');
      await tester.pump();
    }

    testWidgets('the session block lists open sessions by device and switches on tap', (tester) async {
      await tester.pumpWidget(wrap(top()));
      await three(tester);
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      expect(s.corner, Corner.sessions);
      expect(find.byKey(const Key('sessions-scrim')), findsOneWidget);
      expect(find.text('mini'), findsOneWidget);
      expect(find.text('studio'), findsOneWidget);
      expect(find.byKey(const ValueKey('switch-111/Mail')), findsOneWidget);
      expect(find.byKey(const ValueKey('switch-111/Safari')), findsOneWidget);
      expect(
          find.descendant(of: find.byKey(const ValueKey('switch-222/Notes')), matching: find.byType(StatusLamp)),
          findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('switch-222/Notes')));
      await tester.pump();
      expect(s.currentKey, '222/Notes');
      expect(s.corner, isNull);
      expect(find.byKey(const Key('sessions-scrim')), findsNothing);
    });

    testWidgets('assistive tech sees the session block as one button it can press', (tester) async {
      final handle = tester.ensureSemantics();
      await tester.pumpWidget(wrap(top()));
      await three(tester);
      final block = find.bySemanticsLabel(RegExp('^Mail，'));
      expect(block, findsOneWidget);
      expect(tester.getSemantics(block), isSemantics(isButton: true, hasTapAction: true));
      tester.semantics.tap(find.semantics.byLabel(RegExp('^Mail，')));
      await tester.pump();
      expect(s.corner, Corner.sessions);
      handle.dispose();
    });

    testWidgets('picking the current session just closes the list', (tester) async {
      await tester.pumpWidget(wrap(top()));
      await three(tester);
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      await tester.tap(find.byKey(const ValueKey('switch-111/Mail')));
      await tester.pump();
      expect(s.currentKey, '111/Mail');
      expect(s.corner, isNull);
    });

    testWidgets('each row in the list is the overview block: the same words, no route', (tester) async {
      await tester.pumpWidget(wrap(top()));
      await three(tester);
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      final row = find.byKey(const ValueKey('switch-222/Notes'));
      expect(find.descendant(of: row, matching: find.byType(SessionBlock)), findsOneWidget);
      final words = [
        for (final w in tester.widgetList<Text>(find.descendant(of: row, matching: find.byType(Text)))) w.data ?? w.textSpan?.toPlainText(),
      ];
      final e = s.entries.firstWhere((e) => e.key == '222/Notes');
      // The overview's second line for a session that is up with no traffic data: its lamp word.
      expect(words, [e.title, e.lamp == Lamp.active ? '活动' : lampWord(e.lamp)]);
      expect(words.any((w) => w!.contains('局域网')), isFalse);
    });

    testWidgets('the list groups by device even when the panel groups by app', (tester) async {
      await tester.pumpWidget(wrap(top()));
      await three(tester);
      s.setGrouping(Grouping.app);
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      expect(find.text('mini'), findsOneWidget);
      expect(find.text('studio'), findsOneWidget);
    });

    testWidgets('no session: the block is not a button', (tester) async {
      await tester.pumpWidget(wrap(top()));
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      expect(s.corner, isNull);
      expect(find.descendant(of: find.byKey(const Key('session-block')), matching: find.byIcon(Icons.arrow_drop_down)),
          findsNothing);
    });

    testWidgets('the last session ending closes the open list', (tester) async {
      await tester.pumpWidget(wrap(top()));
      await open(tester, 1, 'Safari');
      s.select('111/Safari');
      await tester.pump();
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      expect(s.corner, Corner.sessions);
      await tester.runAsync(() async {
        t.emit({'event': 'closed', 'sid': 1});
        await flush();
      });
      await tester.pump();
      expect(s.corner, isNull);
      expect(find.byKey(const Key('sessions-scrim')), findsNothing);
    });

    testWidgets('最近 heads the list: the sessions viewed last, newest first, not the current one, with their device',
        (tester) async {
      await tester.pumpWidget(wrap(top()));
      await three(tester);
      s.select('222/Notes');
      s.select('111/Safari');
      s.select('111/Mail');
      await tester.pump();
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      final title = find.byKey(const Key('group-recent'));
      expect(find.descendant(of: title, matching: find.text('最近')), findsOneWidget);
      final safari = find.byKey(const ValueKey('recent-111/Safari'));
      final notes = find.byKey(const ValueKey('recent-222/Notes'));
      expect(find.byKey(const ValueKey('recent-111/Mail')), findsNothing, reason: 'the current one');
      double y(Finder f) => tester.getTopLeft(f).dy;
      expect(y(title), lessThan(y(safari)));
      expect(y(safari), lessThan(y(notes)));
      // Above the by-device groups, which still list every session.
      expect(y(notes), lessThan(y(find.byKey(const ValueKey('switch-111/Mail')))));
      expect(find.descendant(of: notes, matching: find.textContaining('studio')), findsOneWidget);
      await tester.tap(notes);
      await tester.pump();
      expect(s.currentKey, '222/Notes');
      expect(s.corner, isNull);
    });

    testWidgets('最近 stays by time: a terminal a command opened is in line there and says who opened it', (tester) async {
      hub.termLists['111'] = const TermList('111', terms: [
        TermRow('term:pty:boss', 'boss', 'zsh', null, 1, 0, 1, false, false),
        TermRow('term:pty:kid', 'kid', 'zsh', null, 1, 0, 1, false, false, by: TermBy('111', 'term:pty:boss', 'boss')),
      ]);
      await tester.pumpWidget(wrap(top()));
      await open(tester, 1, 'Mail');
      await open(tester, 2, 'term:pty:boss');
      await open(tester, 3, 'term:pty:kid');
      s.select('111/term:pty:boss');
      s.select('111/term:pty:kid');
      s.select('111/Mail');
      await tester.pump();
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      Finder card(String list, String key) => find.byKey(Key('$list-block-111/term:pty:$key'));
      Finder words(String list) => find.descendant(of: card(list, 'kid'), matching: find.textContaining('由 boss 开的'));
      Offset at(String list, String key) => tester.getTopLeft(card(list, key));
      // Viewed last, so above the one that opened it.
      expect(at('recent', 'kid').dy, lessThan(at('recent', 'boss').dy));
      expect(at('recent', 'kid').dx, at('recent', 'boss').dx);
      expect(words('recent'), findsOneWidget);
      // The group of its device nests it.
      expect(at('switch', 'kid').dy, greaterThan(at('switch', 'boss').dy));
      expect(at('switch', 'kid').dx, at('switch', 'boss').dx + 16);
      expect(words('switch'), findsNothing);
    });

    testWidgets('no 最近 before a second session was viewed', (tester) async {
      await tester.pumpWidget(wrap(top()));
      await open(tester, 1, 'Safari');
      s.select('111/Safari');
      await tester.pump();
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      expect(find.byKey(const Key('group-recent')), findsNothing);
    });

    testWidgets('in a project the list has its members that are not open: dashed 打开, and a tap opens one',
        (tester) async {
      await tester.pumpWidget(wrap(top()));
      await three(tester);
      final a = s.createProject('A')!;
      s.addMember(a.id, const AppRef('111', 'Mail', 'Mail'));
      s.addMember(a.id, const AppRef('111', 'Calendar', '日历'));
      s.switchProject(a.id);
      await tester.pump();
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      final card = find.byKey(const ValueKey('switch-111/Calendar'));
      expect(card, findsOneWidget);
      expect(find.descendant(of: card, matching: find.text('日历')), findsOneWidget);
      expect(find.descendant(of: card, matching: find.text('打开')), findsOneWidget);
      // At the end of its device's group.
      expect(tester.getTopLeft(card).dy, greaterThan(tester.getTopLeft(find.byKey(const ValueKey('switch-111/Mail'))).dy));
      t.sent.clear();
      await tester.tap(card);
      await tester.pump();
      final sent = t.sent.where((m) => m['cmd'] == 'open').single;
      expect((sent['id'], sent['app']), ('111', 'Calendar'));
      expect(s.corner, isNull);
      await tester.pump(MainState.cueFor);
    });

    testWidgets('the list has the 别处开着 cards, as the side panel does', (tester) async {
      final sync = FakeStateSync(tmp.path)
        ..status = StateStatus.connected
        ..desks = [
          {
            'fp': 'appB',
            'device': 'Mac',
            'at': 200,
            'sessions': [
              {'id': '111', 'app': 'com.x', 'name': 'X'},
            ],
          },
        ];
      s.dispose();
      s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), stateSync: sync);
      await tester.pumpWidget(wrap(top()));
      await three(tester);
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      final title = find.byKey(const Key('group-elsewhere'));
      expect(find.descendant(of: title, matching: find.text('别处开着')), findsOneWidget);
      final card = find.byKey(const ValueKey('elsewhere-111/com.x'));
      expect(find.descendant(of: card, matching: find.textContaining('在 Mac 上开着')), findsOneWidget);
      t.sent.clear();
      await tester.tap(card);
      await tester.pump();
      final sent = t.sent.where((m) => m['cmd'] == 'open').single;
      expect((sent['id'], sent['app']), ('111', 'com.x'));
      // In a project it is outside: folded into 其他 with the rest.
      final a = s.createProject('A')!;
      s.addMember(a.id, const AppRef('111', 'Mail', 'Mail'));
      s.switchProject(a.id);
      await tester.pump();
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      expect(find.byKey(const Key('group-elsewhere')), findsNothing);
      expect(find.text('其他 3'), findsOneWidget, reason: 'Safari, Notes and X');
      await tester.pump(MainState.cueFor);
    });

    testWidgets('the list fits a 320-wide window', (tester) async {
      tester.view.physicalSize = const Size(320, 600);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      await tester.pumpWidget(wrap(top(width: 320)));
      await three(tester);
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      final list = tester.getRect(find.byType(SessionSwitcher));
      expect(list.left, greaterThanOrEqualTo(0));
      expect(list.right, lessThanOrEqualTo(320));
      expect(tester.takeException(), isNull);
    });
  });

  testWidgets('long hint is one line with ellipsis', (tester) async {
    s.hint = 'x' * 500;
    await tester.pumpWidget(wrap(bar()));
    final txt = tester.widget<Text>(find.text('x' * 500));
    expect(txt.maxLines, 1);
    expect(txt.overflow, TextOverflow.ellipsis);
  });

  Future<void> longSession(WidgetTester tester) async {
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'a-very-long-device-name-that-keeps-going'},
      ],
    });
    await tester.runAsync(flush);
    final longApp = 'An Extremely Long Application Name ' * 3;
    t.emit({'event': 'opened', 'sid': 1, 'id': '111', 'app': longApp, 'path': 'lan'});
    await tester.runAsync(flush);
    s.select('111/$longApp');
  }

  for (final w in [360.0, 335.0, 320.0, 300.0, 240.0]) {
    testWidgets('top bar fits ${w.toInt()}px with long names', (tester) async {
      await tester.pumpWidget(wrap(SizedBox(
        width: w,
        child: TopBar(state: s, fullscreen: false, onToggleFullscreen: () {}),
      )));
      await longSession(tester);
      s.hint = 'some hint';
      await tester.pump();
      expect(tester.takeException(), isNull);
      s.toggleOverview();
      await tester.pump();
      expect(tester.takeException(), isNull);
    });
  }

  testWidgets('overview button only from 300px', (tester) async {
    for (final (w, shown) in [(240.0, false), (360.0, true)]) {
      await tester.pumpWidget(wrap(SizedBox(
        width: w,
        child: TopBar(state: s, fullscreen: false, onToggleFullscreen: () {}),
      )));
      expect(find.byKey(const Key('overview-button')), shown ? findsOneWidget : findsNothing, reason: '$w');
    }
  });

  testWidgets('overview button toggles and shows pressed in overview', (tester) async {
    final h = tester.ensureSemantics();
    await tester.pumpWidget(wrap(bar()));
    bool selected() => tester
        .widgetList<Semantics>(find.ancestor(of: find.byKey(const Key('overview-button')), matching: find.byType(Semantics)))
        .any((w) => w.properties.selected == true);
    expect(s.overview, false);
    await tester.tap(find.byKey(const Key('overview-button')));
    await tester.pump();
    expect(s.overview, true);
    expect(selected(), true);
    await tester.tap(find.byKey(const Key('overview-button')));
    await tester.pump();
    expect(s.overview, false);
    expect(selected(), false);
    h.dispose();
  });

  testWidgets('hint still shown at 800px with a session', (tester) async {
    s.hint = 'hello hint';
    await tester.pumpWidget(wrap(bar()));
    await open(tester, 1, 'Safari');
    s.select('111/Safari');
    await tester.pump();
    expect(find.text('hello hint'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('session block announces the lamp state', (tester) async {
    final h = tester.ensureSemantics();
    await tester.pumpWidget(wrap(bar()));
    await open(tester, 1, 'Safari');
    s.select('111/Safari');
    await tester.pump();
    expect(find.bySemanticsLabel('Safari，活动，mini · 局域网'), findsOneWidget);
    h.dispose();
  });

  testWidgets('unknown path falls back to the device name only', (tester) async {
    await tester.pumpWidget(wrap(bar()));
    t.emit({'event': 'opened', 'sid': 1, 'id': '111', 'app': 'Safari', 'path': 'weird'});
    await tester.runAsync(flush);
    s.select('111/Safari');
    await tester.pump();
    expect(find.text('mini'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('second line shows device, project and task', (tester) async {
    final p = s.createProject('写周报')!;
    s.addMember(p.id, const AppRef('111', 'com.apple.Safari', 'Safari'));
    s.setTask(p.id, '111/com.apple.Safari', '整理 PR');
    await tester.pumpWidget(wrap(bar()));
    await open(tester, 1, 'com.apple.Safari');
    s.select('111/com.apple.Safari');
    await tester.pump();
    expect(find.text('mini · 写周报 · 整理 PR'), findsOneWidget);
    expect(find.bySemanticsLabel('com.apple.Safari，活动，mini · 写周报 · 整理 PR'), findsOneWidget);
  });

  group('window menu', () {
    RemoteWindow rw(int id, String title) => RemoteWindow(
          id: id,
          parent: 0,
          kind: WindowKind.normal,
          title: title,
          rect: const Rect.fromLTWH(0, 0, 400, 328),
          titleBar: 28,
          resizable: true,
          focused: false,
          texture: id,
          visible: const Rect.fromLTWH(0, 0, 1, 1),
        );

    Future<(MainState, FakeSessionPort)> boot(WidgetTester tester, {double width = 800}) async {
      final port = FakeSessionPort();
      final es = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port);
      addTearDown(es.dispose);
      await tester.pumpWidget(wrap(SizedBox(
        width: width,
        child: TopBar(state: es, fullscreen: false, onToggleFullscreen: () {}),
      )));
      await tester.runAsync(() async {
        t.onSend = (m) {
          if (m['cmd'] == 'open') {
            t.emit({
              'event': 'opened', 'sid': 1, 'id': m['id'], 'app': m['app'], 'path': 'lan',
              'port': 5001, 'token': 'tk', 'req': m['req'],
            });
          }
        };
        es.openOrSwitch('111', 'Safari', 'Safari');
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      });
      await tester.pump();
      es.stageSize(const Size(800, 600));
      port.emit(const ReadyEvent(1, 'Safari'));
      return (es, port);
    }

    /// A menu opens and closes on its own animation; the stage keeps pumping, so never settle.
    Future<void> settle(WidgetTester tester) async {
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 600));
    }

    // The session block has an arrow of its own: look for the control's inside it.
    final arrow = find.descendant(
      of: find.byKey(const Key('window-menu')),
      matching: find.byIcon(Icons.arrow_drop_down),
    );

    testWidgets('the button names the current window; the menu switches', (tester) async {
      final (es, port) = await boot(tester);
      port.emit(WindowsEvent(1, [rw(1, 'One')]));
      await tester.pump();
      // One window: its title, and nothing to open.
      expect(find.byKey(const Key('window-menu')), findsOneWidget);
      expect(find.text('One'), findsOneWidget);
      expect(arrow, findsNothing);

      port.emit(WindowsEvent(1, [rw(1, 'One'), rw(2, 'Two')]));
      await tester.pump();
      // A new window becomes current: the button names it, the other is in the menu only.
      expect(es.currentRemote!.currentWindow, 2);
      expect(find.text('Two'), findsOneWidget);
      expect(find.text('One'), findsNothing);
      expect(arrow, findsOneWidget);

      port.calls.clear();
      await tester.tap(find.byKey(const Key('window-menu')));
      await settle(tester);
      await tester.tap(find.text('One'));
      await settle(tester);
      expect(
        port.calls.any((c) => c.$1 == 'select_window' && c.$2['sid'] == 1 && c.$2['window'] == 1),
        isTrue,
      );
      final r = port.calls.where((c) => c.$1 == 'resize').toList();
      expect(r.length, 1);
      expect(r.single.$2['window'], 1);
      expect(es.currentRemote!.currentWindow, 1);
      expect(find.text('One'), findsOneWidget);
      expect(find.text('Two'), findsNothing);
    });

    for (final (p, min) in [(TargetPlatform.macOS, 40.0), (TargetPlatform.iOS, 48.0)]) {
      testWidgets('the window menu × is at least $min square on $p', (tester) async {
        await onPlatform(p, () async {
          final (es, port) = await boot(tester);
          port.emit(WindowsEvent(1, [rw(1, 'One'), rw(2, 'Two')]));
          await tester.pump();
          await tester.tap(find.byKey(const Key('window-menu')));
          await settle(tester);
          final s = tester.getSize(find.byKey(const Key('close-window-2')));
          expect(s.width, greaterThanOrEqualTo(min));
          expect(s.height, greaterThanOrEqualTo(min));
          // A tap at the hit area's edge still closes.
          final r = tester.getRect(find.byKey(const Key('close-window-2')));
          port.calls.clear();
          await tester.tapAt(r.topLeft + const Offset(1, 1));
          await settle(tester);
          expect(port.calls.any((c) => c.$1 == 'close_window' && c.$2['window'] == 2), isTrue);
        });
      });
    }

    testWidgets('× in the menu closes that window, never the main one', (tester) async {
      final (es, port) = await boot(tester);
      port.emit(WindowsEvent(1, [rw(1, 'One'), rw(2, 'Two')]));
      await tester.pump();
      await tester.tap(find.byKey(const Key('window-menu')));
      await settle(tester);
      // The first window A reported is the main one: no ×.
      expect(find.byKey(const Key('close-window-1')), findsNothing);
      port.calls.clear();
      await tester.tap(find.byKey(const Key('close-window-2')));
      await settle(tester);
      expect(port.calls.any((c) => c.$1 == 'close_window' && c.$2['window'] == 2), isTrue);
    });

    testWidgets('a narrow bar leaves the count, and the title in the tooltip', (tester) async {
      final (_, port) = await boot(tester, width: 420);
      port.emit(WindowsEvent(1, [rw(1, 'A window with a long title'), rw(2, 'Two')]));
      await tester.pump();
      expect(tester.getSize(find.byKey(const Key('window-menu'))).width,
          lessThanOrEqualTo(WindowMenu.compactWidth));
      expect(tester.widget<Text>(find.byKey(const Key('window-menu-label'))).data, '2');
      expect(find.byTooltip('A window with a long title（2 个窗口）'), findsOneWidget);
      // The count sits in the middle of its box.
      final box = tester.getRect(find.byKey(const Key('window-menu')));
      expect((tester.getCenter(find.byKey(const Key('window-menu-label'))).dx - box.center.dx).abs(), lessThan(1));
      // The bar still fits: nothing overflowed.
      expect(tester.takeException(), isNull);
    });
  });

  for (final w in [240.0, 360.0]) {
    testWidgets('top bar fits ${w.toInt()}px with a two-digit needs count', (tester) async {
      await tester.pumpWidget(wrap(SizedBox(
        width: w,
        child: TopBar(state: s, fullscreen: false, onToggleFullscreen: () {}),
      )));
      t.emit({
        'event': 'hosts',
        'hosts': [for (var i = 0; i < 10; i++) {'id': 'd$i', 'name': 'device $i'}],
      });
      for (var i = 0; i < 10; i++) {
        t.emit({'event': 'presence', 'id': 'd$i', 'online': true});
        t.emit({'event': 'presence', 'id': 'd$i', 'online': false});
      }
      await tester.runAsync(flush);
      await tester.pump();
      expect(tester.widget<Text>(find.byKey(const Key('needs-count'))).data, '10');
      expect(tester.takeException(), isNull);
      s.toggleOverview();
      await tester.pump();
      expect(tester.takeException(), isNull);
    });
  }

  group('embedded width', () {
    late FakeSessionPort port;
    late MainState es;

    setUp(() {
      port = FakeSessionPort();
      t.onSend = (m) {
        if (m['cmd'] == 'open') {
          t.emit({
            'event': 'opened', 'sid': 1, 'id': m['id'], 'app': m['app'], 'path': 'lan',
            if (m['embed'] == true) ...{'port': 5001, 'token': 'tk'},
            'req': m['req'],
          });
        }
      };
      s.dispose();
      s = es = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port);
    });

    for (final w in [600.0, 597.0, 545.0, 480.0, 478.0, 400.0, 392.0, 340.0, 336.0, 360.0, 320.0, 300.0]) {
      testWidgets('top bar fits at $w with the stream menu', (tester) async {
        await tester.pumpWidget(wrap(Align(
          alignment: Alignment.topLeft,
          child: SizedBox(
            width: w,
            child: TopBar(state: es, fullscreen: false, onToggleFullscreen: () {}),
          ),
        )));
        await tester.runAsync(() async {
          es.openOrSwitch('111', 'Safari', 'Safari');
          for (var i = 0; i < 4; i++) {
            await flush();
          }
        });
        await tester.pump();
        expect(find.byKey(const Key('traffic')), findsOneWidget);
        // The 本机 and 远程 buttons come when there is room; else the traffic menu has all.
        expect(find.byType(StreamMenuAnchor), findsAtLeastNWidgets(1));
        expect(tester.takeException(), isNull);
        final full = tester.getRect(find.byKey(const Key('fullscreen-button')));
        final barRect = tester.getRect(find.byType(TopBar));
        expect(full.right, lessThanOrEqualTo(barRect.right + 0.01));
        expect(full.left, greaterThanOrEqualTo(barRect.left));
      });
    }

    testWidgets('opening the list closes 本机, and 本机 closes the list', (tester) async {
      await tester.pumpWidget(wrap(SizedBox(
        width: 1200,
        height: 600,
        child: Align(
          alignment: Alignment.topLeft,
          child: TopBar(state: es, fullscreen: false, onToggleFullscreen: () {}),
        ),
      )));
      await tester.runAsync(() async {
        es.openOrSwitch('111', 'Safari', 'Safari');
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      });
      await tester.pump();
      await tester.tap(find.byKey(const Key('session-menu')));
      await tester.pump();
      expect(es.corner, Corner.session);
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      expect(es.corner, Corner.sessions);
      await tester.tap(find.byKey(const Key('session-menu')));
      await tester.pump();
      expect(es.corner, Corner.session);
    });

    testWidgets('the 本机 and 远程 buttons are icons only, even in a wide bar', (tester) async {
      await tester.pumpWidget(wrap(Align(
        alignment: Alignment.topLeft,
        child: SizedBox(width: 1200, child: TopBar(state: es, fullscreen: false, onToggleFullscreen: () {})),
      )));
      await tester.runAsync(() async {
        es.openOrSwitch('111', 'Safari', 'Safari');
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      });
      await tester.pump();
      final local = find.byKey(const Key('session-menu'));
      final remote = find.byKey(const Key('remote-menu'));
      expect(find.descendant(of: local, matching: find.byIcon(Icons.more_horiz)), findsOneWidget);
      expect(find.descendant(of: remote, matching: find.byIcon(Icons.menu)), findsOneWidget);
      expect(find.descendant(of: local, matching: find.text('本机')), findsNothing);
      expect(find.descendant(of: remote, matching: find.text('远程')), findsNothing);
      expect(tester.getSize(local).width, 48);
      expect(tester.getSize(remote).width, 48);
      expect(find.byTooltip('本机菜单：会话、剪贴板、输入法'), findsOneWidget);
      // 远程 sits beside the window tabs, after 下一个; 本机 stays at the right, after the traffic bars.
      final next = tester.getRect(find.byKey(const Key('next')));
      final traffic = tester.getRect(find.byKey(const Key('traffic')));
      expect(tester.getRect(remote).left, greaterThanOrEqualTo(next.right));
      expect(tester.getRect(remote).right, lessThan(tester.getRect(local).left));
      expect(tester.getRect(local).left, greaterThanOrEqualTo(traffic.right - 0.01));
      // The traffic label is the bars alone: the rate is atop its menu.
      expect(tester.getSize(find.byKey(const Key('traffic'))).width, 48);
      expect(find.textContaining('KB/s'), findsNothing);
    });

    testWidgets('the row: session, remote menu | hint, right-aligned | needs, net, traffic, 本机, fullscreen', (tester) async {
      await tester.pumpWidget(wrap(Align(
        alignment: Alignment.topLeft,
        child: SizedBox(width: 1200, child: TopBar(state: es, fullscreen: false, onToggleFullscreen: () {})),
      )));
      await tester.runAsync(() async {
        t.emit({'event': 'net', 'level': 'ok', 'rtt_ms': 160, 'loss': 0.03});
        es.openOrSwitch('111', 'Safari', 'Safari');
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      });
      es.hint = '已打开 Safari';
      es.notifyListeners();
      await tester.pump();
      Rect r(String k) => tester.getRect(find.byKey(Key(k)));
      expect(r('prev').right, lessThanOrEqualTo(r('session-block').left + 0.01));
      expect(r('session-block').right, lessThanOrEqualTo(r('next').left + 0.01));
      expect(r('next').right, lessThanOrEqualTo(r('remote-menu').left + 0.01));
      expect(r('remote-menu').right, lessThan(r('hint-text').left));
      // Right-aligned: the line and its ▾ end where 需要你 begins.
      expect(r('hint-text').right, lessThan(r('hint-arrow').left + 0.01));
      expect(r('hint-button').right, closeTo(r('needs-you').left, 0.01));
      expect(r('needs-you').right, lessThanOrEqualTo(r('traffic').left + 0.01));
      expect(find.byKey(const Key('net-marker')), findsNothing, reason: 'no wifi-like mark in the bar');
      expect(r('traffic').right, lessThanOrEqualTo(r('session-menu').left + 0.01));
      expect(r('session-menu').right, lessThanOrEqualTo(r('fullscreen-button').left + 0.01));
    });

    testWidgets('the hint keeps a history this run; its ▾ stays after the line clears and lists it', (tester) async {
      await tester.pumpWidget(wrap(Align(
        alignment: Alignment.topLeft,
        child: SizedBox(width: 1200, height: 800, child: TopBar(state: es, fullscreen: false, onToggleFullscreen: () {})),
      )));
      expect(find.byKey(const Key('hint-arrow')), findsNothing); // nothing said yet
      es.hint = '已打开 Safari';
      es.hint = '';
      es.hint = '已切到 Notes';
      es.hint = '已切到 Notes'; // the line it already shows: no new record
      es.hint = '已切到 Notes；配置读不出来'; // appends to the shown line: replaces its record
      es.hint = '';
      es.notifyListeners();
      await tester.pump();
      expect(es.hintHistory.map((h) => h.text), ['已切到 Notes；配置读不出来', '已打开 Safari']);
      expect(find.byKey(const Key('hint-text')), findsNothing);
      expect(find.byKey(const Key('hint-arrow')), findsOneWidget);
      await tester.tap(find.byKey(const Key('hint-button')));
      await tester.pump();
      expect(es.corner, Corner.hints);
      final list = find.byKey(const Key('hint-history'));
      expect(find.descendant(of: list, matching: find.text('已切到 Notes；配置读不出来')), findsOneWidget);
      expect(find.descendant(of: list, matching: find.text('已打开 Safari')), findsOneWidget);
      expect(
        tester.getRect(find.descendant(of: list, matching: find.text('已切到 Notes；配置读不出来'))).top,
        lessThan(tester.getRect(find.descendant(of: list, matching: find.text('已打开 Safari'))).top),
      );
      expect(find.byKey(const Key('hints-scrim')), findsOneWidget);
      await tester.tap(find.byKey(const Key('hint-button')), warnIfMissed: false);
      await tester.pump();
      expect(es.corner, isNull);
      expect(find.byKey(const Key('hint-history')), findsNothing);
    });

    testWidgets('program status changes join the queue; a tap on one goes to its session', (tester) async {
      await tester.pumpWidget(wrap(Align(
        alignment: Alignment.topLeft,
        child: SizedBox(width: 1200, height: 800, child: TopBar(state: es, fullscreen: false, onToggleFullscreen: () {})),
      )));
      Future<void> report(Map<String, Object?> ps, {String id = '111'}) async {
        t.emit({
          'event': 'terms',
          'id': id,
          'terms': [
            {'id': 'term:pty:a', 'name': 'a', 'command': 'claude', 'activity': 1, 'dead': false, 'ps': ps},
          ],
          'hosts': [],
        });
        await tester.runAsync(flush);
        await tester.pump();
      }

      List<String> queued() => [for (final r in es.hintHistory) r.text];
      final hint = es.hint;
      await report({'state': 'working', 'seq': 1}); // the device's first list: where things start, not news
      expect(queued(), isEmpty);
      await report({'state': 'working', 'progress': 40, 'seq': 1}); // a progress number alone
      expect(queued(), isEmpty);
      await report({'state': 'blocked', 'kind': 'permission', 'msg': 'approve Bash: ls', 'seq': 2});
      await report({'state': 'blocked', 'kind': 'permission', 'msg': 'approve Bash: ls', 'seq': 2}); // the same ask
      await report({'state': 'blocked', 'kind': 'question', 'seq': 3}); // a new ask
      await report({'state': 'error', 'msg': 'API Error: 400', 'seq': 3});
      await report({'state': 'done', 'seq': 3});
      expect(queued(), ['a @ mini：完成', 'a @ mini：出错 · API Error: 400', 'a @ mini：在提问', 'a @ mini：等确认 · approve Bash: ls']);
      expect([for (final r in es.hintHistory) r.lamp], [Lamp.idle, Lamp.disconnected, Lamp.waiting, Lamp.waiting]);
      expect(es.hint, hint); // the bar's own line stays rApp's
      await tester.tap(find.byKey(const Key('hint-button')));
      await tester.pump();
      expect(find.descendant(of: find.byKey(const Key('hint-history')), matching: find.text('a @ mini：完成')),
          findsOneWidget);
      await tester.runAsync(() async {
        await tester.tap(find.byKey(const Key('queue-0')));
        await flush();
      });
      await tester.pump();
      expect(es.corner, isNull);
      expect(es.currentKey, '111/term:pty:a');
    });

    testWidgets('looking at what 总是允许 would allow is not queued', (tester) async {
      await tester.pumpWidget(wrap(Align(
        alignment: Alignment.topLeft,
        child: SizedBox(width: 1200, height: 800, child: TopBar(state: es, fullscreen: false, onToggleFullscreen: () {})),
      )));
      Future<void> ask(int seq, int? asked, String kind, String text) async {
        t.emit({
          'event': 'terms',
          'id': '111',
          'terms': [
            {
              'id': 'term:pty:a', 'name': 'a', 'command': 'opencode', 'activity': 1, 'dead': false,
              'ps': {'state': 'blocked', 'app': 'opencode', 'kind': 'permission', 'seq': seq, 'asked': ?asked, 'ask': {'kind': kind, 'text': text, 'of': 'rm a', 'whole': true}},
            },
          ],
          'hosts': [],
        });
        await tester.runAsync(flush);
        await tester.pump();
      }

      await ask(1, null, 'command', 'touch a');
      await ask(2, 1, 'scope', 'touch *');
      await ask(3, 1, 'command', 'touch a');
      expect(es.hintHistory, isEmpty);
      await ask(5, 4, 'scope', 'rm *'); // the next question, its scope seen first
      await ask(6, 4, 'command', 'rm a');
      expect([for (final r in es.hintHistory) r.text], ['a @ mini：等确认 · rm a']);
      await ask(7, null, 'command', 'rm a');
      expect(es.hintHistory, hasLength(2));
    });

    testWidgets('a dropped device queues nothing from its stale list', (tester) async {
      await tester.pumpWidget(wrap(Align(
        alignment: Alignment.topLeft,
        child: SizedBox(width: 1200, height: 800, child: TopBar(state: es, fullscreen: false, onToggleFullscreen: () {})),
      )));
      Future<void> report(String state) async {
        t.emit({
          'event': 'terms',
          'id': '111',
          'terms': [
            {'id': 'term:pty:a', 'name': 'a', 'command': 'claude', 'activity': 1, 'dead': false, 'ps': {'state': state}},
          ],
          'hosts': [],
        });
        await tester.runAsync(flush);
        await tester.pump();
      }

      await report('working');
      t.emit({'event': 'presence', 'id': '111', 'online': true});
      t.emit({'event': 'presence', 'id': '111', 'online': false});
      await tester.runAsync(flush);
      await report('done');
      expect(es.hintHistory.where((r) => r.app != null), isEmpty);
    });

    test('the hint history keeps the newest 50', () {
      for (var i = 0; i < 60; i++) {
        es.hint = 'h$i';
      }
      expect(es.hintHistory, hasLength(MainState.hintHistoryMax));
      expect(es.hintHistory.first.text, 'h59');
      expect(es.hintHistory.last.text, 'h10');
    });

    testWidgets('the traffic menu starts with the rate and the link to the relay', (tester) async {
      await tester.pumpWidget(wrap(Align(
        alignment: Alignment.topLeft,
        child: SizedBox(width: 1200, height: 800, child: TopBar(state: es, fullscreen: false, onToggleFullscreen: () {})),
      )));
      await tester.runAsync(() async {
        t.emit({'event': 'net', 'level': 'ok', 'rtt_ms': 160, 'loss': 0.03});
        es.openOrSwitch('111', 'Safari', 'Safari');
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      });
      await tester.pump();
      await tester.tap(find.byKey(const Key('traffic')));
      await tester.pump();
      expect(find.text('流量 0 KB/s'), findsOneWidget);
      expect(find.text('本机网络 · 一般 · 中继 160ms · 丢包 3%'), findsOneWidget);
      final traffic = tester.getRect(find.byKey(const Key('menu-traffic')));
      expect(tester.getRect(find.byKey(const Key('menu-net-0'))).top, greaterThanOrEqualTo(traffic.bottom));
      expect(tester.getRect(find.text('预设')).top, greaterThan(traffic.bottom));
    });

    for (final w in [1200.0, 1000.0, 800.0, 600.0, 545.0, 480.0, 478.0, 400.0, 360.0, 340.0, 330.0, 328.0, 327.0, 320.0, 300.0]) {
      testWidgets('top bar fits at $w with a relay measured and the stream menu', (tester) async {
        await tester.pumpWidget(wrap(Align(
          alignment: Alignment.topLeft,
          child: SizedBox(
            width: w,
            child: TopBar(state: es, fullscreen: false, onToggleFullscreen: () {}),
          ),
        )));
        await tester.runAsync(() async {
          t.emit({'event': 'net', 'level': 'weak', 'rtt_ms': 1234, 'loss': 0.25});
          es.openOrSwitch('111', 'Safari', 'Safari');
          for (var i = 0; i < 4; i++) {
            await flush();
          }
        });
        await tester.pump();
        expect(find.byKey(const Key('net-marker')), findsNothing);
        // The line alone: the round trip is in its hover and atop the traffic menu, never in the bar.
        expect(find.textContaining('ms'), findsNothing);
        expect(tester.takeException(), isNull);
        final full = tester.getRect(find.byKey(const Key('fullscreen-button')));
        expect(full.right, lessThanOrEqualTo(tester.getRect(find.byType(TopBar)).right + 0.01));
      });
    }
  });

  group('needs-you', () {
    late FakeSessionPort port;
    late MainState es;
    var nextSid = 0;

    setUp(() {
      port = FakeSessionPort();
      nextSid = 0;
      t.onSend = (m) {
        if (m['cmd'] == 'open') {
          t.emit({
            'event': 'opened', 'sid': ++nextSid, 'id': m['id'], 'app': m['app'], 'path': 'lan',
            if (m['embed'] == true) ...{'port': 5000 + nextSid, 'token': 'tk'},
            'req': m['req'],
          });
        }
      };
      // One MainState on the hub: a second would take the presence events first.
      s.dispose();
      s = es = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port);
    });

    Widget ebar() => SizedBox(
          width: 800,
          height: 600,
          child: Align(
            alignment: Alignment.topCenter,
            child: TopBar(state: es, fullscreen: false, onToggleFullscreen: () {}),
          ),
        );

    Future<void> openApp(WidgetTester tester, String app) async {
      await tester.runAsync(() async {
        es.openOrSwitch('111', app, app);
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      });
      await tester.pump();
    }

    Future<void> dropAll(WidgetTester tester, int n) async {
      for (var sid = 1; sid <= n; sid++) {
        port.emit(DisconnectedEvent(sid, 'connection closed'));
      }
      await tester.pump();
    }

    Lamp lampOf(WidgetTester tester) => tester
        .widget<StatusLamp>(find.descendant(of: find.byKey(const Key('needs-you')), matching: find.byType(StatusLamp)))
        .kind;

    testWidgets('a list card that dropped for the password asks for it; another just switches', (tester) async {
      await tester.pumpWidget(wrap(ebar()));
      await openApp(tester, 'a1');
      await openApp(tester, 'a2');
      port.emit(DisconnectedEvent(1, 'password required'));
      port.emit(DisconnectedEvent(2, 'host says: a2 quit'));
      await tester.pump();
      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      await tester.tap(find.byKey(const ValueKey('switch-111/a2')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
      expect(es.currentKey, '111/a2');
      expect(find.byType(AlertDialog), findsNothing);

      await tester.tap(find.byKey(const Key('session-block')));
      await tester.pump();
      await tester.tap(find.byKey(const ValueKey('switch-111/a1')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
      expect(es.currentKey, '111/a1');
      expect(es.corner, isNull);
      expect(find.byType(AlertDialog), findsOneWidget);
      expect(find.byKey(const Key('device-password')), findsOneWidget);
    });

    testWidgets('needs-you shows lamp and count', (tester) async {
      await tester.pumpWidget(wrap(ebar()));
      expect(find.byKey(const Key('needs-count')), findsNothing);
      expect(lampOf(tester), Lamp.active);
      expect(find.bySemanticsLabel('需要你：没有'), findsOneWidget);
      await openApp(tester, 'Safari');
      await dropAll(tester, 1);
      expect(tester.widget<Text>(find.byKey(const Key('needs-count'))).data, '1');
      expect(lampOf(tester), Lamp.disconnected);
      final size = tester.getSize(find.byKey(const Key('needs-you')));
      expect(size.width, greaterThanOrEqualTo(48));
      expect(size.height, greaterThanOrEqualTo(48));
      expect(find.bySemanticsLabel('需要你：1 件'), findsOneWidget);
    });

    testWidgets('only a dropped device shows the offline lamp', (tester) async {
      await tester.pumpWidget(wrap(ebar()));
      t.emit({'event': 'presence', 'id': '111', 'online': true});
      t.emit({'event': 'presence', 'id': '111', 'online': false});
      await tester.runAsync(flush);
      await tester.pump();
      expect(lampOf(tester), Lamp.offline);
      expect(tester.widget<Text>(find.byKey(const Key('needs-count'))).data, '1');
    });

    testWidgets('needs popover lists every item', (tester) async {
      await tester.pumpWidget(wrap(ebar()));
      await tester.tap(find.byKey(const Key('needs-you')));
      await tester.pump();
      expect(find.text('没有需要你处理的事'), findsOneWidget);
      await tester.tapAt(const Offset(10, 500));
      await tester.pump();
      expect(find.byKey(const Key('needs-scrim')), findsNothing);
      for (final app in ['a1', 'a2', 'a3', 'a4']) {
        await openApp(tester, app);
      }
      await dropAll(tester, 4);
      await tester.tap(find.byKey(const Key('needs-you')));
      await tester.pump();
      expect(find.textContaining('已断开：网络断了'), findsNWidgets(4));
      expect(find.textContaining('还有'), findsNothing);
      expect(find.text('没有需要你处理的事'), findsNothing);
    });

    testWidgets('reconnect from needs keeps the selection and closes', (tester) async {
      await tester.pumpWidget(wrap(ebar()));
      await openApp(tester, 'a');
      await openApp(tester, 'b');
      es.select('111/b');
      port.emit(const DisconnectedEvent(1, 'connection closed'));
      await tester.pump();
      await tester.tap(find.byKey(const Key('needs-you')));
      await tester.pump();
      await tester.runAsync(() async {
        await tester.tap(find.byKey(const Key('need-reconnect-111/a')));
        await flush();
      });
      await tester.pump();
      final open = t.sent.where((m) => m['cmd'] == 'open').last;
      expect(open['app'], 'a');
      expect(open['reconnect'], true);
      expect(es.currentKey, '111/b');
      expect(es.corner, isNull);
      expect(find.byKey(const Key('needs-scrim')), findsNothing);
    });

    testWidgets('a blocked terminal in needs has 打开 that opens it and closes', (tester) async {
      await tester.pumpWidget(wrap(ebar()));
      es.hub!.termLists['111'] = const TermList('111', terms: [
        TermRow('term:pty:a', 'a', 'claude', null, 1, 0, 0, false, false, ps: TermPs('blocked', kind: 'permission')),
      ]);
      es.notifyListeners();
      await tester.pump();
      expect(lampOf(tester), Lamp.waiting);
      await tester.tap(find.byKey(const Key('needs-you')));
      await tester.pump();
      expect(find.text('a @ mini：等确认'), findsOneWidget);
      expect(find.descendant(of: find.byKey(const Key('need-open-term:pty:a')), matching: find.text('打开')),
          findsOneWidget);
      await tester.runAsync(() async {
        await tester.tap(find.byKey(const Key('need-open-term:pty:a')));
        await flush();
      });
      await tester.pump();
      expect(es.corner, isNull);
      expect(es.currentKey, '111/term:pty:a');
    });

    testWidgets('show on a device row opens the device panel', (tester) async {
      await tester.pumpWidget(wrap(ebar()));
      t.emit({'event': 'presence', 'id': '111', 'online': true});
      t.emit({'event': 'presence', 'id': '111', 'online': false});
      await tester.runAsync(flush);
      await tester.pump();
      await tester.tap(find.byKey(const Key('needs-you')));
      await tester.pump();
      expect(find.text('mini 离线'), findsOneWidget);
      await tester.runAsync(() async {
        await tester.tap(find.byKey(const Key('need-show-111')));
        await flush();
      });
      await tester.pump();
      expect(es.panel, PanelTab.devices);
      expect(es.deviceTab, '111');
      expect(es.corner, isNull);
    });

    testWidgets('a tap anywhere on a device row opens the device panel too', (tester) async {
      await tester.pumpWidget(wrap(ebar()));
      t.emit({'event': 'presence', 'id': '111', 'online': true});
      t.emit({'event': 'presence', 'id': '111', 'online': false});
      await tester.runAsync(flush);
      await tester.pump();
      await tester.tap(find.byKey(const Key('needs-you')));
      await tester.pump();
      await tester.runAsync(() async {
        await tester.tap(find.text('mini 离线'));
        await flush();
      });
      await tester.pump();
      expect(es.panel, PanelTab.devices);
      expect(es.deviceTab, '111');
      expect(es.corner, isNull);
    });

    testWidgets('a tap on a needs row goes there: a dropped session comes on stage, an asking terminal opens',
        (tester) async {
      await tester.pumpWidget(wrap(ebar()));
      await openApp(tester, 'a');
      await openApp(tester, 'b');
      es.select('111/b');
      port.emit(const DisconnectedEvent(1, 'connection closed'));
      es.hub!.termLists['111'] = const TermList('111', terms: [
        TermRow('term:pty:t', 't', 'claude', null, 1, 0, 0, false, false, ps: TermPs('blocked', kind: 'question')),
      ]);
      es.notifyListeners();
      await tester.pump();
      await tester.tap(find.byKey(const Key('needs-you')));
      await tester.pump();
      expect(find.bySemanticsLabel(RegExp(r'^t @ mini：在提问，切到这个会话$')), findsOneWidget);
      await tester.tap(find.textContaining('a @ mini 已断开'));
      await tester.pump();
      expect(es.currentKey, '111/a');
      expect(es.corner, isNull);
      expect(t.sent.where((m) => m['cmd'] == 'open' && m['reconnect'] == true), isEmpty); // going there is not 重连
      await tester.tap(find.byKey(const Key('needs-you')));
      await tester.pump();
      await tester.runAsync(() async {
        await tester.tap(find.text('t @ mini：在提问'));
        await flush();
      });
      await tester.pump();
      expect(es.currentKey, '111/term:pty:t');
      expect(es.corner, isNull);
    });

    testWidgets('Linux: status queue and needs-you show titled duplicate terminal and jump on tap', (tester) async {
      await tester.pumpWidget(wrap(ebar()));
      Future<void> emitPs(Map<String, Object?> ps) async {
        t.emit({
          'event': 'terms',
          'id': '111',
          'terms': [
            {
              'id': 'term:pty:a',
              'name': 'zsh-2',
              'title': '~/git/rapp · 2',
              'command': 'claude',
              'activity': 1,
              'dead': false,
              'ps': ps,
            },
          ],
          'hosts': [],
        });
        await tester.runAsync(flush);
        await tester.pump();
      }

      await emitPs({'state': 'working', 'seq': 1});
      await emitPs({'state': 'blocked', 'kind': 'permission', 'msg': 'approve Bash: ls', 'seq': 2});
      await tester.tap(find.byKey(const Key('hint-button')));
      await tester.pump();
      expect(
        find.descendant(
          of: find.byKey(const Key('hint-history')),
          matching: find.text('~/git/rapp · 2 @ mini：等确认 · approve Bash: ls'),
        ),
        findsOneWidget,
      );
      await tester.runAsync(() async {
        await tester.tap(find.byKey(const Key('queue-0')));
        await flush();
      });
      await tester.pump();
      expect(es.corner, isNull);
      expect(es.currentKey, '111/term:pty:a');
      await openApp(tester, 'Safari');
      expect(es.currentKey, '111/Safari');
      await tester.tap(find.byKey(const Key('needs-you')));
      await tester.pump();
      expect(find.text('~/git/rapp · 2 @ mini：等确认 · approve Bash: ls'), findsOneWidget);
      await tester.runAsync(() async {
        await tester.tap(find.text('~/git/rapp · 2 @ mini：等确认 · approve Bash: ls'));
        await flush();
      });
      await tester.pump();
      expect(es.corner, isNull);
      expect(es.currentKey, '111/term:pty:a');
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

    testWidgets('a pinned clip of an ended session offers no 插入 when its sid comes back (S6-4b)', (tester) async {
      await tester.pumpWidget(wrap(ebar()));
      await openApp(tester, 'Safari');
      port.emit(const ClipsEvent(1, [ClipRow(7, 'old', true)]));
      await tester.runAsync(() async {
        await es.togglePin(es.resources.clips.single);
        es.endCurrent();
        port.emit(const ClosedEvent(1, 'rapp-client: quit'));
        await flush();
      });
      nextSid = 0; // 重启服务: the hub numbers from 1 again
      await openApp(tester, 'Safari');
      expect(es.currentRemote!.sid, 1);
      final local = find.byKey(const Key('session-menu'));
      await tester.tap(local.evaluate().isNotEmpty ? local : find.byKey(const Key('traffic')));
      await tester.pump();
      expect(find.text('old'), findsOneWidget);
      expect(find.text('插入'), findsNothing);
      port.emit(const ClipsEvent(1, [ClipRow(7, 'new', true)]));
      await tester.pump();
      expect(find.text('插入'), findsOneWidget);
    });

    testWidgets('the stream menu forces the current host onto the relay, only with a relay set', (tester) async {
      await tester.pumpWidget(wrap(ebar()));
      await openApp(tester, 'Safari');
      // The 会话 group sits in its own menu when the bar is split.
      Finder menu() {
        final session = find.byKey(const Key('session-menu'));
        return session.evaluate().isNotEmpty ? session : find.byKey(const Key('traffic'));
      }

      await tester.tap(menu());
      await tester.pump();
      expect(find.text('改走中继'), findsNothing);
      es.closeCorner();
      es.setRelaySet(true);
      await tester.pump();
      await tester.tap(menu());
      await tester.pump();
      await tester.ensureVisible(find.text('改走中继'));
      await tester.tap(find.text('改走中继'));
      await tester.pump();
      expect(es.corner, isNull);
      expect(t.sent.last, {'cmd': 'set_route', 'id': '111', 'route': 'relay', 'req': anything});
    });

    Finder sessionMenu() {
      final session = find.byKey(const Key('session-menu'));
      return session.evaluate().isNotEmpty ? session : find.byKey(const Key('traffic'));
    }

    testWidgets('the stream menu has no 加入项目 or 存成项目, with projects or without', (tester) async {
      es.createProject('写周报');
      await tester.pumpWidget(wrap(ebar()));
      await openApp(tester, 'Safari');
      await tester.tap(sessionMenu());
      await tester.pump();
      expect(find.byKey(const Key('add-to-project')), findsNothing);
      expect(find.byKey(const Key('add-save-project')), findsNothing);
      expect(find.text('加入项目'), findsNothing);
      expect(find.text('存成项目'), findsNothing);
    });

    testWidgets('opening needs closes the stream menu', (tester) async {
      await tester.pumpWidget(wrap(ebar()));
      await openApp(tester, 'Safari');
      await tester.tap(find.byKey(const Key('traffic')));
      await tester.pump();
      expect(find.byKey(const Key('stream-menu-scrim')), findsOneWidget);
      await tester.tap(find.byKey(const Key('needs-you')));
      await tester.pump();
      expect(find.byKey(const Key('stream-menu-scrim')), findsNothing);
      expect(find.byKey(const Key('needs-scrim')), findsOneWidget);
      expect(es.corner, Corner.needs);
    });

    testWidgets('a tap outside closes the open corner, the top bar included', (tester) async {
      await tester.pumpWidget(wrap(ebar()));
      await openApp(tester, 'Safari');
      es.toggleCorner(Corner.needs);
      await tester.pump();
      expect(find.byKey(const Key('needs-scrim')), findsOneWidget);
      // The tap still reaches the button: the panel opens and the popover goes.
      await tester.tap(find.byKey(const Key('panel-button')));
      await tester.pump();
      expect(es.corner, isNull);
      expect(es.panel, isNotNull);
      expect(find.byKey(const Key('needs-scrim')), findsNothing);

      await tester.tap(find.byKey(const Key('traffic')));
      await tester.pump();
      expect(es.corner, Corner.stream);
      await tester.tap(find.byKey(const Key('fullscreen-button')));
      await tester.pump();
      expect(es.corner, isNull);
      expect(find.byKey(const Key('stream-menu-scrim')), findsNothing);

      // Below the bar too, and a tap inside the popover keeps it.
      es.toggleCorner(Corner.needs);
      await tester.pump();
      await tester.tap(find.text('没有需要你处理的事'));
      await tester.pump();
      expect(es.corner, Corner.needs);
      await tester.tapAt(const Offset(10, 500));
      await tester.pump();
      expect(es.corner, isNull);
    });
  });

  group('window tab rules', () {
    const chrome = 'com.google.Chrome';
    RemoteWindow rw(int id, String title, {WindowKind kind = WindowKind.normal, bool focused = false}) => RemoteWindow(
          id: id,
          parent: 0,
          kind: kind,
          title: title,
          rect: const Rect.fromLTWH(0, 0, 400, 328),
          titleBar: 28,
          resizable: true,
          focused: focused,
          texture: id,
          visible: const Rect.fromLTWH(0, 0, 1, 1),
        );
    const hideFloating = WindowRule(kind: WindowKind.floating, action: RuleAction.hide);

    // The status lamp animates, so pumpAndSettle would never return.
    Future<void> settle(WidgetTester tester) async {
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 600));
    }

    /// The windows live in the menu now: open it before picking or right-clicking a row.
    Future<void> openMenu(WidgetTester tester) async {
      await tester.tap(find.byKey(const Key('window-menu')));
      await settle(tester);
    }

    Future<void> closeMenu(WidgetTester tester) async {
      await tester.tapAt(const Offset(5, 400));
      await settle(tester);
    }

    late FakeSessionPort port;
    late MainState es;
    late AppProfileStore store;

    Future<void> setup(WidgetTester tester, List<RemoteWindow> windows, {List<WindowRule>? rules, double width = 1800}) async {
      // Wide enough that three tabs and the 已隐藏 chip all show (the tab row clips at the slack).
      tester.view.physicalSize = Size(width, 800);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      port = FakeSessionPort();
      store = AppProfileStore('${tmp.path}/shared',
          mine: [if (rules != null) AppProfile(ids: [chrome], name: 'Chrome', windows: rules)]);
      es = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port, profiles: store);
      addTearDown(es.dispose);
      await tester.pumpWidget(wrap(SizedBox(
        width: width,
        child: TopBar(state: es, fullscreen: false, onToggleFullscreen: () {}),
      )));
      await tester.runAsync(() async {
        t.onSend = (m) {
          if (m['cmd'] == 'open') {
            t.emit({
              'event': 'opened', 'sid': 1, 'id': m['id'], 'app': m['app'], 'path': 'lan',
              'port': 5001, 'token': 'tk', 'req': m['req'],
            });
          }
        };
        es.openOrSwitch('111', chrome, 'Chrome');
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      });
      await tester.pump();
      es.stageSize(const Size(800, 600));
      port.emit(const ReadyEvent(1, 'Chrome'));
      port.emit(WindowsEvent(1, windows));
      await tester.pump();
    }

    final three = [rw(1, 'Main'), rw(2, 'Downloads', kind: WindowKind.floating), rw(3, 'Other')];

    testWidgets('right-click a row, 隐藏这类窗口: the window goes, a snackbar offers 撤销', (tester) async {
      await setup(tester, three);
      await openMenu(tester);
      await tester.tap(find.byKey(const Key('window-row-2')), buttons: kSecondaryButton);
      await settle(tester);
      await tester.tap(find.text('隐藏这类窗口'));
      await settle(tester);
      expect(find.text('已隐藏，可在 app 配置里改'), findsOneWidget);
      await openMenu(tester);
      expect(find.text('Downloads'), findsOneWidget); // in the 已隐藏 group now
      expect(find.text('已隐藏 1 个'), findsOneWidget);
      await closeMenu(tester);
      await tester.tap(find.text('撤销'));
      await settle(tester);
      await openMenu(tester);
      expect(find.text('已隐藏 1 个'), findsNothing);
      expect(find.byKey(const Key('window-row-2')), findsOneWidget); // a window again
    });

    testWidgets('这个窗口不要输入区 shows its snackbar', (tester) async {
      await setup(tester, three);
      await openMenu(tester);
      await tester.tap(find.byKey(const Key('window-row-3')), buttons: kSecondaryButton);
      await settle(tester);
      await tester.tap(find.text('这个窗口不要输入区'));
      await settle(tester);
      expect(find.text('已关掉这个窗口的输入区，可在 app 配置里改'), findsOneWidget);
      expect(store.mine.single.windows!.single.action, RuleAction.noComposer);
    });

    testWidgets('the 隐藏这类窗口 snackbar goes away on its own, after 10 seconds', (tester) async {
      await setup(tester, three);
      await openMenu(tester);
      await tester.tap(find.byKey(const Key('window-row-2')), buttons: kSecondaryButton);
      await settle(tester);
      await tester.tap(find.text('隐藏这类窗口'));
      await settle(tester);
      expect(find.text('已隐藏，可在 app 配置里改'), findsOneWidget);
      // A line with a button (撤销) stays 10 seconds (SF-261213-34).
      await tester.pump(const Duration(seconds: 9));
      expect(find.text('已隐藏，可在 app 配置里改'), findsOneWidget);
      await tester.pump(const Duration(seconds: 1));
      await settle(tester);
      expect(find.text('已隐藏，可在 app 配置里改'), findsNothing);
      await openMenu(tester);
      expect(find.text('已隐藏 1 个'), findsOneWidget);
    });

    testWidgets('隐藏这类窗口 is greyed for the main window', (tester) async {
      await setup(tester, three);
      await openMenu(tester);
      await tester.tap(find.byKey(const Key('window-row-1')), buttons: kSecondaryButton);
      await settle(tester);
      final item = tester.widget<PopupMenuItem<String>>(
          find.ancestor(of: find.text('隐藏这类窗口'), matching: find.byType(PopupMenuItem<String>)));
      expect(item.enabled, isFalse);
    });

    testWidgets('the 已隐藏 group: 这次显示 and 不再隐藏 work with one window left', (tester) async {
      final two = [rw(1, 'Main'), rw(2, 'w2', kind: WindowKind.floating)];
      await setup(tester, two, rules: [hideFloating]);
      // One window and one hidden: the menu opens for the hidden one alone.
      await openMenu(tester);
      expect(find.text('已隐藏 1 个'), findsOneWidget);
      expect(find.text('w2'), findsOneWidget); // the unclickable name row
      await tester.tap(find.text('这次显示'));
      await settle(tester);
      expect(find.text('w2'), findsOneWidget); // a window now, named on the button
      await openMenu(tester);
      expect(find.text('已隐藏 1 个'), findsNothing);
      await closeMenu(tester);

      // A fresh table with the rule again: 不再隐藏 removes the rule.
      await setup(tester, two, rules: [hideFloating]);
      await openMenu(tester);
      await tester.tap(find.text('不再隐藏'));
      await settle(tester);
      expect(store.mine.where((p) => p.windows?.isNotEmpty ?? false), isEmpty);
      await openMenu(tester);
      expect(find.text('已隐藏 1 个'), findsNothing);
    });

    testWidgets('the control stays on screen with many windows at a narrow width', (tester) async {
      final many = [
        for (var i = 1; i <= 8; i++) rw(i, 'Window number $i'),
        rw(9, 'w9', kind: WindowKind.floating),
      ];
      await setup(tester, many, rules: [hideFloating], width: 460);
      final button = find.byKey(const Key('window-menu'));
      expect(button, findsOneWidget);
      final r = tester.getRect(button);
      expect(r.left, greaterThanOrEqualTo(0));
      expect(r.right, lessThanOrEqualTo(460));
      expect(tester.getRect(find.byType(TopBar)).contains(r.center), isTrue);
      expect(tester.takeException(), isNull);
      // Hit-testable, and the hidden window is still reachable.
      await openMenu(tester);
      expect(find.text('这次显示'), findsOneWidget);
    });

    testWidgets('the control is selected while A focuses a hidden window', (tester) async {
      await setup(tester, [rw(1, 'Main'), rw(2, 'w2', kind: WindowKind.floating, focused: true)], rules: [hideFloating]);
      expect(tester.widget<Semantics>(find.byKey(const Key('window-menu'))).properties.selected, isTrue);
    });
  });
  group('project in the top bar', () {
    var now = DateTime(2026, 11, 15, 10);

    Future<void> boot(WidgetTester tester) async {
      s.dispose();
      now = DateTime(2026, 11, 15, 10);
      s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => now);
      await tester.pumpWidget(wrap(bar()));
    }

    testWidgets('the cue replaces the second line for five seconds, without accent or blink', (tester) async {
      await boot(tester);
      final a = s.createProject('A')!;
      final b = s.createProject('B')!;
      s.addMember(a.id, const AppRef('111', 'Safari', 'Safari'));
      await open(tester, 1, 'Safari');
      s.switchProject(a.id);
      s.switchProject(b.id);
      now = now.add(const Duration(minutes: 25));
      s.switchProject(a.id);
      await tester.pump();
      final cue = find.byKey(const Key('return-cue'));
      final text = tester.widget<Text>(cue);
      expect(text.data, '25 分钟前离开');
      expect(text.style!.color, RappTokens.of(tester.element(cue)).muted);
      expect(text.style!.fontWeight!.value, lessThan(FontWeight.w600.value));
      expect(find.text('mini · A'), findsNothing);
      await tester.pump(MainState.cueFor);
      expect(find.byKey(const Key('return-cue')), findsNothing);
      expect(find.text('mini · A'), findsOneWidget);
    });

    testWidgets('the project menu shows with a project, ahead of the session list: projects, 全部, 自由区', (tester) async {
      await boot(tester);
      expect(find.byKey(const Key('project-menu')), findsNothing); // no project: nothing to narrow to
      expect(find.byKey(const Key('overview-button')), findsOneWidget);
      final a = s.createProject('写周报')!;
      final b = s.createProject('发版')!;
      await tester.pump();
      final btn = find.byKey(const Key('project-menu'));
      expect(btn, findsOneWidget);
      // It is 全景 now: no separate button; 全部 is named like any scope, so the button is as easy to hit.
      expect(find.byKey(const Key('overview-button')), findsNothing);
      expect(tester.widget<Text>(find.byKey(const Key('project-menu-label'))).data, '全部');
      expect(tester.getSize(btn).width, greaterThan(ProjectMenu.compactWidth));
      expect(tester.widget<Icon>(find.byKey(const Key('project-menu-icon'))).icon, ProjectMenu.buttonIcon);
      expect(tester.getSize(btn).height, greaterThanOrEqualTo(48));
      // Compact: icon and arrow fit the 48 the top bar budgets for it, without an overflow.
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(body: Align(alignment: Alignment.topLeft, child: SizedBox(width: 48, child: ProjectMenu(state: s, compact: true)))),
      ));
      expect(tester.takeException(), isNull);
      expect(tester.getSize(find.byKey(const Key('project-menu'))).width, ProjectMenu.compactWidth);
      await tester.pumpWidget(Container());
      await boot(tester);
      // Ahead of the session list: it narrows what the list holds.
      expect(tester.getRect(btn).right, lessThanOrEqualTo(tester.getRect(find.byKey(const Key('prev'))).left + 0.01));
      expect(tester.getRect(btn).left, greaterThanOrEqualTo(tester.getRect(find.byKey(const Key('panel-button'))).right - 0.01));
      s.switchProject(a.id);
      await tester.pump();
      expect(tester.widget<Text>(find.byKey(const Key('project-menu-label'))).data, '写周报');
      await tester.tap(find.byKey(const Key('project-menu-arrow')));
      await tester.pumpAndSettle();
      // Nothing to go back to yet: no ↩ row.
      expect(find.byKey(const Key('project-row-back')), findsNothing);
      final rows = ['project-row-all', 'project-row-free-zone', 'project-row-${a.id}', 'project-row-${b.id}'];
      final ys = [for (final k in rows) tester.getRect(find.byKey(Key(k))).top];
      expect([...ys]..sort(), ys, reason: '全部 first, then 自由区, then the projects');
      expect(find.byType(PopupMenuDivider), findsNothing, reason: 'no dividers');
      expect(find.descendant(of: find.byKey(const Key('project-row-all')), matching: find.text('全部')), findsOneWidget);
      expect(find.descendant(of: find.byKey(const Key('project-row-free-zone')), matching: find.text('自由区')), findsOneWidget);
      expect(find.descendant(of: find.byKey(const Key('project-row-all')), matching: find.byIcon(ProjectMenu.allIcon)), findsOneWidget);
      expect(find.descendant(of: find.byKey(Key('project-row-${b.id}')), matching: find.byIcon(ProjectMenu.projectIcon)), findsOneWidget);
      expect(find.descendant(of: find.byKey(const Key('project-row-free-zone')), matching: find.byIcon(ProjectMenu.freeZoneIcon)), findsOneWidget);
      final current = tester.widget<Text>(find.descendant(of: find.byKey(Key('project-row-${a.id}')), matching: find.text('写周报')));
      expect(current.style?.fontWeight, isNull, reason: 'the current one is ticked, not bold');
      expect(find.byIcon(Icons.check), findsOneWidget);
      expect(find.descendant(of: find.byKey(Key('project-row-${a.id}')), matching: find.byIcon(Icons.check)), findsOneWidget);
      await tester.tap(find.byKey(Key('project-row-${b.id}')));
      await tester.pumpAndSettle();
      expect(s.currentProject, b.id);
      expect(tester.widget<Text>(find.byKey(const Key('project-menu-label'))).data, '发版');
      // The one left heads the menu as ↩ 写周报, without keys (the arrows step the rows); no row says 上一个 any more.
      await tester.tap(find.byKey(const Key('project-menu-arrow')));
      await tester.pumpAndSettle();
      expect(find.text('上一个'), findsNothing);
      final back = find.byKey(const Key('project-row-back'));
      expect(find.descendant(of: back, matching: find.text('↩ 写周报')), findsOneWidget);
      expect(find.descendant(of: back, matching: find.byType(Text)), findsOneWidget);
      // The test platform (Android) shows no keys on any row.
      expect(find.byKey(Key('project-row-all-keys')), findsNothing);
      expect(tester.getRect(back).top, lessThan(tester.getRect(find.byKey(Key('project-row-${b.id}'))).top));
      await tester.tap(find.byKey(const Key('project-row-free-zone')));
      await tester.pumpAndSettle();
      expect((s.freeZone, s.currentProject), (true, null));
      expect(tester.widget<Text>(find.byKey(const Key('project-menu-label'))).data, '自由区');
      expect(tester.widget<Icon>(find.byKey(const Key('project-menu-icon'))).icon, ProjectMenu.buttonIcon);
      await tester.tap(find.byKey(const Key('project-menu-arrow')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('project-row-all')));
      await tester.pumpAndSettle();
      expect((s.freeZone, s.currentProject), (false, null));
      expect(tester.widget<Text>(find.byKey(const Key('project-menu-label'))).data, '全部');
      s.switchFreeZone();
      s.deleteProject(a.id);
      s.deleteProject(b.id);
      await tester.pump();
      expect(find.byKey(const Key('project-menu')), findsNothing, reason: 'no project: all of it is 自由区');
      expect(find.byKey(const Key('overview-button')), findsOneWidget);
      expect(s.freeZone, isFalse);
      await tester.pump(MainState.undoFor);
      await tester.pump(MainState.cueFor);
    });

    testWidgets('pinned projects lead the menu; the ↩ row goes back to the previous project', (tester) async {
      await boot(tester);
      final a = s.createProject('A')!;
      final b = s.createProject('B')!;
      s.togglePinned(b.id);
      s.switchProject(a.id);
      s.switchProject(b.id);
      await tester.pump();
      await tester.tap(find.byKey(const Key('project-menu-arrow')));
      await tester.pumpAndSettle();
      final rows = ['project-row-all', 'project-row-back', 'project-row-free-zone', 'project-row-${b.id}', 'project-row-${a.id}'];
      final ys = [for (final k in rows) tester.getRect(find.byKey(Key(k))).top];
      expect([...ys]..sort(), ys, reason: '全部, ↩, then 自由区 with pinned and the rest');
      expect(find.byType(PopupMenuDivider), findsNothing, reason: 'no dividers');
      expect(find.descendant(of: find.byKey(const Key('project-row-back')), matching: find.text('↩ A')), findsOneWidget);
      await tester.tap(find.byKey(const Key('project-row-back')));
      await tester.pumpAndSettle();
      expect(s.currentProject, a.id);
      expect(tester.widget<Text>(find.byKey(const Key('project-menu-label'))).data, 'A');
    });

    testWidgets('the rows the arrows go to carry this device\'s keys', (tester) async {
      Future<void> keysOn(TargetPlatform p, String? prev, String? next) async {
        debugDefaultTargetPlatformOverride = p;
        await tester.pumpWidget(Container());
        await boot(tester);
        final a = s.createProject('写周报')!;
        final b = s.createProject('发版')!;
        s.switchProject(b.id);
        await tester.pump();
        await tester.tap(find.byKey(const Key('project-menu-arrow')));
        await tester.pumpAndSettle();
        // 全部, 自由区, 写周报, 发版: from 发版, ← is 写周报 and → wraps to 全部.
        String? keys(String row) => tester.widgetList<Text>(find.byKey(Key('$row-keys'))).firstOrNull?.data;
        expect((keys('project-row-${a.id}'), keys('project-row-all')), (prev, next), reason: '$p');
        expect(keys('project-row-free-zone'), isNull);
        expect(keys('project-row-${b.id}'), isNull);
        await tester.tapAt(const Offset(5, 400));
        await tester.pumpAndSettle();
      }

      try {
        await keysOn(TargetPlatform.macOS, '⌃⌘←', '⌃⌘→');
        await keysOn(TargetPlatform.windows, 'Alt+Shift+←', 'Alt+Shift+→');
        await keysOn(TargetPlatform.linux, 'Alt+Shift+←', 'Alt+Shift+→');
        await keysOn(TargetPlatform.android, null, null);
        // An iPad shows them only with a keyboard attached.
        await keysOn(TargetPlatform.iOS, null, null);
        keyboardAttached.value = true;
        await keysOn(TargetPlatform.iOS, '⌃⌘←', '⌃⌘→');
      } finally {
        keyboardAttached.value = false;
        debugDefaultTargetPlatformOverride = null;
      }
    });

    testWidgets('the name gets what the bar leaves, cut short, down to a Duo-wide bar', (tester) async {
      await boot(tester);
      final p = s.createProject('rapp')!;
      final long = s.createProject('一个名字很长很长的项目')!;
      s.switchProject(p.id);
      Future<Size> at(double width) async {
        await tester.pumpWidget(wrap(SizedBox(
          width: width,
          child: TopBar(state: s, fullscreen: false, onToggleFullscreen: () {}),
        )));
        expect(tester.takeException(), isNull, reason: 'no overflow at $width');
        return tester.getSize(find.byKey(const Key('project-menu')));
      }

      // A Duo-wide bar used to fold it to the icon (it wanted 312 spare); now the name shows.
      await at(640);
      expect(tester.widget<Text>(find.byKey(const Key('project-menu-label'))).data, 'rapp');
      // Too narrow for the icon, the ▾ and a few letters: the icon alone.
      expect((await at(400)).width, lessThanOrEqualTo(ProjectMenu.compactWidth));
      expect(find.byKey(const Key('project-menu-label')), findsNothing);
      // 全部 shows and folds at the same widths.
      s.leaveProject();
      await at(640);
      expect(tester.widget<Text>(find.byKey(const Key('project-menu-label'))).data, '全部');
      expect((await at(400)).width, lessThanOrEqualTo(ProjectMenu.compactWidth));
      // A long name is cut to what is left, never past the widest.
      s.switchProject(long.id);
      for (final w in [520.0, 560.0, 640.0, 1200.0]) {
        final size = await at(w);
        expect(find.byKey(const Key('project-menu-label')), findsOneWidget, reason: '$w');
        expect(size.width, inInclusiveRange(ProjectMenu.namedMinWidth - 0.01, ProjectMenu.fullWidth + 0.01));
      }
    });

    testWidgets('the first project leaves you in 全部; the menu shows', (tester) async {
      await boot(tester);
      expect(find.byKey(const Key('project-menu')), findsNothing);
      s.createProject('A');
      await tester.pump();
      expect(s.scope, const Scope.all());
      expect(find.byKey(const Key('project-menu')), findsOneWidget);
      expect(tester.widget<Text>(find.byKey(const Key('project-menu-label'))).data, '全部');
      expect(find.byKey(const Key('project-menu-dot')), findsNothing);
    });

    testWidgets('with a project the menu is 全景: the current row opens it and goes back; raised while it shows',
        (tester) async {
      await boot(tester);
      final a = s.createProject('A')!;
      s.switchProject(a.id); // lands on 全景
      await tester.pump();
      expect(s.overview, isTrue);
      bool raised() => tester.getSemantics(find.byKey(const Key('project-menu-overview'))).flagsCollection.isSelected == Tristate.isTrue;
      expect(raised(), isTrue);
      // The current row in 全景: back to the window.
      await tester.tap(find.byKey(const Key('project-menu-arrow')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(Key('project-row-${a.id}')));
      await tester.pumpAndSettle();
      expect((s.overview, s.currentProject), (false, a.id));
      expect(raised(), isFalse);
      // and in the window: its 全景.
      await tester.tap(find.byKey(const Key('project-menu-arrow')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(Key('project-row-${a.id}')));
      await tester.pumpAndSettle();
      expect((s.overview, s.currentProject), (true, a.id));
      // Another scope from the window lands on its 全景.
      s.toggleOverview();
      await tester.pump();
      await tester.tap(find.byKey(const Key('project-menu-arrow')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('project-row-free-zone')));
      await tester.pumpAndSettle();
      expect((s.overview, s.freeZone), (true, true));
    });

    testWidgets('anywhere but the ▾ goes to the scope\'s 全景 and back; only the ▾ opens the menu', (tester) async {
      await boot(tester);
      final a = s.createProject('A')!;
      s.switchProject(a.id);
      s.toggleOverview(); // in the window
      await tester.pump();
      final menu = find.byKey(const Key('project-menu'));
      final arrow = find.byKey(const Key('project-menu-arrow'));
      final row = find.byKey(Key('project-row-${a.id}'));
      Future<void> check(String why) async {
        final r = tester.getRect(menu), v = tester.getRect(arrow);
        // The two halves fill the button: no strip of it does nothing, or the other half's thing.
        expect(tester.getRect(find.byKey(const Key('project-menu-overview'))),
            Rect.fromLTRB(r.left, r.top, v.left, r.bottom), reason: why);
        expect((v.top, v.right, v.bottom), (r.top, r.right, r.bottom), reason: why);
        expect(v.width, greaterThanOrEqualTo(24), reason: why);
        final label = find.byKey(const Key('project-menu-label'));
        for (final at in [
          tester.getCenter(find.byKey(const Key('project-menu-icon'))),
          if (label.evaluate().isNotEmpty) tester.getCenter(label),
          r.topLeft + const Offset(2, 2),
          Offset(v.left - 2, r.bottom - 2),
        ]) {
          for (final on in [true, false]) {
            await tester.tapAt(at);
            await tester.pumpAndSettle();
            expect((s.overview, s.currentProject), (on, a.id), reason: '$why $at');
            expect(row, findsNothing, reason: '$why $at: no menu');
          }
        }
        for (final at in [v.center, v.topLeft + const Offset(2, 2), v.bottomRight - const Offset(2, 2)]) {
          await tester.tapAt(at);
          await tester.pumpAndSettle();
          expect(row, findsOneWidget, reason: '$why $at');
          expect(s.overview, isFalse, reason: '$why $at');
          await tester.tapAt(const Offset(5, 400));
          await tester.pumpAndSettle();
          expect(row, findsNothing);
        }
      }

      await check('named');
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(
          body: Align(
            alignment: Alignment.topLeft,
            child: ListenableBuilder(listenable: s, builder: (_, _) => ProjectMenu(state: s, compact: true)),
          ),
        ),
      ));
      expect(find.byKey(const Key('project-menu-label')), findsNothing);
      expect(tester.getSize(menu).width, ProjectMenu.compactWidth);
      await check('compact');
    });

    testWidgets('全部 is whole on the narrowest button that names it', (tester) async {
      await boot(tester);
      s.createProject('A');
      Future<double> nameAt(double width) async {
        await tester.pumpWidget(wrap(Align(alignment: Alignment.topLeft, child: ProjectMenu(state: s, width: width))));
        return tester.getSize(find.byKey(const Key('project-menu-label'))).width;
      }

      expect(await nameAt(ProjectMenu.namedMinWidth), await nameAt(ProjectMenu.fullWidth));
    });

    testWidgets('assistive tech sees two buttons: 全景 and the menu', (tester) async {
      await boot(tester);
      final a = s.createProject('A')!;
      s.switchProject(a.id);
      s.toggleOverview();
      await tester.pump();
      tester.semantics.tap(find.semantics.byLabel('全景：A'));
      await tester.pumpAndSettle();
      expect(s.overview, isTrue);
      tester.semantics.tap(find.semantics.byLabel('切换范围'));
      await tester.pumpAndSettle();
      expect(find.byKey(Key('project-row-${a.id}')), findsOneWidget);
    });

    testWidgets('a dot by the name and on the row of a project waiting outside the scope', (tester) async {
      await boot(tester);
      await open(tester, 1, 't1');
      await open(tester, 2, 't2');
      await open(tester, 3, 't3');
      final a = s.createProject('A')!;
      final b = s.createProject('B')!;
      s.addMember(a.id, const AppRef('111', 't1', 't1'));
      s.addMember(b.id, const AppRef('111', 't2', 't2'));
      void block(String id) {
        hub.termLists['111'] = TermList('111', terms: [
          TermRow(id, id, 'claude', null, 1, 0, 0, false, false, ps: const TermPs('blocked', seq: 1)),
        ]);
        hub.notifyListeners();
      }

      // The 需要你 lamp blinks: pumpAndSettle would never settle.
      Future<void> settle() async {
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 500));
      }

      final menu = find.byKey(const Key('project-menu'));
      final dot = find.byKey(const Key('project-menu-dot'));
      Future<void> openMenu() => tester.tap(find.byKey(const Key('project-menu-arrow')));
      s.switchProject(a.id);
      await tester.pump();
      // Nothing waits outside: no dot anywhere.
      expect(dot, findsNothing);
      await openMenu();
      await settle();
      expect(find.byKey(Key('project-dot-${b.id}')), findsNothing);
      await tester.tap(find.byKey(Key('project-row-${a.id}')));
      await settle();
      block('t2');
      await tester.pump();
      expect(find.descendant(of: menu, matching: dot), findsOneWidget);
      await openMenu();
      await settle();
      expect(find.descendant(of: find.byKey(Key('project-row-${b.id}')), matching: find.byKey(Key('project-dot-${b.id}'))),
          findsOneWidget);
      expect(find.byKey(Key('project-dot-${a.id}')), findsNothing);
      expect(find.byKey(const Key('project-dot-free-zone')), findsNothing);
      await tester.tap(find.byKey(Key('project-row-${a.id}')));
      await settle();
      // In B it waits inside: no dot. In 全部 nothing is outside: no dot either.
      s.switchProject(b.id);
      await tester.pump();
      expect(dot, findsNothing);
      s.leaveProject();
      await tester.pump();
      expect(dot, findsNothing);
      await openMenu();
      await settle();
      expect(find.byKey(Key('project-dot-${b.id}')), findsNothing);
      await tester.tap(find.byKey(const Key('project-row-all')));
      await settle();
      // One in no project waits: in A the 自由区 row has the dot.
      block('t3');
      s.switchProject(a.id);
      await tester.pump();
      expect(dot, findsOneWidget);
      await openMenu();
      await settle();
      expect(find.byKey(const Key('project-dot-free-zone')), findsOneWidget);
      expect(find.byKey(Key('project-dot-${b.id}')), findsNothing);
      await tester.tap(find.byKey(Key('project-row-${a.id}')));
      await settle();
      // Compact: the dot sits on the icon's corner, inside the 48 the bar budgets.
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(body: Align(alignment: Alignment.topLeft, child: SizedBox(width: 48, child: ProjectMenu(state: s, compact: true)))),
      ));
      expect(tester.takeException(), isNull);
      expect(find.descendant(of: menu, matching: dot), findsOneWidget);
      expect(tester.getSize(menu).width, ProjectMenu.compactWidth);
      await tester.pump(MainState.cueFor);
    });

    testWidgets('the second line names the current project when the session is in several', (tester) async {
      await boot(tester);
      final a = s.createProject('写周报')!;
      final b = s.createProject('发版')!;
      s.addMember(a.id, const AppRef('111', 'Safari', 'Safari'));
      s.addMember(b.id, const AppRef('111', 'Safari', 'Safari'));
      await open(tester, 1, 'Safari');
      s.switchProject(b.id);
      await tester.pump();
      expect(find.text('mini · 发版等'), findsOneWidget);
    });

    testWidgets('后退 crosses projects: back to a session of another project switches to it', (tester) async {
      await boot(tester);
      final a = s.createProject('A')!;
      final b = s.createProject('B')!;
      s.addMember(a.id, const AppRef('111', 'Safari', 'Safari'));
      s.addMember(b.id, const AppRef('111', 'Mail', 'Mail'));
      await open(tester, 1, 'Safari');
      await open(tester, 2, 'Mail');
      s.switchProject(a.id);
      s.select('111/Safari');
      s.switchProject(b.id);
      await tester.pump();
      expect(s.currentKey, '111/Mail');
      await tester.tap(find.byKey(const Key('prev')));
      await tester.pump();
      expect((s.currentProject, s.currentKey), (a.id, '111/Safari'));
      await tester.pump(MainState.cueFor);
    });

    testWidgets('with a current project and no session the bar names the project', (tester) async {
      await boot(tester);
      final a = s.createProject('写周报')!;
      await tester.pump();
      expect(find.text('没有选中的会话'), findsOneWidget);
      s.switchProject(a.id);
      await tester.pump();
      expect(find.descendant(of: find.byKey(const Key('session-block')), matching: find.text('写周报')), findsOneWidget);
      expect(find.text('没有选中的会话'), findsNothing);
    });

    testWidgets('with nothing open in the project the cue shows under its name', (tester) async {
      await boot(tester);
      final a = s.createProject('写周报')!;
      final b = s.createProject('发版')!;
      s.switchProject(a.id);
      s.switchProject(b.id);
      now = now.add(const Duration(minutes: 25));
      s.switchProject(a.id);
      await tester.pump();
      expect(find.descendant(of: find.byKey(const Key('session-block')), matching: find.text('写周报')), findsOneWidget);
      final cue = find.byKey(const Key('return-cue'));
      expect(tester.widget<Text>(cue).data, '25 分钟前离开');
      expect(tester.widget<Text>(cue).style!.color, RappTokens.of(tester.element(cue)).muted);
      await tester.pump(MainState.cueFor);
      expect(find.byKey(const Key('return-cue')), findsNothing);
      expect(find.descendant(of: find.byKey(const Key('session-block')), matching: find.text('写周报')), findsOneWidget);
    });
  });
  // iPad spec §7.2: the bar yields in order as the window narrows, and never loses the three.
  group('iPad widths', () {
    late FakeSessionPort port;
    late MainState es;

    setUp(() {
      port = FakeSessionPort();
      t.onSend = (m) {
        if (m['cmd'] == 'open') {
          t.emit({
            'event': 'opened', 'sid': 1, 'id': m['id'], 'app': m['app'], 'path': 'lan',
            'port': 5001, 'token': 'tk', 'req': m['req'],
          });
        }
      };
      s.dispose();
      s = es = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port);
    });

    RemoteWindow rw(int id, String title) => RemoteWindow(
          id: id, parent: 0, kind: WindowKind.normal, title: title, rect: const Rect.fromLTWH(0, 0, 400, 328),
          titleBar: 28, resizable: true, focused: false, texture: id, visible: const Rect.fromLTWH(0, 0, 1, 1));

    Future<void> at(WidgetTester tester, double w) => tester.pumpWidget(wrap(Align(
          alignment: Alignment.topLeft,
          child: SizedBox(width: w, child: TopBar(state: es, fullscreen: false, onToggleFullscreen: () {})),
        )));

    /// Everything the bar can carry: an embedded session with two windows, a measured relay, a hint.
    Future<void> boot(WidgetTester tester) async {
      // Wider than the default 800 surface, so the sweep is never clamped.
      tester.view.physicalSize = const Size(1300, 600);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await at(tester, 1200);
      await tester.runAsync(() async {
        t.emit({'event': 'net', 'level': 'ok', 'rtt_ms': 160, 'loss': 0.03});
        es.openOrSwitch('111', 'Safari', 'Safari');
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      });
      await tester.pump();
      es.stageSize(const Size(800, 600));
      port.emit(const ReadyEvent(1, 'Safari'));
      port.emit(WindowsEvent(1, [rw(1, 'One'), rw(2, 'Two')]));
      es.hint = '已打开 Safari';
      es.notifyListeners();
      await tester.pump();
    }

    testWidgets('iPad widths fit and keep the three', (tester) async {
      await boot(tester);
      for (final w in [1194.0, 1024.0, 834.0, 744.0, 600.0, 507.0]) {
        await at(tester, w);
        await tester.pump();
        expect(tester.takeException(), isNull, reason: '$w');
        expect(find.byKey(const Key('session-block')), findsOneWidget, reason: '$w');
        expect(find.byType(NeedsYouAnchor), findsOneWidget, reason: '$w');
        expect(find.byKey(const Key('traffic')), findsOneWidget, reason: '$w');
        final bar = find.byType(TopBar);
        for (final f in [
          find.descendant(of: bar, matching: find.byType(IconButton)),
          find.descendant(of: bar, matching: find.byType(InkWell)),
        ]) {
          for (final e in f.evaluate()) {
            final size = tester.getSize(find.byWidget(e.widget));
            expect(size.width, greaterThanOrEqualTo(48), reason: '$w ${e.widget}');
            expect(size.height, greaterThanOrEqualTo(48), reason: '$w ${e.widget}');
          }
        }
      }
    });

    testWidgets('yield order', (tester) async {
      await boot(tester);
      bool full() {
        final m = tester.widgetList<WindowMenu>(find.byType(WindowMenu));
        return m.isNotEmpty && !m.single.compact;
      }

      final checks = <String, bool Function()>{
        'hint': () => find.byKey(const Key('hint-text')).evaluate().isNotEmpty,
        'split': () => find.byKey(const Key('session-menu')).evaluate().isNotEmpty,
        'window': full,
      };
      // The widest width each is gone at, sweeping up; each stays once it came.
      final gone = {for (final k in checks.keys) k: 0.0};
      final came = <String>{};
      for (var w = 300.0; w <= 1200; w += 10) {
        await at(tester, w);
        await tester.pump();
        expect(tester.takeException(), isNull, reason: '$w');
        for (final MapEntry(:key, :value) in checks.entries) {
          if (value()) {
            came.add(key);
          } else {
            expect(came, isNot(contains(key)), reason: '$key came back off at $w');
            gone[key] = w;
          }
        }
      }
      expect(came, checks.keys.toSet(), reason: 'all three at 1200');
      expect(gone['hint'], greaterThanOrEqualTo(gone['split']!), reason: '$gone');
      expect(gone['split'], greaterThanOrEqualTo(gone['window']!), reason: '$gone');
    });

    testWidgets('iOS: the fullscreen button is there and the iPad widths still fit and keep the three', (tester) async {
      final was = caps;
      caps = PlatformCaps.forOs('ios');
      addTearDown(() => caps = was);
      await boot(tester);
      for (final w in [1194.0, 1024.0, 834.0, 744.0, 600.0, 507.0]) {
        await at(tester, w);
        await tester.pump();
        expect(tester.takeException(), isNull, reason: '$w');
        expect(find.byKey(const Key('fullscreen-button')), findsOneWidget, reason: '$w');
        expect(find.byKey(const Key('session-block')), findsOneWidget, reason: '$w');
        expect(find.byType(NeedsYouAnchor), findsOneWidget, reason: '$w');
        expect(find.byKey(const Key('traffic')), findsOneWidget, reason: '$w');
        final bar = find.byType(TopBar);
        for (final f in [
          find.descendant(of: bar, matching: find.byType(IconButton)),
          find.descendant(of: bar, matching: find.byType(InkWell)),
        ]) {
          for (final e in f.evaluate()) {
            final size = tester.getSize(find.byWidget(e.widget));
            expect(size.width, greaterThanOrEqualTo(48), reason: '$w ${e.widget}');
            expect(size.height, greaterThanOrEqualTo(48), reason: '$w ${e.widget}');
          }
        }
      }
      await at(tester, 300);
      await tester.pump();
      expect(tester.takeException(), isNull, reason: '300');
      expect(find.byKey(const Key('traffic')), findsOneWidget, reason: '300');
    });

    testWidgets('no fullscreen control (onToggleFullscreen null): no fullscreen button, the bar still fits',
        (tester) async {
      await boot(tester);
      for (final w in [1194.0, 507.0, 300.0]) {
        await tester.pumpWidget(wrap(Align(
          alignment: Alignment.topLeft,
          child: SizedBox(width: w, child: TopBar(state: es, fullscreen: false, onToggleFullscreen: null)),
        )));
        await tester.pump();
        expect(tester.takeException(), isNull, reason: '$w');
        expect(find.byKey(const Key('fullscreen-button')), findsNothing, reason: '$w');
        expect(find.byKey(const Key('traffic')), findsOneWidget, reason: '$w');
      }
    });
  });
}
