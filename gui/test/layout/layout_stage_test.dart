import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/input_dock.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/layout/layout_stage.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/backdrop.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import '../ui/helpers.dart';

void main() {
  late Directory tmp;
  late FakeTransport t;
  late HubClient hub;
  late DataDir data;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('layout_stage_test');
    data = DataDir(tmp.path);
    t = FakeTransport();
    hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await flush();
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  /// A widget test that lets the layout's saves (a second's wait) run before it ends.
  void testStage(String name, Future<void> Function(WidgetTester tester) body) => testWidgets(name, (tester) async {
        await body(tester);
        await tester.pump(const Duration(seconds: 2));
      });

  Finder inCell(int n, Finder f) => find.descendant(of: find.byKey(Key('cell-$n')), matching: f);

  /// A hub-only state (no embedding) with 111/a..111/d open, in a 田字 layout: cell k holds the k-th, focus on 1.
  Future<MainState> quad(WidgetTester tester, {List<String> apps = const ['a', 'b', 'c', 'd']}) async {
    final s = MainState(hub: hub, data: data, prefs: UiPrefs());
    addTearDown(s.dispose);
    await tester.runAsync(() async {
      for (var i = 0; i < apps.length; i++) {
        t.emit({'event': 'opened', 'sid': i + 1, 'id': '111', 'app': apps[i], 'path': 'lan'});
      }
      await flush();
    });
    s.select('111/${apps.first}');
    s.newLayout(LayoutPreset.quad);
    for (var i = 1; i < apps.length; i++) {
      s.placeInCell(i + 1, '111/${apps[i]}');
    }
    s.focusCellN(1);
    return s;
  }

  /// An embedding state with [apps] open on 111 as live pictures, sids 1.., each one window of [rect].
  Future<(MainState, FakeSessionPort)> pictures(WidgetTester tester, List<String> apps,
      {Rect rect = const Rect.fromLTWH(0, 0, 2000, 1528)}) async {
    final port = FakeSessionPort();
    final s = MainState(hub: hub, data: data, prefs: UiPrefs(), port: port);
    addTearDown(s.dispose);
    var sid = 0;
    await tester.runAsync(() async {
      t.onSend = (m) {
        if (m['cmd'] == 'open') {
          t.emit({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'port': 5001, 'token': 'tk', 'req': m['req']});
        }
      };
      for (final a in apps) {
        s.openOrSwitch('111', a, a);
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      }
    });
    for (var i = 0; i < apps.length; i++) {
      port.emit(ReadyEvent(i + 1, apps[i]));
      port.emit(WindowsEvent(i + 1, [
        RemoteWindow(
          id: 5 + i, parent: 0, kind: WindowKind.normal, title: 'w${5 + i}', rect: rect, titleBar: 28,
          resizable: true, focused: true, texture: 42 + i, visible: const Rect.fromLTWH(0, 0, 1, 1),
        ),
      ]));
    }
    return (s, port);
  }

  Future<void> show(WidgetTester tester, MainState s,
      {Size size = const Size(800, 600), void Function(int n)? onReopen}) async {
    await tester.pumpWidget(wrap(SizedBox(
      width: size.width,
      height: size.height,
      child: Backdrop(theme: RappTheme.matrix, child: LayoutStage(s, onReopen: onReopen)),
    )));
    await tester.pump();
  }

  testStage('quad paints four cells with numbers 1..4', (tester) async {
    final s = await quad(tester);
    await show(tester, s);
    for (var n = 1; n <= 4; n++) {
      expect(find.byKey(Key('cell-$n')), findsOneWidget);
      expect(inCell(n, find.text('$n')), findsOneWidget);
    }
    // Each cell is titled after its session.
    expect(find.descendant(of: inCell(2, find.byKey(const Key('cell-title'))), matching: find.text(s.entryFor('111/b')!.title)),
        findsOneWidget);
    // The cells sit in a 2×2 grid.
    final one = tester.getRect(find.byKey(const Key('cell-1')));
    final four = tester.getRect(find.byKey(const Key('cell-4')));
    expect(four.left, greaterThan(one.right));
    expect(four.top, greaterThan(one.bottom));
  });

  testStage('focus cell has the accent border, others are dimmed', (tester) async {
    final s = await quad(tester);
    await show(tester, s);
    final accent = RappTokens.of(tester.element(find.byKey(const Key('cell-1')))).accent;
    BoxDecoration frame(int n) => tester.widget<DecoratedBox>(find.byKey(Key('cell-$n'))).decoration as BoxDecoration;
    expect(frame(1).border, Border.all(color: accent, width: 2));
    expect(frame(2).border, isNull);
    final number = tester.widget<Text>(inCell(1, find.text('1')));
    expect(number.style?.color, accent);
    expect(number.style?.fontWeight, FontWeight.w700);
    expect(find.byKey(const Key('cell-dim-1')), findsNothing);
    for (final n in [2, 3, 4]) {
      final dim = tester.widget<ColoredBox>(find.descendant(of: find.byKey(Key('cell-dim-$n')), matching: find.byType(ColoredBox)));
      expect(dim.color, Colors.black.withValues(alpha: .25));
    }
  });

  testStage('needs-you lamp shows on a dimmed cell', (tester) async {
    final s = await quad(tester, apps: const ['a', 'term:pty:b']);
    await tester.runAsync(() async {
      t.emit({
        'event': 'terms',
        'id': '111',
        'terms': [
          {
            'id': 'term:pty:b',
            'name': 'zsh',
            'title': '~/git/rapp',
            'command': 'claude',
            'activity': 1,
            'dead': false,
            'ps': {'state': 'blocked', 'kind': 'permission', 'msg': 'approve Bash: ls', 'seq': 2},
          },
        ],
        'hosts': [],
      });
      await flush();
    });
    await show(tester, s);
    expect(find.byKey(const Key('cell-dim-2')), findsOneWidget);
    final lamp = tester.widget<StatusLamp>(inCell(2, find.byType(StatusLamp)));
    expect(lamp.kind, Lamp.waiting);
    // The lamp stands in the title strip, over no dimming.
    expect(find.descendant(of: find.byKey(const Key('cell-dim-2')), matching: find.byType(StatusLamp)), findsNothing);
  });

  testStage('tap on a dimmed cell focuses it', (tester) async {
    final s = await quad(tester);
    await show(tester, s);
    await tester.tap(find.byKey(const Key('cell-3')));
    await tester.pump();
    expect(s.focusCell, 3);
    expect(s.currentKey, '111/c');
    expect(find.byKey(const Key('cell-dim-3')), findsNothing);
    expect(find.byKey(const Key('cell-dim-1')), findsOneWidget);
  });

  testStage('small scale shows the 缩小了 badge', (tester) async {
    // A big window: 2000×1500 of content into a cell about 400×270.
    final (s, port) = await pictures(tester, ['Safari']);
    s.newLayout(LayoutPreset.quad);
    s.placeInCell(2, '111/Safari');
    s.focusCellN(1);
    await show(tester, s);
    // The focus cell is empty; cell 2 shows the picture shrunk.
    expect(inCell(1, find.text('缩小了 · 点一下看清')), findsNothing);
    expect(inCell(2, find.text('缩小了 · 点一下看清')), findsOneWidget);
    await tester.tap(inCell(2, find.text('缩小了 · 点一下看清')));
    await tester.pump();
    expect(s.focusCell, 2);
    expect(s.layoutZoom, isTrue);
    expect(port.calls.where((c) => c.$1 == 'mouse'), isEmpty);
    await tester.pump(const Duration(seconds: 1));
  });

  testStage('a picture drawn at about 0.8 has no badge', (tester) async {
    // 480×330 of content into a cell about 398×274: about 0.83.
    final (s, _) = await pictures(tester, ['Safari'], rect: const Rect.fromLTWH(0, 0, 480, 358));
    s.newLayout(LayoutPreset.quad);
    s.placeInCell(2, '111/Safari');
    s.focusCellN(1);
    await show(tester, s);
    expect(find.byKey(const Key('cell-2')), findsOneWidget);
    expect(find.text('缩小了 · 点一下看清'), findsNothing);
  });

  testStage('the input dock stands over the layout for the focus cell, and follows the focus', (tester) async {
    final (s, _) = await pictures(tester, ['Safari', 'Notes']);
    s.select('111/Safari');
    s.newLayout(LayoutPreset.leftRight);
    s.placeInCell(2, '111/Notes');
    s.focusCellN(1);
    await show(tester, s);
    expect(s.currentKey, '111/Safari');
    expect(tester.widget<InputDock>(find.byType(InputDock)).session.sid, 1);
    // Over the stage, not inside a cell: it never changes a cell's size.
    expect(inCell(1, find.byType(InputDock)), findsNothing);
    // The layer over the whole stage lets a press through to the other cell, which wakes it.
    await tester.tap(find.byKey(const Key('cell-2')));
    await tester.pump();
    expect(s.focusCell, 2);
    expect(s.currentKey, '111/Notes');
    expect(find.byType(InputDock), findsOneWidget);
    expect(tester.widget<InputDock>(find.byType(InputDock)).session.sid, 2);
  });

  testStage('offline device cell shows 离线 · <name>', (tester) async {
    final s = await quad(tester, apps: const ['a', 'b']);
    await tester.runAsync(() async {
      t.emit({'event': 'closed', 'sid': 2});
      await flush();
    });
    s.probes['111'] = DeviceProbe(Lamp.offline, '离线');
    await show(tester, s);
    expect(inCell(2, find.text('离线 · mini')), findsOneWidget);
    expect(inCell(2, find.text('打开左侧面板，选一个会话或到设备里打开 app')), findsNothing);
  });

  testStage('double tap on a title zooms the cell, and again zooms back out', (tester) async {
    final s = await quad(tester);
    await show(tester, s);
    Future<void> doubleTap(int n) async {
      final title = inCell(n, find.byKey(const Key('cell-title')));
      await tester.tap(title);
      await tester.pump(const Duration(milliseconds: 50));
      await tester.tap(title);
      await tester.pump(const Duration(milliseconds: 400));
    }

    await doubleTap(3);
    expect(s.focusCell, 3);
    expect(s.layoutZoom, isTrue);
    expect(find.byKey(const Key('cell-1')), findsNothing);
    expect(tester.getSize(find.byKey(const Key('cell-3'))), const Size(800, 600));
    await doubleTap(3);
    expect(s.layoutZoom, isFalse);
    expect(find.byKey(const Key('cell-1')), findsOneWidget);
    expect(s.focusCell, 3);
  });

  testStage('a single press on a title focuses the cell at once', (tester) async {
    final s = await quad(tester);
    await show(tester, s);
    final g = await tester.startGesture(tester.getCenter(inCell(2, find.byKey(const Key('cell-title')))));
    await tester.pump();
    expect(s.focusCell, 2);
    await g.up();
    await tester.pump(const Duration(milliseconds: 400));
    expect(s.layoutZoom, isFalse);
  });

  testStage('empty cell shows 放一个会话', (tester) async {
    final s = await quad(tester, apps: const ['a', 'b']);
    await show(tester, s);
    expect(inCell(3, find.text('放一个会话')), findsOneWidget);
    expect(inCell(3, find.text('＋')), findsOneWidget);
    expect(inCell(2, find.text('放一个会话')), findsNothing);
    // The picker lists the open sessions; picking one puts it in the cell.
    await tester.tap(inCell(3, find.text('放一个会话')));
    await tester.pumpAndSettle();
    expect(find.text('放进第 3 格'), findsOneWidget);
    await tester.tap(find.byKey(const Key('pick-111/b')));
    await tester.pumpAndSettle();
    expect(cellOf(s.loadedLayout!, 3)?.ref?.key, '111/b');
    expect(cellOf(s.loadedLayout!, 2)?.ref, isNull);
    expect(inCell(2, find.text('放一个会话')), findsOneWidget);
  });

  testStage('narrow stage paints only the focus cell', (tester) async {
    final s = await quad(tester);
    s.focusCellN(2);
    await show(tester, s, size: const Size(500, 600));
    expect(find.byKey(const Key('cell-2')), findsOneWidget);
    for (final n in [1, 3, 4]) {
      expect(find.byKey(Key('cell-$n')), findsNothing);
    }
    expect(inCell(2, find.text('2')), findsOneWidget);
    expect(tester.getSize(find.byKey(const Key('cell-2'))), const Size(500, 600));
    expect(find.byKey(const Key('cell-dim-2')), findsNothing);
  });

  testStage('zoom paints only the focus cell', (tester) async {
    final s = await quad(tester);
    s.focusCellN(4);
    s.toggleLayoutZoom();
    await show(tester, s);
    expect(find.byKey(const Key('cell-4')), findsOneWidget);
    for (final n in [1, 2, 3]) {
      expect(find.byKey(Key('cell-$n')), findsNothing);
    }
    expect(tester.getSize(find.byKey(const Key('cell-4'))), const Size(800, 600));
    s.toggleLayoutZoom();
    await tester.pump();
    expect(find.byKey(const Key('cell-1')), findsOneWidget);
  });

  testStage('an ended terminal shows 已结束 · 重开, and ⋯ 清空这格 empties the cell', (tester) async {
    final s = await quad(tester, apps: const ['a', 'term:pty:b']);
    await tester.runAsync(() async {
      t.emit({'event': 'closed', 'sid': 2});
      // The device's list has it no more.
      t.emit({'event': 'terms', 'id': '111', 'terms': [], 'hosts': []});
      await flush();
    });
    await show(tester, s);
    expect(inCell(2, find.text('已结束 · ')), findsOneWidget);
    expect(inCell(2, find.text('重开')), findsOneWidget);
    // Without onReopen the button is there, disabled.
    await tester.tap(inCell(2, find.text('重开')));
    await tester.pump();
    expect(cellOf(s.loadedLayout!, 2)?.ref?.key, '111/term:pty:b');
    await tester.tap(inCell(2, find.byKey(const Key('cell-more'))));
    await tester.pumpAndSettle();
    await tester.tap(find.text('清空这格'));
    await tester.pumpAndSettle();
    expect(cellOf(s.loadedLayout!, 2)?.ref, isNull);
    expect(inCell(2, find.text('放一个会话')), findsOneWidget);
  });

  testStage('first press on an unfocused ended cell only focuses it', (tester) async {
    final s = await quad(tester, apps: const ['a', 'term:pty:b']);
    await tester.runAsync(() async {
      t.emit({'event': 'closed', 'sid': 2});
      t.emit({'event': 'terms', 'id': '111', 'terms': [], 'hosts': []});
      await flush();
    });
    final reopened = <int>[];
    await show(tester, s, onReopen: reopened.add);
    expect(s.focusCell, 1);
    await tester.tap(inCell(2, find.text('重开')));
    await tester.pump();
    expect(s.focusCell, 2);
    expect(reopened, isEmpty);
    await tester.tap(inCell(2, find.text('重开')));
    await tester.pump();
    expect(reopened, [2]);
  });

  testStage('a tiny stage lays out without asserting', (tester) async {
    final s = await quad(tester);
    await show(tester, s, size: const Size(2, 2));
    expect(tester.takeException(), isNull);
  });

  testStage('zoom shows the mini-map; needs-you lights its number', (tester) async {
    final s = await quad(tester, apps: const ['a', 'term:pty:b', 'c']);
    await show(tester, s);
    expect(find.byKey(const Key('zoom-map')), findsNothing);
    await tester.runAsync(() async {
      t.emit({
        'event': 'terms',
        'id': '111',
        'terms': [
          {
            'id': 'term:pty:b',
            'name': 'zsh',
            'command': 'claude',
            'activity': 1,
            'dead': false,
            'ps': {'state': 'blocked', 'kind': 'permission', 'msg': 'approve Bash: ls', 'seq': 2},
          },
        ],
        'hosts': [],
      });
      await flush();
    });
    s.toggleLayoutZoom();
    await tester.pump();
    final map = find.byKey(const Key('zoom-map'));
    expect(map, findsOneWidget);
    Finder number(int n) => find.descendant(of: map, matching: find.byKey(Key('zoom-map-$n')));
    // The 田字 layout's four cells, drawn where they are: 4 right of and below 1.
    for (var n = 1; n <= 4; n++) {
      expect(number(n), findsOneWidget);
    }
    final one = tester.getRect(find.ancestor(of: number(1), matching: find.byKey(const Key('zoom-map-cell-1'))));
    final four = tester.getRect(find.ancestor(of: number(4), matching: find.byKey(const Key('zoom-map-cell-4'))));
    expect(four.left, greaterThan(one.right - 1));
    expect(four.top, greaterThan(one.bottom - 1));
    // The map is small: far under the stage.
    expect(tester.getSize(map).width, lessThan(120));
    final t0 = RappTokens.of(tester.element(map));
    Color? colorOf(int n) => tester.widget<Text>(number(n)).style?.color;
    expect(colorOf(2), t0.accent);
    expect(colorOf(3), isNot(t0.accent));
    expect(colorOf(4), isNot(t0.accent));
  });

  testStage('a left/right layout draws its own two cells on the mini-map', (tester) async {
    final s = MainState(hub: hub, data: data, prefs: UiPrefs());
    addTearDown(s.dispose);
    await tester.runAsync(() async {
      t.emit({'event': 'opened', 'sid': 1, 'id': '111', 'app': 'a', 'path': 'lan'});
      await flush();
    });
    s.select('111/a');
    s.newLayout(LayoutPreset.leftRight);
    s.toggleLayoutZoom();
    await show(tester, s);
    final map = find.byKey(const Key('zoom-map'));
    expect(find.descendant(of: map, matching: find.byKey(const Key('zoom-map-1'))), findsOneWidget);
    expect(find.descendant(of: map, matching: find.byKey(const Key('zoom-map-2'))), findsOneWidget);
    expect(find.descendant(of: map, matching: find.byKey(const Key('zoom-map-3'))), findsNothing);
    final one = tester.getRect(find.byKey(const Key('zoom-map-cell-1')));
    final two = tester.getRect(find.byKey(const Key('zoom-map-cell-2')));
    expect(two.left, greaterThan(one.right - 1));
    expect(two.height, one.height);
  });

  testStage('tap on the mini-map returns to the grid', (tester) async {
    final s = await quad(tester);
    s.focusCellN(3);
    s.toggleLayoutZoom();
    await show(tester, s);
    await tester.tap(find.byKey(const Key('zoom-map')));
    await tester.pump();
    expect(s.layoutZoom, isFalse);
    expect(s.focusCell, 3);
    expect(find.byKey(const Key('zoom-map')), findsNothing);
    for (var n = 1; n <= 4; n++) {
      expect(find.byKey(Key('cell-$n')), findsOneWidget);
    }
  });

  // SF-261211-04: the line that says who is on the screen stood over the top of the grid, on the cells' title strips.
  testStage('screen line above the grid: every title strip whole and pressable', (tester) async {
    final (s, _) = await pictures(tester, ['desktop:', 'b']);
    s.probes['111'] = DeviceProbe(Lamp.idle, '',
        apps: AppList('111', 'lan', const [HubApp('desktop:', '桌面')], os: 'macos', capabilities: {'follows_screen': true}));
    await tester.runAsync(() async {
      t.emit({'event': 'screen', 'id': '111', 'screen': {'who': 'loginwindow', 'own': false, 'installed': true}});
      await flush();
    });
    s.select('111/desktop:');
    s.newLayout(LayoutPreset.leftRight);
    s.placeInCell(2, '111/b');
    s.focusCellN(1);
    await show(tester, s);
    await tester.pump(MainState.screenWait + const Duration(seconds: 1));
    expect(find.text('屏幕：登录窗口'), findsOneWidget);
    final line = tester.getRect(find.byKey(const Key('screen-line')));
    expect(line.top, 0);
    for (final n in [1, 2]) {
      final cell = tester.getRect(find.byKey(Key('cell-$n')));
      expect(cell.top, greaterThanOrEqualTo(line.bottom), reason: 'cell $n starts under the line');
      expect(cell.overlaps(line), isFalse);
      expect(inCell(n, find.byKey(const Key('cell-more'))).hitTestable(), findsOneWidget);
      expect(inCell(n, find.byKey(const Key('cell-title'))).hitTestable(), findsOneWidget);
    }
    expect(tester.getRect(find.byKey(const Key('cell-1'))).bottom, 600);
    expect(find.byKey(const Key('screen-line-action')).hitTestable(), findsOneWidget);
  });

  testStage('no screen line: the grid has the whole stage, as before', (tester) async {
    final s = await quad(tester);
    await show(tester, s);
    expect(find.byKey(const Key('screen-line')), findsNothing);
    expect(tester.getRect(find.byKey(const Key('cell-1'))).top, 0);
    expect(tester.getRect(find.byKey(const Key('cell-4'))).bottom, 600);
  });
}
