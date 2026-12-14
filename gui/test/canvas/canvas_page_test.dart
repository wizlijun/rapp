// The canvas page (canvas spec §9, §10, §10.1; plan C C2, C15–C17, C20): its bar, the strip, the canvas or why there is
// none, and where a tap goes.
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_empty.dart' show ctxHereWord;
import 'package:rapp/canvas/canvas_link.dart';
import 'package:rapp/canvas/canvas_page.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/canvas/live.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/tokens.dart' show RappTheme, tokensFor;
import 'package:rapp/ui/workspace_store.dart' show Project;
import 'package:rapp/view/web_page.dart' show systemBrowser;

import '../ui/helpers.dart';
import 'fake_canvas.dart';
import 'page_rig.dart';

void main() {
  final entered = <(String, String, String)>[];
  setUp(entered.clear);

  Future<void> pumpPage(WidgetTester t, PageRig r, {CanvasHost host = CanvasHost.browser}) async {
    await t.binding.setSurfaceSize(const Size(1200, 900));
    addTearDown(() => t.binding.setSurfaceSize(null));
    await t.pumpWidget(wrap(SizedBox(
      width: 1200,
      height: 900,
      child: CanvasPage(
        state: r.state,
        controller: r.controller,
        host: host,
        onEnter: (context, device, term, name) => entered.add((device, term, name)),
        onBack: () {},
      ),
    )));
    await t.pump();
  }

  /// The shell says [e]; the page hears it after the frame it came in.
  Future<void> say(WidgetTester t, PageRig r, CanvasEvent e) async {
    r.pane.emit(e);
    await t.pump();
    await t.pump();
  }

  testWidgets('missing WebView2 says what to get', (t) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.windows;
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    final opened = <String>[];
    final savedBrowser = systemBrowser;
    systemBrowser = (url) async => opened.add(url);
    addTearDown(() => systemBrowser = savedBrowser);
    final r = PageRig();
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    await say(t, r, const CanvasFailed(why: 'runtime'));
    expect(find.text('这台电脑缺少 WebView2'), findsOneWidget);
    expect(find.text('画布要用微软的 WebView2 来显示。Windows 11 自带，有的 Windows 10 没有。'), findsOneWidget);
    expect(find.text('装好以后，关掉画布再开一次。'), findsOneWidget);
    expect(find.text('画布页出错了，关掉再开一次'), findsNothing);
    expect(find.byKey(const Key('fake-pane')), findsNothing);
    await t.tap(find.byKey(const Key('canvas-get-runtime')));
    await t.pump();
    expect(opened, ['https://developer.microsoft.com/microsoft-edge/webview2/']);
    debugDefaultTargetPlatformOverride = null;
    await r.down(t);
  });

  testWidgets('missing WebKitGTK gives the pacman command', (t) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    final r = PageRig();
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    await say(t, r, const CanvasFailed(why: 'runtime'));
    expect(find.text('这台电脑缺少 WebKitGTK'), findsOneWidget);
    expect(find.text('画布要用 WebKitGTK 来显示。在终端运行：'), findsOneWidget);
    expect(find.text('sudo pacman -S --needed webkit2gtk-4.1'), findsOneWidget);
    expect(find.text('装好以后，关掉画布再开一次。'), findsOneWidget);
    await t.tap(find.byKey(const Key('canvas-copy-cmd')));
    await t.pump();
    expect(r.copied, ['sudo pacman -S --needed webkit2gtk-4.1']);
    expect(r.said.last, '已复制');
    debugDefaultTargetPlatformOverride = null;
    await r.down(t);
  });

  testWidgets('a missing web view said before the page is up still shows', (t) async {
    // Windows and Linux say it right after the pane is made, before the page listens.
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    final r = PageRig();
    await r.open(t);
    r.pane.emit(const CanvasFailed(why: 'runtime'));
    await pumpPage(t, r, host: CanvasHost.embedded);
    expect(find.text('这台电脑缺少 WebKitGTK'), findsOneWidget);
    expect(find.byKey(const Key('fake-pane')), findsNothing);
    debugDefaultTargetPlatformOverride = null;
    await r.down(t);
  });

  testWidgets('a crash without why still says to reopen', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    await say(t, r, const CanvasFailed());
    expect(find.text('画布页出错了，关掉再开一次'), findsOneWidget);
    expect(find.textContaining('这台电脑缺少'), findsNothing);
    await r.down(t);
  });

  testWidgets('empty state on a computer names the command and copies it', (t) async {
    final r = PageRig(canvases: const []);
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    expect(find.byKey(const Key('fake-pane')), findsNothing);
    expect(find.text('rapp 还没有画布'), findsOneWidget);
    expect(find.text('在 rapp 的仓库里打开终端，运行：'), findsOneWidget);
    expect(find.text('rapp canvas new canvas/进度.canvas'), findsOneWidget);
    expect(find.text('建好以后，这里会自动显示。'), findsOneWidget);
    await t.tap(find.byKey(const Key('canvas-copy-cmd')));
    await t.pump();
    expect(r.copied, ['rapp canvas new canvas/进度.canvas']);
    expect(r.said.last, '已复制');
    expect(find.textContaining('跟 Host 说'), findsNothing);
    await r.down(t);
  });

  testWidgets('empty state with no canvas directory names canvas/', (t) async {
    final r = PageRig(canvases: const [], canvasDir: null);
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    expect(find.text('rapp canvas new canvas/进度.canvas'), findsOneWidget);
    await r.down(t);
  });

  testWidgets('empty state on a phone says to do it on a computer', (t) async {
    final r = PageRig(canvases: const []);
    await r.open(t, drag: false, touch: true);
    await pumpPage(t, r);
    expect(find.text('手机上建不了。在一台有 rapp 仓库的电脑上，进到仓库里运行：'), findsOneWidget);
    await r.down(t);
  });

  testWidgets('empty state on a tablet says it as on a phone', (t) async {
    final r = PageRig(canvases: const []);
    await r.open(t, drag: true, touch: true);
    await pumpPage(t, r);
    expect(find.text('手机上建不了。在一台有 rapp 仓库的电脑上，进到仓库里运行：'), findsOneWidget);
    expect(find.text('在 rapp 的仓库里打开终端，运行：'), findsNothing);
    expect(find.textContaining('跟 Host 说'), findsNothing);
    await r.down(t);
  });

  testWidgets('no repo says rapp ctx here', (t) async {
    final r = PageRig(repo: false);
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    expect(find.text('找不到 rapp 的仓库'), findsOneWidget);
    expect(find.text('rapp ctx here rapp'), findsOneWidget);
    expect(find.text('运行以后，这里会自动显示。'), findsOneWidget);
    await t.tap(find.byKey(const Key('canvas-copy-cmd')));
    await t.pump();
    expect(r.copied, ['rapp ctx here rapp']);
    await r.down(t);
  });

  testWidgets('no repo gives the id when the name would not paste', (t) async {
    final r = PageRig(repo: false, projects: [Project('p', 'my app')]);
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    expect(find.text('找不到 my app 的仓库'), findsOneWidget);
    expect(find.text('rapp ctx here p'), findsOneWidget);
    await r.down(t);
  });

  test('ctxHereWord follows the CLI: a plain, unshared name, else the id', () {
    final all = [
      Project('a', 'rapp'),
      Project('b', '画布-2.x'),
      Project('c', 'my app'),
      Project('d', 'dup'),
      Project('e', 'dup'),
      Project('f', '-x'),
      Project('g', ''),
      Project('h', r'a$b'),
    ];
    expect(ctxHereWord('a', all), 'rapp');
    expect(ctxHereWord('b', all), '画布-2.x');
    expect(ctxHereWord('c', all), 'c');
    expect(ctxHereWord('d', all), 'd');
    expect(ctxHereWord('f', all), 'f');
    expect(ctxHereWord('g', all), 'g');
    expect(ctxHereWord('h', all), 'h');
    expect(ctxHereWord('z', all), 'z');
  });

  // ---- the examples (SF-261214-05) ----

  List<String> exampleRows() => [
        for (final id in ['board', 'devices', 'week'])
          if (find.byKey(Key('canvas-example-$id')).evaluate().isNotEmpty) id,
      ];

  List<String> labelsOf(Map<String, Object?> scene) => [
        for (final n in scene['nodes'] as List)
          if ((n as Map)['type'] == 'group') '${n['label'] ?? ''}',
      ];

  testWidgets('no canvas: three examples marked 示例, one opens, a deleted one does not come back', (t) async {
    final r = PageRig(canvases: const []);
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    // Still the way to make a real one, and the examples under it.
    expect(find.text('rapp canvas new canvas/进度.canvas'), findsOneWidget);
    expect(exampleRows(), ['board', 'devices', 'week']);
    for (final name in ['项目看板', '设备和终端', '本周计划']) {
      expect(find.text(name), findsOneWidget);
    }
    expect(find.descendant(of: find.byKey(const Key('canvas-examples')), matching: find.text('示例')), findsNWidgets(3));
    expect(find.byKey(const Key('fake-pane')), findsNothing);
    // Open one: the page draws it, its containers say 示例 and do not move.
    final before = r.pane.sets.length;
    await t.tap(find.byKey(const Key('canvas-example-board')));
    await t.pump();
    await t.pump();
    expect(find.byKey(const Key('fake-pane')), findsOneWidget);
    expect(find.text('项目看板（示例）'), findsOneWidget);
    expect(find.byKey(const Key('canvas-example-strip')), findsOneWidget);
    expect(find.text('示例：不是 rapp 的数据，只在这台设备上'), findsOneWidget);
    expect(r.pane.sets.length, before + 1);
    final shown = r.pane.sets.last;
    expect(labelsOf(shown.scene), ['示例 · 项目看板']);
    expect(shown.opts.drag, isFalse);
    final cards = [
      for (final n in shown.scene['nodes'] as List)
        if (((n as Map)['rapp'] as Map?)?['role'] == 'card') ((n['rapp'] as Map)['data'] as Map)['title'],
    ];
    expect(cards, hasLength(7));
    final lanes = [
      for (final n in shown.scene['nodes'] as List)
        if (((n as Map)['rapp'] as Map?)?['role'] == 'lane') ((n['rapp'] as Map)['data'] as Map)['label'],
    ];
    expect(lanes, ['待办', '在做', '做完']);
    // A tap on an example's card goes nowhere; a drag writes nothing.
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=board%2Fr%2Ftodo-0'));
    r.pane.emit(const CanvasDoUrl('rapp-do:place?node=board&x=10&y=10&width=700&height=300'));
    await t.pump();
    await t.pump();
    expect(find.byKey(const Key('canvas-report')), findsNothing);
    expect(r.link.of('place'), isEmpty);
    // The other two open too.
    await t.tap(find.byKey(const Key('canvas-example-back')));
    await t.pump();
    for (final (id, label) in [('devices', '示例 · 设备和终端'), ('week', '示例 · 本周计划')]) {
      await t.tap(find.byKey(Key('canvas-example-$id')));
      await t.pump();
      await t.pump();
      expect(labelsOf(r.pane.sets.last.scene), [label]);
      await t.tap(find.byKey(const Key('canvas-example-back')));
      await t.pump();
    }
    // Back to the list, then delete one: gone, and remembered on this device.
    expect(find.byKey(const Key('fake-pane')), findsNothing);
    await t.tap(find.byKey(const Key('canvas-example-del-board')));
    await t.pump();
    expect(exampleRows(), ['devices', 'week']);
    final dir = r.dir;
    await r.down(t, keep: true);
    // Opened again (a new run reads the cache from disk): still gone.
    final again = PageRig(canvases: const [], dir: dir);
    await again.open(t);
    await pumpPage(t, again, host: CanvasHost.embedded);
    expect(exampleRows(), ['devices', 'week']);
    expect(again.controller.examples.map((e) => e.id), ['devices', 'week']);
    // All deleted: only the way to make one is left.
    await t.tap(find.byKey(const Key('canvas-example-del-devices')));
    await t.pump();
    await t.tap(find.byKey(const Key('canvas-example-del-week')));
    await t.pump();
    expect(find.byKey(const Key('canvas-examples')), findsNothing);
    expect(find.text('rapp canvas new canvas/进度.canvas'), findsOneWidget);
    await again.down(t);
  });

  testWidgets('no repo found offers the examples too, on a phone as well', (t) async {
    final r = PageRig(repo: false);
    await r.open(t, drag: false, touch: true);
    await pumpPage(t, r);
    expect(find.textContaining('rapp ctx here'), findsOneWidget);
    expect(exampleRows(), ['board', 'devices', 'week']);
    await t.tap(find.byKey(const Key('canvas-example-week')));
    await t.pump();
    await t.pump();
    expect(find.byKey(const Key('fake-pane')), findsOneWidget);
    expect(labelsOf(r.pane.sets.last.scene), ['示例 · 本周计划']);
    await r.down(t);
  });

  testWidgets('a project with a canvas gets no examples and its canvas is left as it is', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    expect(find.byKey(const Key('fake-pane')), findsOneWidget);
    expect(find.byKey(const Key('canvas-examples')), findsNothing);
    expect(r.controller.examples, isEmpty);
    final sets = r.pane.sets.length;
    final scene = r.pane.sets.last.scene;
    expect(labelsOf(scene).where((l) => l.contains('示例')), isEmpty);
    // Asking for one anyway does nothing.
    r.controller.openExample('board');
    await t.pump();
    expect(r.controller.example, isNull);
    expect(r.pane.sets.length, sets);
    expect(r.pane.sets.last.scene, same(scene));
    // Nothing written: no place, no hidden examples kept.
    expect(r.link.of('place'), isEmpty);
    expect(r.index.cache('p').hiddenExamples, isEmpty);
    expect(r.index.cache('p').files.keys, contains(progressFile));
    await r.down(t);
  });

  testWidgets('a canvas made while an example is open replaces it', (t) async {
    final r = PageRig(canvases: const []);
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    await t.tap(find.byKey(const Key('canvas-example-board')));
    await t.pump();
    expect(r.controller.example, 'board');
    r.link.lists['d1'] = const ListReply('canvas/', [progressFile]);
    r.link.canvases[progressFile] = (digest: 'v1', bundle: bundleOf(progressFile));
    // Found on the next look for the repo.
    await t.pump(const Duration(seconds: 16));
    await r.settle(t);
    expect(r.controller.example, isNull);
    expect(find.byKey(const Key('canvas-example-strip')), findsNothing);
    expect(labelsOf(r.pane.sets.last.scene).where((l) => l.contains('示例')), isEmpty);
    await r.down(t);
  });

  testWidgets('the repo device away with nothing kept', (t) async {
    final r = PageRig();
    r.link.up.clear();
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    expect(find.text('有仓库的设备不在线'), findsOneWidget);
    expect(find.text('画布的文件在它上面。它上线以后，这里会自动显示。'), findsOneWidget);
    await r.down(t);
  });

  testWidgets('a ready canvas shows the pane and fits on 适合窗口', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpPage(t, r);
    expect(find.byKey(const Key('fake-pane')), findsOneWidget);
    expect(find.text('进度'), findsOneWidget);
    await t.tap(find.byKey(const Key('doc-fit')));
    await t.pump();
    expect(r.pane.calls, contains('fit'));
    await r.down(t);
  });

  testWidgets('strip names the device; offline says the time', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpPage(t, r);
    final strip = find.byKey(const Key('canvas-strip'));
    expect(strip, findsOneWidget);
    final line = find.descendant(of: strip, matching: find.text('rapp 的画布 · 画面来自 mini-mac'));
    expect(line, findsOneWidget);
    final tokens = tokensFor(RappTheme.matrix);
    expect(t.widget<Text>(line).style?.color, tokens.muted);

    // mini-mac goes away: the kept picture stays, and the strip says since when.
    r.link.filesFail['d1'] = const CanvasFail('offline');
    await t.pump(const Duration(seconds: 4));
    await r.settle(t);
    final away = find.descendant(of: strip, matching: find.textContaining('mini-mac 不在线，这是 '));
    expect(away, findsOneWidget);
    expect(t.widget<Text>(away).data, matches(RegExp(r'^mini-mac 不在线，这是 \d\d:\d\d 的样子$')));
    expect(t.widget<Text>(away).style?.color, tokens.attention);
    expect(find.byKey(const Key('fake-pane')), findsOneWidget);
    await r.down(t);

    // The repo on this computer: nothing to say.
    final here = PageRig();
    here.link.localId = 'd1';
    await here.open(t);
    await pumpPage(t, here);
    expect(find.byKey(const Key('canvas-strip')), findsNothing);
    await here.down(t);
  });

  testWidgets('switcher lists canvases', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpPage(t, r);
    await t.tap(find.byKey(const Key('canvas-switch')));
    await t.pumpAndSettle();
    expect(find.byKey(const Key('canvas-pick-canvas/进度.canvas')), findsOneWidget);
    await t.tap(find.byKey(const Key('canvas-pick-canvas/发布.canvas')));
    await t.pumpAndSettle();
    expect(r.controller.file, releaseFile);
    await r.settle(t);
    expect(find.text('发布'), findsOneWidget);
    await r.down(t);

    final one = PageRig(canvases: const [progressFile]);
    await one.open(t);
    await pumpPage(t, one);
    expect(find.byKey(const Key('canvas-switch')), findsNothing);
    expect(find.text('进度'), findsOneWidget);
    await one.down(t);
  });

  testWidgets('Mac menu detaches then attaches', (t) async {
    final r = PageRig();
    r.pane.canDetach = true;
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    await t.tap(find.byKey(const Key('canvas-more')));
    await t.pumpAndSettle();
    expect(find.text('分离成独立窗口'), findsOneWidget);
    await t.tap(find.byKey(const Key('canvas-detach')));
    await t.pumpAndSettle();
    expect(r.pane.detachTitles, ['rapp · 进度']);

    await say(t, r, const CanvasDetached(true));
    expect(find.byKey(const Key('canvas-away')), findsOneWidget);
    expect(find.text('画布在独立窗口里'), findsOneWidget);
    expect(find.byKey(const Key('fake-pane')), findsNothing);
    await t.tap(find.byKey(const Key('canvas-more')));
    await t.pumpAndSettle();
    expect(find.text('放回主窗口'), findsWidgets);
    await t.tap(find.byKey(const Key('canvas-detach')));
    await t.pumpAndSettle();
    expect(r.pane.calls.where((c) => c == 'attach'), hasLength(1));

    await t.tap(find.byKey(const Key('canvas-raise')));
    await t.tap(find.byKey(const Key('canvas-attach')));
    await t.pump();
    expect(r.pane.calls, containsAllInOrder(['raise', 'attach']));
    expect(r.pane.calls.where((c) => c == 'attach'), hasLength(2));

    await say(t, r, const CanvasDetached(false));
    expect(find.byKey(const Key('fake-pane')), findsOneWidget);
    await r.down(t);
  });

  testWidgets('a page made again while the canvas is in its own window does not draw it twice', (t) async {
    final r = PageRig();
    r.pane.canDetach = true;
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    await say(t, r, const CanvasDetached(true));
    // The main area goes to the stage and comes back (C3).
    await t.pumpWidget(const SizedBox());
    await pumpPage(t, r, host: CanvasHost.embedded);
    expect(find.byKey(const Key('canvas-away')), findsOneWidget);
    expect(find.byKey(const Key('fake-pane')), findsNothing);

    await say(t, r, const CanvasDetached(false));
    await t.pumpWidget(const SizedBox());
    await pumpPage(t, r, host: CanvasHost.embedded);
    expect(find.byKey(const Key('fake-pane')), findsOneWidget);
    await r.down(t);
  });

  testWidgets('a canvas that cannot be shown says so', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpPage(t, r);
    await say(t, r, const CanvasFailed());
    expect(find.text('画布页出错了，关掉再开一次'), findsOneWidget);
    expect(find.byKey(const Key('fake-pane')), findsNothing);
    await r.down(t);
  });

  /// A card `c1/r/a` of the session `d1/term:pty:1`.
  void cardA(PageRig r) => r.records.add(recordOf('a', 1, session: 'd1/term:pty:1'));

  testWidgets('a history card opens the report and outlines the card', (t) async {
    final r = PageRig();
    cardA(r);
    await r.open(t, drag: false, touch: true);
    await pumpPage(t, r);
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=c1%2Fr%2Fa'));
    await t.pumpAndSettle();
    expect(r.pane.selects, ['c1/r/a']);
    expect(find.text('这件事的汇报'), findsOneWidget);
    expect(entered, isEmpty);
    await t.tap(find.byKey(const Key('canvas-report-close')));
    await t.pumpAndSettle();
    expect(find.text('这件事的汇报'), findsNothing);
    expect(r.pane.selects, ['c1/r/a', null]);
    await r.down(t);
  });

  testWidgets('on a computer the report is a column beside the canvas', (t) async {
    final r = PageRig();
    cardA(r);
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=c1%2Fr%2Fa'));
    await t.pumpAndSettle();
    expect(find.text('这件事的汇报'), findsOneWidget);
    expect(find.byKey(const Key('fake-pane')), findsOneWidget);
    final pane = t.getRect(find.byKey(const Key('fake-pane')));
    final report = t.getRect(find.byKey(const Key('canvas-report')));
    expect(report.width, 360);
    expect(pane.right, lessThanOrEqualTo(report.left));
    expect(r.pane.calls, isNot(contains('showMain')));
    await t.tap(find.byKey(const Key('canvas-report-close')));
    await t.pumpAndSettle();
    expect(find.byKey(const Key('canvas-report')), findsNothing);
    expect(r.pane.selects, ['c1/r/a', null]);

    // A report does not outlive its canvas: another one from ▾ closes it.
    await say(t, r, const CanvasDoUrl('rapp-do:open?node=c1%2Fr%2Fa'));
    await t.pumpAndSettle();
    expect(find.byKey(const Key('canvas-report')), findsOneWidget);
    await r.controller.switchTo(releaseFile);
    await t.pumpAndSettle();
    expect(find.byKey(const Key('canvas-report')), findsNothing);
    expect(r.pane.selects, ['c1/r/a', null, 'c1/r/a', null], reason: 'the page lets go of the card too');
    await r.down(t);
  });

  testWidgets('a report from the canvas\'s own window brings the main window up', (t) async {
    final r = PageRig();
    r.pane.canDetach = true;
    cardA(r);
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    await say(t, r, const CanvasDetached(true));
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=c1%2Fr%2Fa'));
    await t.pumpAndSettle();
    expect(r.pane.calls, contains('showMain'));
    expect(find.text('这件事的汇报'), findsOneWidget);
    await r.down(t);
  });

  testWidgets('a live card enters its terminal', (t) async {
    final r = PageRig();
    cardA(r);
    r.lives['d1/term:pty:1'] = const CanvasLive(state: 'working', name: 'canvas-derive', word: '在干活', device: 'mini-mac');
    await r.open(t);
    await pumpPage(t, r);
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=c1%2Fr%2Fa'));
    await t.pumpAndSettle();
    expect(entered, [('d1', 'term:pty:1', 'canvas-derive')]);
    expect(find.text('这件事的汇报'), findsNothing);
    expect(r.pane.selects, isEmpty);
    await r.down(t);
  });

  testWidgets('new colours go to the page', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpPage(t, r);
    expect(r.pane.themes, isEmpty);
    await t.pumpWidget(wrap(
      SizedBox(
        width: 1200,
        height: 900,
        child: CanvasPage(
          state: r.state,
          controller: r.controller,
          host: CanvasHost.browser,
          onEnter: (_, _, _, _) {},
        ),
      ),
      theme: RappTheme.paper,
    ));
    // The colours switch halfway through the theme's change.
    await t.pump(const Duration(milliseconds: 300));
    expect(r.pane.themes, hasLength(1));
    await r.down(t);
  });

  testWidgets('a new app theme re-themes the canvas in the rApp look', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpPage(t, r);
    r.state.prefs.theme = RappTheme.paper;
    await t.pumpWidget(wrap(
      SizedBox(
        width: 1200,
        height: 900,
        child: CanvasPage(state: r.state, controller: r.controller, host: CanvasHost.browser, onEnter: (_, _, _, _) {}),
      ),
      theme: RappTheme.paper,
    ));
    await t.pump(const Duration(milliseconds: 300));
    expect(r.pane.themes.single, canvasTheme(tokensFor(RappTheme.paper)));
    expect(r.pane.themes.single['flat'], 'true');
    await r.down(t);
  });

  testWidgets('Mac menu: 外观 switches to 浅色 at once, ticked, saved in the prefs', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpPage(t, r, host: CanvasHost.embedded);
    await t.tap(find.byKey(const Key('canvas-more')));
    await t.pumpAndSettle();
    expect(find.text('外观'), findsOneWidget);
    for (final w in ['rApp', '浅色', '深色']) {
      expect(find.text(w), findsOneWidget);
    }
    // No 分离 where the pane cannot leave the window.
    expect(find.byKey(const Key('canvas-detach')), findsNothing);
    bool checked(String name) => t.widget<CheckedPopupMenuItem<void>>(find.byKey(Key('canvas-look-$name'))).checked;
    expect([checked('rapp'), checked('light'), checked('dark')], [true, false, false]);
    final sets = r.pane.calls.where((c) => c == 'set').length;
    await t.tap(find.byKey(const Key('canvas-look-light')));
    await t.pumpAndSettle();
    expect(r.state.prefs.canvasLook, CanvasLook.light);
    expect(r.pane.themes.last, systemLightLook);
    // Not loaded again: no new set.
    expect(r.pane.calls.where((c) => c == 'set').length, sets);

    await t.tap(find.byKey(const Key('canvas-more')));
    await t.pumpAndSettle();
    expect([checked('rapp'), checked('light'), checked('dark')], [false, true, false]);
    // The one in use again: nothing sent.
    final n = r.pane.themes.length;
    await t.tap(find.byKey(const Key('canvas-look-light')));
    await t.pumpAndSettle();
    expect(r.pane.themes, hasLength(n));
    await r.down(t);
  });

  testWidgets('a look chosen anywhere in the app re-themes the open canvas page', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpPage(t, r);
    r.state.setCanvasLook(CanvasLook.dark);
    await t.pump();
    expect(r.state.prefs.canvasLook, CanvasLook.dark);
    expect(r.pane.themes.single, systemDarkLook);
    // Something else in the app changing sends nothing.
    r.state.setFirst(r.state.prefs.first);
    await t.pump();
    expect(r.pane.themes, hasLength(1));
    await r.down(t);
  });

  testWidgets('with 浅色 a new app theme changes nothing on the canvas; rApp follows it again', (t) async {
    final r = PageRig();
    r.state.prefs.canvasLook = CanvasLook.light;
    await r.open(t);
    await pumpPage(t, r);
    Future<void> app(RappTheme th) async {
      r.state.prefs.theme = th;
      await t.pumpWidget(wrap(
        SizedBox(
          width: 1200,
          height: 900,
          child: CanvasPage(state: r.state, controller: r.controller, host: CanvasHost.browser, onEnter: (_, _, _, _) {}),
        ),
        theme: th,
      ));
      await t.pump(const Duration(milliseconds: 300));
    }

    await app(RappTheme.bull);
    expect(r.pane.themes, isEmpty);
    await t.tap(find.byKey(const Key('doc-look')));
    await t.pumpAndSettle();
    await t.tap(find.byKey(const Key('canvas-look-rapp')));
    await t.pumpAndSettle();
    expect(r.pane.themes.single, canvasTheme(tokensFor(RappTheme.bull)));
    await r.down(t);
  });

  testWidgets('phone bar: 外观 opens the three looks, the one in use ticked; 深色 goes to the page', (t) async {
    final r = PageRig();
    await r.open(t, drag: false, touch: true);
    await pumpPage(t, r);
    await t.tap(find.byKey(const Key('doc-look')));
    await t.pumpAndSettle();
    expect(find.text('外观'), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('canvas-look-rapp')), matching: find.byIcon(Icons.check)), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('canvas-look-dark')), matching: find.byIcon(Icons.check)), findsNothing);
    await t.tap(find.byKey(const Key('canvas-look-dark')));
    await t.pumpAndSettle();
    expect(find.byKey(const Key('canvas-look-dark')), findsNothing);
    expect(r.state.prefs.canvasLook, CanvasLook.dark);
    expect(r.pane.themes.last, systemDarkLook);
    await r.down(t);
  });

}
