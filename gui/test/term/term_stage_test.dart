import 'dart:math' as math;

import 'dart:async';
import 'dart:io';
import 'dart:ui';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_channel.dart';
import 'package:rapp/embed/direct_keys.dart';
import 'package:rapp/embed/panel_place.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/system_open.dart' show openUrl;
import 'package:rapp/embed/remote_session.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/term/open_file.dart';
import 'package:rapp/term/term_files.dart';
import 'package:rapp/term/term_layout.dart';
import 'package:rapp/term/term_model.dart';
import 'package:rapp/term/term_painter.dart';
import 'package:rapp/term/term_select.dart';
import 'package:rapp/term/term_stage.dart';
import 'package:rapp/term/term_wire.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/window_front.dart';

import '../fakes.dart';
import '../ui/helpers.dart';
import 'open_file_test.dart' show FakeFiles;

TermScreen scr(List<String> rows,
        {int rev = 1, int? hist, int? hgen, int? limit, bool alt = false, int? cols, Set<int> wrapped = const {}}) =>
    TermScreen(
      pane: '%3',
      rev: rev,
      cols: cols ?? 40,
      rows: rows.length,
      cx: 0,
      cy: 0,
      cursor: true,
      alt: alt,
      full: true,
      more: false,
      lines: [for (var i = 0; i < rows.length; i++) (i, rows[i])],
      hist: hist,
      hgen: hgen,
      limit: limit,
      wrapped: wrapped,
    );

/// Answers for one session's files what the test says.
class _FilesState extends MainState {
  _FilesState(DataDir data, {super.windowFront}) : super(hub: HubClient(FakeTransport()), data: data, prefs: UiPrefs());
  TermFiles? files;
  FileOpener? opener;
  @override
  TermFiles? termFilesOf(Object sid) => sid == 1 ? files : null;
  @override
  FileOpener? fileOpenerOf(Object sid) => sid == 1 ? opener : null;
  void changed() => notifyListeners();
}

RemoteWindow pane(int id) => RemoteWindow(
      id: id,
      parent: 0,
      kind: WindowKind.normal,
      title: 'p$id',
      rect: Rect.zero,
      titleBar: 0,
      resizable: false,
      focused: false,
      texture: null,
      visible: Rect.zero,
    );

void main() {
  late Directory tmp;

  test('android caps: a link goes to rapp/android openUrl, not to a child process', () async {
    TestWidgetsFlutterBinding.ensureInitialized();
    const channel = MethodChannel('rapp/android');
    final calls = <MethodCall>[];
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add(c);
      return null;
    });
    final savedCaps = caps, savedChannel = mobileChannel;
    caps = PlatformCaps.forOs('android');
    mobileChannel = AndroidChannel();
    addTearDown(() {
      caps = savedCaps;
      mobileChannel = savedChannel;
      m.setMockMethodCallHandler(channel, null);
    });
    await openUrl('https://example.com/x');
    expect(calls.map((c) => c.method), ['openUrl']);
    expect((calls.single.arguments as Map)['url'], 'https://example.com/x');
  });

  late MainState state;
  late RemoteSession session;
  late FakeTermSessionPort port;
  late TermModel model;
  final metrics = TermMetrics.measure(termTextStyle(themeDataFor(RappTheme.matrix).extension<RappTokens>()!));
  final cw = metrics.cellW, ch = metrics.cellH;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('term_stage_test');
    state = MainState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs());
    session = RemoteSession(1, 'term')..apply(WindowsEvent(1, [pane(3)]));
    model = TermModel()..expect('%3');
    port = FakeTermSessionPort()..seed(1, model: model);
  });
  tearDown(() {
    state.dispose();
    tmp.deleteSync(recursive: true);
  });

  Future<void> show(WidgetTester t, {double w = 800, double h = 480, double keyboard = 0}) async {
    await t.pumpWidget(wrap(SizedBox(
      width: w,
      height: h,
      child: TermStage(state: state, session: session, port: port, keyboard: keyboard),
    )));
  }

  List<Map<String, Object?>> views() => [for (final c in port.calls) if (c.$1 == 'view') c.$2];

  TermPainter painter(WidgetTester t) =>
      t.widget<CustomPaint>(find.byKey(const Key('term-grid'))).painter! as TermPainter;

  // The centre of a cell on screen: the pane is laid out at the size that fits the stage, so a cell is the
  // size the painter draws it.
  Offset cell(WidgetTester t, int y, int x) {
    final m = painter(t).metrics;
    return t.getTopLeft(find.byKey(const Key('term-grid'))) + Offset((x + .5) * m.cellW, (y + .5) * m.cellH);
  }

  /// Scrolls the wheel by [rows] drawn rows (negative: back into history).
  Future<void> wheel(WidgetTester t, double rows) async {
    final p = TestPointer(1, PointerDeviceKind.mouse);
    await t.sendEventToBinding(p.hover(cell(t, 1, 1)));
    await t.sendEventToBinding(p.scroll(Offset(0, rows * painter(t).metrics.cellH)));
    await t.pump();
  }

  testWidgets('the stage asks for the size it can show, once, then after a 0.3 s pause', (t) async {
    await t.binding.setSurfaceSize(const Size(1200, 800));
    addTearDown(() => t.binding.setSurfaceSize(null));
    await show(t);
    expect(views(), [
      {'sid': 1, 'window': 3, 'cols': (800 / cw).floor(), 'rows': (480 / ch).floor(), 'fit': true},
    ]);
    await show(t, w: 900);
    await t.pump(const Duration(milliseconds: 200));
    expect(views(), hasLength(1));
    await t.pump(const Duration(milliseconds: 150));
    expect(views(), hasLength(2));
    expect(views().last, {'sid': 1, 'window': 3, 'cols': (900 / cw).floor(), 'rows': (480 / ch).floor(), 'fit': true});
  });

  testWidgets('no view goes out before the session has a pane table', (t) async {
    session = RemoteSession(1, 'term');
    await show(t);
    expect(views(), isEmpty);
    session.apply(WindowsEvent(1, [pane(3)]));
    await t.pump();
    expect(views(), hasLength(1));
  });

  testWidgets('new output while reading history keeps the view and changes the banner', (t) async {
    final rows = [for (var i = 0; i < 10; i++) 'row $i'];
    model.apply(scr(rows, hist: 5, limit: 2000));
    model.applyHistory(const TermHistory(pane: '%3', before: 0, lines: ['h-5', 'h-4', 'h-3', 'h-2', 'h-1'], hist: 5));
    await show(t);
    expect(find.byKey(const Key('term-latest')), findsNothing);
    await wheel(t, -3);
    expect(model.offset, 3);
    expect(find.text('正在看历史 · 回到最新'), findsOneWidget);
    final top = painter(t).lineAtRow(0)!.text;
    expect(top, 'h-3');
    expect(port.calls.where((c) => c.$1 == 'fetchHistory'), isNotEmpty);

    model.apply(scr([...rows.skip(1), 'row 10'], rev: 2, hist: 6, limit: 2000));
    await t.pump();
    expect(find.text('有新输出 · 回到最新'), findsOneWidget);
    expect(painter(t).lineAtRow(0)!.text, top);

    await t.tap(find.byKey(const Key('term-latest')));
    await t.pump();
    expect(find.byKey(const Key('term-latest')), findsNothing);
    expect(model.offset, 0);
  });

  Future<void> ctrlShiftC(WidgetTester t) async {
    await t.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await t.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await t.sendKeyEvent(LogicalKeyboardKey.keyC);
    await t.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await t.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
  }

  testWidgets('drag selects, the chip counts characters, ⌘C copies one joined line', (t) async {
    final copied = <String>[];
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied.add((call.arguments as Map)['text'] as String);
      return null;
    });
    addTearDown(() => t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    model.apply(scr(['abcdefghij', 'klmnop', 'q'], cols: 10, wrapped: {0}));
    await show(t);

    final g = await t.startGesture(cell(t, 0, 0), kind: PointerDeviceKind.mouse);
    await g.moveTo(cell(t, 1, 3));
    await g.up();
    await t.pump();
    expect(find.text('选中了 14 个字 · 复制到本机'), findsOneWidget);

    if (defaultTargetPlatform == TargetPlatform.macOS) {
      // Ctrl+Shift+C is the other platforms' copy, not macOS's.
      await ctrlShiftC(t);
      await t.pump();
      expect(copied, isEmpty);
      await t.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
      await t.sendKeyEvent(LogicalKeyboardKey.keyC);
      await t.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
    } else {
      await ctrlShiftC(t);
    }
    await t.pump();
    expect(copied, ['abcdefghijklmn']);
    expect(find.text('已复制'), findsOneWidget);
    await t.pump(const Duration(milliseconds: 1100));
    expect(find.text('选中了 14 个字 · 复制到本机'), findsOneWidget);

    // The chip copies too; Esc clears the selection.
    await t.tap(find.byKey(const Key('term-copy')));
    await t.pump();
    expect(copied, hasLength(2));
    await t.sendKeyEvent(LogicalKeyboardKey.escape);
    await t.pump();
    expect(find.byKey(const Key('term-copy')), findsNothing);
    await t.pump(const Duration(seconds: 2));
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS)..values.add(TargetPlatform.linux));

  testWidgets('double click selects a word, triple click the wrapped line', (t) async {
    model.apply(scr(['ab cd/ef gh', 'ij'], cols: 11, wrapped: {0}));
    await show(t);
    Future<void> click(Duration at) async {
      final p = TestPointer(2, PointerDeviceKind.mouse);
      await t.sendEventToBinding(p.down(cell(t, 0, 4), timeStamp: at));
      await t.sendEventToBinding(p.up(timeStamp: at + const Duration(milliseconds: 20)));
      await t.pump();
    }

    await click(const Duration(seconds: 10));
    expect(find.byKey(const Key('term-copy')), findsNothing);
    await click(const Duration(seconds: 10, milliseconds: 200));
    expect(find.text('选中了 5 个字 · 复制到本机'), findsOneWidget);
    await click(const Duration(seconds: 10, milliseconds: 400));
    expect(find.text('选中了 13 个字 · 复制到本机'), findsOneWidget);
    await t.pump(const Duration(seconds: 2));
  });

  testWidgets('shift+click after a plain click selects from the plain click', (t) async {
    model.apply(scr(['abcdefghij'], cols: 10));
    await show(t);
    Future<void> click(int x, Duration at) async {
      final p = TestPointer(3, PointerDeviceKind.mouse);
      await t.sendEventToBinding(p.down(cell(t, 0, x), timeStamp: at));
      await t.sendEventToBinding(p.up(timeStamp: at + const Duration(milliseconds: 20)));
      await t.pump();
    }

    await click(2, const Duration(seconds: 10));
    expect(find.byKey(const Key('term-copy')), findsNothing);
    await t.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await click(5, const Duration(seconds: 12));
    await t.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    expect(find.text('选中了 4 个字 · 复制到本机'), findsOneWidget);
    await t.pump(const Duration(seconds: 2));
  });

  testWidgets('a selection survives a refresh that does not touch its rows', (t) async {
    model.apply(scr(['aaaa', 'bbbb', 'cccc', 'dddd']));
    await show(t);
    final g = await t.startGesture(cell(t, 1, 0), kind: PointerDeviceKind.mouse);
    await g.moveTo(cell(t, 1, 3));
    await g.up();
    await t.pump();
    expect(find.text('选中了 4 个字 · 复制到本机'), findsOneWidget);

    model.apply(scr(['aaaa', 'bbbb', 'cccc', 'xxxx'], rev: 2));
    await t.pump();
    expect(find.text('选中了 4 个字 · 复制到本机'), findsOneWidget);

    model.apply(scr(['aaaa', 'bbbX', 'cccc', 'xxxx'], rev: 3));
    await t.pump();
    expect(find.byKey(const Key('term-copy')), findsNothing);
  });

  testWidgets('a selection follows its rows into history', (t) async {
    model.apply(scr(['r0', 'r1', 'r2', 'r3'], hist: 0, limit: 2000));
    await show(t);
    final g = await t.startGesture(cell(t, 2, 0), kind: PointerDeviceKind.mouse);
    await g.moveTo(cell(t, 2, 1));
    await g.up();
    await t.pump();
    expect(find.text('选中了 2 个字 · 复制到本机'), findsOneWidget);

    model.apply(scr(['r1', 'r2', 'r3', 'r4'], rev: 2, hist: 1, limit: 2000));
    await t.pump();
    final s = painter(t).selection!;
    expect((s.anchor.y, s.anchor.x, s.head.y, s.head.x), (1, 0, 1, 1));
  });

  testWidgets('back from reading history cleared meanwhile, a selection made while reading goes', (t) async {
    model.apply(scr(['aaaa', 'bbbb', 'cccc', 'dddd'], hist: 3, hgen: 0, limit: 2000));
    model.applyHistory(const TermHistory(pane: '%3', before: 0, lines: ['h3', 'h2', 'h1'], hist: 3, hgen: 0));
    await show(t);
    await wheel(t, -1);
    expect(model.reading, isTrue);
    // View row 2 is line 1 ('bbbb') while one row up.
    final g = await t.startGesture(cell(t, 2, 0), kind: PointerDeviceKind.mouse);
    await g.moveTo(cell(t, 2, 3));
    await g.up();
    await t.pump();
    expect(find.text('选中了 4 个字 · 复制到本机'), findsOneWidget);

    // History cleared on the device: the reading view stays, the selection with it.
    model.apply(scr(['xxxx', 'bbbb', 'yyyy', 'zzzz'], rev: 2, hist: 0, hgen: 1, limit: 2000));
    await t.pump();
    expect(find.text('选中了 4 个字 · 复制到本机'), findsOneWidget);

    // Back to the latest: line 1 happens to say 'bbbb' too, but it is another line.
    await t.tap(find.byKey(const Key('term-latest')));
    await t.pump();
    expect(model.reading, isFalse);
    expect(find.byKey(const Key('term-copy')), findsNothing);
    expect(painter(t).selection, isNull);
    await t.pump(const Duration(seconds: 2));
  });

  testWidgets('at the top the pill says 已到最早', (t) async {
    final rows = [for (var i = 0; i < 10; i++) 'row $i'];
    model.apply(scr(rows, hist: 5, limit: 2000));
    model.applyHistory(const TermHistory(pane: '%3', before: 0, lines: ['h-5', 'h-4', 'h-3', 'h-2', 'h-1'], hist: 5));
    await show(t);
    await wheel(t, -2);
    expect(find.text('正在看历史 · 回到最新'), findsOneWidget);
    await wheel(t, -10);
    expect(model.offset, 5);
    expect(model.historyTop, isTrue);
    expect(find.text('已到最早 · 回到最新'), findsOneWidget);
    expect(find.text('正在看历史 · 回到最新'), findsNothing);
    await wheel(t, 1);
    expect(find.text('正在看历史 · 回到最新'), findsOneWidget);
  });

  testWidgets('while reading the cursor is not drawn, nor the K6 ellipsis', (t) async {
    model.apply(scr(['', for (var i = 1; i < 10; i++) 'row $i'], hist: 5, limit: 2000));
    model.applyHistory(const TermHistory(pane: '%3', before: 0, lines: ['h-5', 'h-4', 'h-3', 'h-2', 'h-1'], hist: 5));
    await show(t);
    // The painter's canvas has one rect for the background and one for the cursor (the rows are pictures; the cell
    // under the cursor is blank, so no glyph); the ellipsis is the only paragraph.
    TermPainter waiting(TermPainter p) => TermPainter(
          model: p.model,
          metrics: p.metrics,
          palette: p.palette,
          cache: p.cache,
          version: p.version,
          dpr: p.dpr,
          scale: p.scale,
          focused: true,
          waiting: true,
        );
    void Function(Canvas) draw(TermPainter p) => (c) => p.paint(c, const Size(800, 480));
    expect(draw(painter(t)), paintsExactlyCountTimes(#drawRect, 2));
    expect(draw(waiting(painter(t))), paintsExactlyCountTimes(#drawParagraph, 1));

    await wheel(t, -1);
    expect(model.reading, isTrue);
    // The cursor row is still in view one row up.
    expect(draw(painter(t)), paintsExactlyCountTimes(#drawRect, 1));
    expect(draw(waiting(painter(t))), paintsExactlyCountTimes(#drawParagraph, 0));
    expect(draw(waiting(painter(t))), paintsExactlyCountTimes(#drawRect, 1));
  });

  testWidgets('a stage squeezed to nothing mid-drag keeps the base size and does not throw', (t) async {
    for (final (w, h) in [(800.0, 0.0), (0.0, 480.0), (0.0, 0.0)]) {
      model.apply(scr(['abc', 'def', 'ghi', 'jkl']));
      await show(t);
      final g = await t.startGesture(cell(t, 1, 0), kind: PointerDeviceKind.mouse);
      await g.moveTo(cell(t, 1, 2));
      await show(t, w: w, h: h);
      expect(painter(t).scale, 1.0, reason: '$w x $h');
      expect(painter(t).metrics.style.fontSize, 14, reason: '$w x $h');
      await g.moveTo(const Offset(5, 500));
      // The edge-scroll timer ticks on a stage with no size too.
      await t.pump(const Duration(milliseconds: 120));
      await g.up();
      await t.pump();
      expect(t.takeException(), isNull, reason: '$w x $h');
    }
  });

  testWidgets('a stage squeezed to a sliver does not throw on drag or scroll', (t) async {
    for (final (w, h) in [(800.0, 1.0), (1.0, 480.0)]) {
      model.apply(scr(['abc', 'def', 'ghi', 'jkl']));
      await show(t, w: w, h: h);
      final before = model.offset;
      final at = t.getCenter(find.byKey(const Key('term-grid')));
      final g = await t.startGesture(at, kind: PointerDeviceKind.mouse);
      await g.moveTo(at + const Offset(0, 0.4));
      await t.pump(const Duration(milliseconds: 120));
      await g.up();
      final ptr = TestPointer(7, PointerDeviceKind.mouse);
      await t.sendEventToBinding(ptr.hover(at));
      await t.sendEventToBinding(ptr.scroll(const Offset(30, 0)));
      await t.pump();
      expect(t.takeException(), isNull, reason: '$w x $h');
      expect(model.offset, before, reason: '$w x $h');
    }
  });

  testWidgets('only rows that changed are recorded again', (t) async {
    model.apply(scr(['a', 'b', 'c', 'd']));
    await show(t);
    final cache = painter(t).cache;
    expect(cache.recorded, 4);
    model.apply(scr(['a', 'B', 'c', 'd'], rev: 2));
    await t.pump();
    expect(cache.recorded, 5);
  });

  testWidgets('a rebuild with an equal theme keeps the recorded rows', (t) async {
    model.apply(scr(['a', 'b', 'c', 'd']));
    await show(t);
    final cache = painter(t).cache;
    expect(cache.recorded, 4);
    final tokens0 = RappTokens.of(t.element(find.byType(TermStage)));
    // The app rebuilds its MaterialApp with fresh, equal tokens on every MainState change; the theme
    // animation hands them on after half its time.
    await show(t);
    await t.pump(const Duration(milliseconds: 300));
    await t.pump();
    expect(identical(RappTokens.of(t.element(find.byType(TermStage))), tokens0), isFalse);
    expect(cache.recorded, 4);
    // A different theme is drawn again.
    state.prefs.theme = RappTheme.westworld;
    await t.pumpWidget(wrap(
      SizedBox(width: 800, height: 480, child: TermStage(state: state, session: session, port: port)),
      theme: RappTheme.westworld,
    ));
    await t.pump(const Duration(milliseconds: 300));
    await t.pump();
    expect(cache.recorded, greaterThanOrEqualTo(8));
  });

  testWidgets('links are looked for only in the rows in view', (t) async {
    model.apply(scr([for (var i = 0; i < 10; i++) i == 5 ? 'see https://example.com/x' : 'row $i'],
        hist: 100, limit: 2000));
    await show(t);
    expect([for (final l in painter(t).links) (l.y, (l.target as UrlTarget).url)], [(5, 'https://example.com/x')]);
    await wheel(t, -50);
    expect(model.offset, 50);
    expect(painter(t).links, isEmpty);
    await wheel(t, 46);
    expect(model.offset, 4);
    expect([for (final l in painter(t).links) l.y], [5]);
  });

  testWidgets('the view asks with fit by default', (t) async {
    await show(t);
    expect(views().first['fit'], true);
  });

  testWidgets('turning fit off sends a view at once', (t) async {
    await show(t);
    await t.pump(const Duration(milliseconds: 400));
    state.setTermFit(false);
    await show(t);
    await t.pump();
    expect(views().last['fit'], false);
  });

  testWidgets('fit on and the pane is the asked size draws at 14', (t) async {
    model.apply(scr([for (var i = 0; i < 10; i++) 'r$i'], cols: 40));
    await show(t, w: 40 * cw, h: 10 * ch);
    expect(painter(t).metrics.style.fontSize, 14);
  });

  testWidgets('fit on and a smaller pane is scaled up by its proportions', (t) async {
    // A window that could not take the stage's size (a screen too small): its grid fills the stage all the same.
    model.apply(scr(['r0', 'r1'], cols: 10));
    await show(t, w: 40 * cw, h: 20 * ch);
    expect(painter(t).metrics.style.fontSize, closeTo(56, 1));
  });

  testWidgets('fit on and a larger pane is scaled down', (t) async {
    model.apply(scr([for (var i = 0; i < 60; i++) 'r$i'], cols: 200));
    await show(t, w: 600, h: 400);
    expect(painter(t).metrics.style.fontSize, lessThan(14));
  });

  testWidgets('a view that asks fit:false scales a small pane up whatever the pref says', (t) async {
    expect(state.prefs.termFit, true);
    model.apply(scr([for (var i = 0; i < 2; i++) 'r$i'], cols: 10));
    await t.pumpWidget(wrap(SizedBox(
      width: 40 * cw,
      height: 20 * ch,
      child: TermStage(state: state, session: session, port: port, fit: false),
    )));
    expect(painter(t).metrics.style.fontSize, closeTo(56, 1));
    expect(views().first['fit'], false);
  });

  testWidgets('a small pane is scaled up to fill', (t) async {
    state.prefs.termFit = false;
    model.apply(scr([for (var i = 0; i < 2; i++) 'r$i'], cols: 10));
    await show(t, w: 40 * cw, h: 20 * ch);
    // Laid out at four times the font size, not stretched.
    expect(painter(t).scale, 1);
    expect(painter(t).metrics.style.fontSize, closeTo(56, 1));
    expect(10 * painter(t).metrics.cellW, lessThanOrEqualTo(40 * cw + 0.5));
  });

  testWidgets('a large pane is scaled down', (t) async {
    model.apply(scr([for (var i = 0; i < 60; i++) 'r$i'], cols: 200));
    await show(t, w: 600, h: 400);
    final m = painter(t).metrics;
    expect(painter(t).scale, 1);
    expect(m.style.fontSize, lessThan(14));
    expect(200 * m.cellW, lessThanOrEqualTo(600 + 0.5));
    expect(60 * m.cellH, lessThanOrEqualTo(400 + 0.5));
  });

  testWidgets('no scaled note', (t) async {
    model.apply(scr([for (var i = 0; i < 60; i++) 'r$i'], cols: 200));
    await show(t, w: 600, h: 400);
    expect(find.byKey(const Key('term-scaled')), findsNothing);
    model.apply(scr(['small'], rev: 2, cols: 10));
    await t.pump();
    expect(find.byKey(const Key('term-scaled')), findsNothing);
  });

  testWidgets('selection maps to cells when scaled up', (t) async {
    state.prefs.termFit = false;
    model.apply(scr(['abcdefghij', 'klmnopqrst'], cols: 10));
    await show(t, w: 40 * cw, h: 20 * ch);
    expect(painter(t).metrics.style.fontSize, closeTo(56, 1));
    final g = await t.startGesture(cell(t, 0, 1), kind: PointerDeviceKind.mouse);
    await g.moveTo(cell(t, 0, 3));
    await g.up();
    await t.pump();
    final sel = painter(t).selection!;
    expect(selectionText(sel, model.lineAt, model.wrappedAt), 'bcd');
  });

  testWidgets('termPage: a page of history at a time (screen rows less one), down back to the latest', (t) async {
    model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 50, limit: 2000));
    await show(t);
    final page = session.termPage!;
    expect(page(true), isTrue);
    expect(model.offset, 9);
    expect(page(true), isTrue);
    expect(model.offset, 18);
    expect(page(false), isTrue);
    expect(page(false), isTrue);
    expect(model.offset, 0);
    expect(port.calls.where((c) => c.$1 == 'keys'), isEmpty);
  });

  // Where [rows] rows of the grid end, in the stage's own coordinates.
  double rowsEnd(WidgetTester t, int rows) =>
      t.getTopLeft(find.byKey(const Key('term-grid'))).dy -
      t.getTopLeft(find.byType(TermStage)).dy +
      rows * painter(t).metrics.cellH;

  testWidgets('termPage pages only the rows seen above the soft keyboard', (t) async {
    model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 50, limit: 2000));
    await show(t);
    final end = rowsEnd(t, 6);
    await show(t, keyboard: 480 - end);
    expect(session.termPage!(true), isTrue);
    expect(model.offset, 5, reason: '6 rows seen, less one');
  });

  testWidgets('unzoomed, the cursor row stays above the soft keyboard', (t) async {
    final rows = [for (var i = 0; i < 24; i++) 'row $i'];
    model.apply(TermScreen(
        pane: '%3', rev: 1, cols: 40, rows: 24, cx: 0, cy: 23, cursor: true, alt: false, full: true, more: false,
        lines: [for (var i = 0; i < rows.length; i++) (i, rows[i])]));
    await show(t);
    final top0 = t.getTopLeft(find.byKey(const Key('term-grid'))).dy;
    await show(t, keyboard: 300);
    final ch = painter(t).metrics.cellH;
    final top = t.getTopLeft(find.byKey(const Key('term-grid'))).dy - top0;
    expect(top + 24 * ch, lessThanOrEqualTo(480 - 300 + 1e-6), reason: 'the last row ends above the keyboard');
    // A cursor already above it moves nothing.
    model.apply(TermScreen(
        pane: '%3', rev: 2, cols: 40, rows: 24, cx: 0, cy: 0, cursor: true, alt: false, full: true, more: false,
        lines: [for (var i = 0; i < rows.length; i++) (i, rows[i])]));
    await t.pump();
    expect(t.getTopLeft(find.byKey(const Key('term-grid'))).dy - top0, 0);
  });

  testWidgets('unzoomed, a hidden hardware cursor (a TUI drawing its own) still slides the grid above the keyboard', (t) async {
    final rows = [for (var i = 0; i < 24; i++) 'row $i'];
    model.apply(TermScreen(
        pane: '%3', rev: 1, cols: 40, rows: 24, cx: 0, cy: 23, cursor: false, alt: false, full: true, more: false,
        lines: [for (var i = 0; i < rows.length; i++) (i, rows[i])]));
    await show(t);
    final top0 = t.getTopLeft(find.byKey(const Key('term-grid'))).dy;
    await show(t, keyboard: 300);
    final ch = painter(t).metrics.cellH;
    final top = t.getTopLeft(find.byKey(const Key('term-grid'))).dy - top0;
    expect(top + 24 * ch, lessThanOrEqualTo(480 - 300 + 1e-6));
  });

  testWidgets('with the cursor on the last row, paging back keeps the grid and the rows seen above the keyboard', (t) async {
    model.apply(TermScreen(
        pane: '%3', rev: 1, cols: 40, rows: 24, cx: 0, cy: 23, cursor: true, alt: false, full: true, more: false,
        hist: 200, limit: 2000, lines: [for (var i = 0; i < 24; i++) (i, 'row $i')]));
    await show(t, keyboard: 300);
    final ch = painter(t).metrics.cellH;
    final seen = ((480 - 300) / ch).floor();
    expect(session.termPage!(true), isTrue);
    final o1 = model.offset;
    expect(o1, seen - 1, reason: 'a page is the rows above the keyboard, less one');
    await t.pump();
    expect(session.termPage!(true), isTrue);
    expect(model.offset, o1 * 2, reason: 'still growing: the grid did not slide off');
    await t.pump();
    final top = t.getTopLeft(find.byKey(const Key('term-grid'))).dy - t.getTopLeft(find.byType(TermStage)).dy;
    expect(top + 24 * ch, greaterThanOrEqualTo(480 - 300 - 1e-6), reason: 'the grid still reaches the keyboard edge');
  });

  testWidgets('termPage pages only the rows seen above the floating input block', (t) async {
    model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 50, limit: 2000));
    await show(t);
    panelPlaceOf(session).value = Rect.fromLTWH(20, rowsEnd(t, 7), 600, 120);
    expect(session.termPage!(true), isTrue);
    expect(model.offset, 6, reason: '7 rows seen, less one');
  });

  testWidgets('a block high on the stage does not shrink the page', (t) async {
    model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 50, limit: 2000));
    await show(t);
    panelPlaceOf(session).value = Rect.fromLTWH(20, rowsEnd(t, 1), 600, 60);
    expect(session.termPage!(true), isTrue);
    expect(model.offset, 9);
  });

  testWidgets('termSent (a key from the key bar) brings a page of history back to the latest', (t) async {
    model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 50, limit: 2000));
    await show(t);
    session.termPage!(true);
    expect(model.offset, 9);
    session.termSent!();
    expect(model.offset, 0);
  });

  testWidgets('termPage in the alternate screen: false (the program has the key), nothing scrolls', (t) async {
    model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 50, limit: 2000, alt: true));
    await show(t);
    expect(session.termPage!(true), isFalse);
    expect(model.offset, 0);
  });

  List<Map<String, Object?>> wheels() => [for (final c in port.calls) if (c.$1 == 'wheel') c.$2];

  testWidgets('a wheel in the alternate screen goes to the program', (t) async {
    model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 50, limit: 2000, alt: true));
    await show(t);
    await wheel(t, -3);
    // Back into history is up: the program scrolls up 3 lines, at the cell under the pointer.
    expect(wheels(), [
      {'sid': 1, 'x': 1, 'y': 1, 'lines': 3},
    ]);
    expect(model.offset, 0);
    expect(find.byKey(const Key('term-latest')), findsNothing);
    await wheel(t, 2);
    expect(wheels().last['lines'], -2);
  });

  testWidgets('on the main screen a wheel scrolls the history and sends nothing', (t) async {
    model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 50, limit: 2000));
    await show(t);
    await wheel(t, -3);
    expect(model.offset, 3);
    expect(wheels(), isEmpty);
  });

  testWidgets('the device note shows for 3 seconds', (t) async {
    model.apply(scr(['a']));
    await show(t);
    model.fail('history read failed');
    await t.pump();
    expect(find.text('history read failed'), findsOneWidget);
    await t.pump(const Duration(seconds: 3, milliseconds: 100));
    expect(find.text('history read failed'), findsNothing);
  });

  testWidgets('a click focuses the stage and takes keys from the picture', (t) async {
    model.apply(scr(['a']));
    await show(t);
    final focus = Focus.of(t.element(find.byKey(const Key('term-grid'))));
    expect(focus.hasFocus, isFalse);
    await t.tap(find.byKey(const Key('term-grid')));
    await t.pump();
    expect(focus.hasFocus, isTrue);
    expect(state.pictureFocused, isNull);
  });
  Widget withCatcher() => SizedBox(
        width: 800,
        height: 480,
        child: Stack(children: [
          TermStage(state: state, session: session, port: port, keyboard: 0),
          DirectKeys(state: state, session: session, port: port, keyboard: 300),
        ]),
      );

  testWidgets('a tap while direct keeps the catcher focused', (t) async {
    model.apply(scr(['a']));
    session.composer.open = true;
    session.composer.fold(softKeyboard: true);
    await t.pumpWidget(wrap(withCatcher()));
    await t.pump();
    expect(session.composer.direct, isTrue);
    final catcher = Focus.of(t.element(find.descendant(of: find.byType(DirectKeys), matching: find.byType(SizedBox))));
    expect(catcher.hasFocus, isTrue);
    await t.tap(find.byKey(const Key('term-grid')));
    await t.pump();
    expect(catcher.hasFocus, isTrue);
    expect(session.composer.direct, isTrue);
  });

  testWidgets('a tap off direct takes the focus', (t) async {
    model.apply(scr(['a']));
    await show(t);
    await t.tap(find.byKey(const Key('term-grid')));
    await t.pump();
    expect(Focus.of(t.element(find.byKey(const Key('term-grid')))).hasFocus, isTrue);
  });

  testWidgets('a mouse drag in the strip below a short grid does not scroll', (t) async {
    model.apply(scr(['r0', 'r1', 'r2', 'r3'], hist: 100, limit: 2000));
    await show(t);
    await wheel(t, -10);
    expect(model.offset, 10);
    final below = t.getTopLeft(find.byKey(const Key('term-grid'))) + Offset(5, 4 * ch + 200);
    final g = await t.startGesture(cell(t, 1, 0), kind: PointerDeviceKind.mouse);
    await g.moveTo(below);
    await t.pump(const Duration(milliseconds: 220));
    await g.up();
    await t.pump();
    expect(model.offset, 10);
  });

  group('a click opens', () {
    late _FilesState fs;
    late FakeFiles api;
    late List<TermFile> listed;

    /// What was opened: urls, and the local paths of files.
    late List<String> opened;
    final savedCaps = caps, savedChannel = mobileChannel;
    // Of a kind the app has no page for, which would lie over the stage.
    const docs = TermFile(addr: 'rapp://d/t/w/docs/a.pdf', path: '/w/docs/a.pdf', size: 10, seen: ['docs/a.pdf']);

    // The file's path is at columns 4 to 12 of row 0, the url at 3 to 23 of row 1.
    const rows = ['see docs/a.pdf now', 'or https://example.com/x here', 'plain words', 'tail'];

    setUp(() {
      const channel = MethodChannel('rapp/android');
      final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
      opened = [];
      m.setMockMethodCallHandler(channel, (c) async {
        final a = c.arguments as Map;
        if (c.method == 'openUrl') opened.add(a['url'] as String);
        if (c.method == 'openFile') opened.add(a['path'] as String);
        return null;
      });
      addTearDown(() => m.setMockMethodCallHandler(channel, null));
      caps = PlatformCaps.forOs('android');
      mobileChannel = AndroidChannel();
      state.dispose();
      state = fs = _FilesState(DataDir(tmp.path));
      api = FakeFiles();
      listed = const [docs];
    });
    tearDown(() {
      caps = savedCaps;
      mobileChannel = savedChannel;
      fs.files?.dispose();
      fs.opener?.dispose();
    });

    /// The stage over [screen], its files asked for and answered.
    Future<void> start(WidgetTester t, {List<String> screen = rows, int? hist}) async {
      model.apply(scr(screen, hist: hist, limit: hist == null ? null : 2000));
      fs.files = TermFiles(model: model, ask: () async => FileList(listed))..active = true;
      fs.opener = FileOpener(
          api: api,
          device: 'd',
          meant: (_) async => null,
          list: () async => null,
          askOver: () => 5 * 1024 * 1024,
          opens: () => false,
          openApp: (_, _) => null,
          tell: (_) {});
      await show(t);
      await t.pump();
    }

    /// The gets there are come back at once, each with its own path.
    Future<void> land(WidgetTester t) async {
      await t.pump();
      for (final (i, g) in api.gets.indexed) {
        if (!g.stopped) g.got(GotFile('/here${api.asked[i].$2.substring('rapp://d/t'.length)}'));
      }
      await t.pump();
      await t.pump();
    }

    var at = const Duration(seconds: 10);
    Future<void> down(WidgetTester t, TestPointer p, Offset where, {Duration after = const Duration(seconds: 2)}) async {
      at += after;
      await t.sendEventToBinding(p.down(where, timeStamp: at));
      await t.pump();
    }

    Future<void> up(WidgetTester t, TestPointer p, {Duration held = const Duration(milliseconds: 20)}) async {
      at += held;
      await t.sendEventToBinding(p.up(timeStamp: at));
      await t.pump();
    }

    Future<void> click(WidgetTester t, int y, int x,
        {PointerDeviceKind kind = PointerDeviceKind.mouse, Duration after = const Duration(seconds: 2)}) async {
      final p = TestPointer(5, kind);
      await down(t, p, cell(t, y, x), after: after);
      await up(t, p);
    }

    const wait = Duration(milliseconds: 310);
    List<(int, int, int)> spans(WidgetTester t) => [for (final l in painter(t).links) (l.y, l.x0, l.x1)];

    testWidgets('files are underlined when the answer comes, and in the history too', (t) async {
      final answer = Completer<FileList?>();
      model.apply(scr(rows, hist: 2, limit: 2000));
      model.applyHistory(const TermHistory(pane: '%3', before: 0, lines: ['old docs/a.pdf', 'x'], hist: 2));
      fs.files = TermFiles(model: model, ask: () => answer.future)..active = true;
      await show(t);
      expect(spans(t), [(1, 3, 24)]);
      answer.complete(FileList(listed));
      await t.pump();
      await t.pump();
      expect(spans(t), [(0, 4, 14), (1, 3, 24)]);
      await wheel(t, -2);
      expect(spans(t).first, (-2, 4, 14));
    });

    // SF-261213-35: a path that went up into the history is underlined there, and a click or a finger on it opens that
    // file; where it is drawn and where the tap lands are the same row.
    testWidgets('a path in the history opens, by a click and by a finger', (t) async {
      await start(t, screen: const ['plain words', 'x', 'y', 'tail'], hist: 2);
      model.applyHistory(const TermHistory(pane: '%3', before: 0, lines: ['old docs/a.pdf', 'x'], hist: 2));
      await t.pump();
      await wheel(t, -2);
      expect(spans(t), [(-2, 4, 14)]);
      await click(t, 0, 3);
      await t.pump(wait);
      expect(api.asked, isEmpty, reason: 'beside the words');
      await click(t, 0, 5);
      await t.pump(wait);
      await land(t);
      expect(api.asked, [('d', docs.addr)]);
      await click(t, 0, 12, kind: PointerDeviceKind.touch);
      await t.pump(wait);
      await t.pump();
      expect(api.asked, [('d', docs.addr), ('d', docs.addr)]);
      api.gets.last.got(const GotFile('/here/w/docs/a.pdf'));
      await t.pump();
      await t.pump();
      expect(opened, ['/here/w/docs/a.pdf', '/here/w/docs/a.pdf']);
    });

    testWidgets('files that MainState has only later are taken up', (t) async {
      model.apply(scr(rows));
      await show(t);
      expect(spans(t), [(1, 3, 24)]);
      fs.files = TermFiles(model: model, ask: () async => FileList(listed))..active = true;
      fs.changed();
      await t.pump();
      await t.pump();
      expect(spans(t), [(0, 4, 14), (1, 3, 24)]);
    });

    testWidgets('a_click_opens_after_300_ms', (t) async {
      await start(t);
      await click(t, 1, 5);
      await t.pump(const Duration(milliseconds: 280));
      expect(opened, isEmpty);
      await t.pump(const Duration(milliseconds: 30));
      expect(opened, ['https://example.com/x']);

      await click(t, 0, 5);
      await t.pump(const Duration(milliseconds: 280));
      expect(api.asked, isEmpty);
      await t.pump(const Duration(milliseconds: 30));
      await land(t);
      expect(api.asked, [('d', docs.addr)]);
      expect(opened, ['https://example.com/x', '/here/w/docs/a.pdf']);
      // What a click does besides; and the program hears nothing of it.
      expect(Focus.of(t.element(find.byKey(const Key('term-grid')))).hasFocus, isTrue);
      expect(port.calls.map((c) => c.$1).toSet().difference({'view', 'fetchHistory'}), isEmpty);
    });

    testWidgets('a click beside the words, or off the grid, opens nothing', (t) async {
      await start(t, screen: ['plain words', 'docs/a.pdf']);
      await click(t, 0, 3);
      await click(t, 1, 12);
      // Below the last row, under the path.
      await click(t, 5, 3);
      await t.pump(wait);
      expect([...api.asked, ...opened], isEmpty);
    });

    testWidgets('a_double_click_selects_and_does_not_open', (t) async {
      // Low enough to be clear of the copy pill.
      await start(t, screen: ['', '', '', '', 'or https://example.com/x here']);
      for (final kind in [PointerDeviceKind.mouse, PointerDeviceKind.touch]) {
        await click(t, 4, 5, kind: kind);
        await click(t, 4, 5, kind: kind, after: const Duration(milliseconds: 200));
        expect(selectionText(painter(t).selection!, model.lineAt, model.wrappedAt), 'https://example.com/x');
        await t.pump(wait);
        expect(opened, isEmpty, reason: '$kind');
        // A click with a selection present only clears it.
        await click(t, 4, 5, kind: kind);
        expect(painter(t).selection, isNull);
        await t.pump(wait);
        expect(opened, isEmpty, reason: '$kind');
      }
      await click(t, 4, 5);
      await t.pump(wait);
      expect(opened, hasLength(1));
    });

    testWidgets('a double tap whose second one lands a little off selects too', (t) async {
      await start(t);
      final p = TestPointer(5, PointerDeviceKind.touch);
      await down(t, p, cell(t, 1, 8));
      await up(t, p);
      await down(t, p, cell(t, 1, 8) + const Offset(12, 3), after: const Duration(milliseconds: 150));
      await up(t, p);
      expect(painter(t).selection, isNotNull);
      await t.pump(wait);
      expect(opened, isEmpty);
    });

    testWidgets('a_drag_selects_and_does_not_open', (t) async {
      await start(t, screen: [...rows.take(3), 'at https://example.com/z']);
      final p = TestPointer(5, PointerDeviceKind.mouse);
      await down(t, p, cell(t, 1, 5));
      await t.sendEventToBinding(p.move(cell(t, 1, 9)));
      await up(t, p);
      expect(painter(t).selection, isNotNull);
      await t.pump(wait);
      expect(opened, isEmpty);

      // A few pixels into the next cell select two characters.
      await t.sendKeyEvent(LogicalKeyboardKey.escape);
      await t.pump();
      await down(t, p, cell(t, 3, 10) + Offset(painter(t).metrics.cellW * .4, 0));
      await t.sendEventToBinding(p.move(cell(t, 3, 10) + Offset(painter(t).metrics.cellW * .7, 0)));
      await up(t, p);
      expect(painter(t).selection, isNotNull);
      await t.pump(wait);
      expect(opened, isEmpty);

      // Off the grid and up again selects nothing, and is no click either.
      await t.sendKeyEvent(LogicalKeyboardKey.escape);
      await t.pump();
      await down(t, p, cell(t, 3, 10));
      await t.sendEventToBinding(p.move(cell(t, 7, 10)));
      await up(t, p);
      expect(painter(t).selection, isNull);
      await t.pump(wait);
      expect(opened, isEmpty);

      // Also when the screen changed under the drag and took the selection away.
      await down(t, p, cell(t, 1, 5));
      await t.sendEventToBinding(p.move(cell(t, 1, 9)));
      model.apply(scr(['a', 'b', 'c', 'd'], rev: 2));
      await t.pump();
      expect(painter(t).selection, isNull);
      await up(t, p);
      await t.pump(wait);
      expect(opened, isEmpty);
    });

    testWidgets('command_click_opens_at_once', (t) async {
      await start(t);
      final key = defaultTargetPlatform == TargetPlatform.macOS ? LogicalKeyboardKey.metaLeft : LogicalKeyboardKey.controlLeft;
      await t.sendKeyDownEvent(key);
      await click(t, 1, 5);
      expect(opened, ['https://example.com/x']);
      await click(t, 0, 5);
      await land(t);
      await t.sendKeyUpEvent(key);
      expect(opened, ['https://example.com/x', '/here/w/docs/a.pdf']);
      await t.pump(wait);
      expect(opened, hasLength(2), reason: 'once each');
    }, variant: TargetPlatformVariant.only(TargetPlatform.macOS)..values.add(TargetPlatform.linux));

    testWidgets('with shift or alt a click does not open', (t) async {
      await start(t);
      for (final key in [LogicalKeyboardKey.shiftLeft, LogicalKeyboardKey.altLeft]) {
        await t.sendKeyDownEvent(key);
        await click(t, 1, 5);
        await t.sendKeyUpEvent(key);
        await t.pump(wait);
        expect(opened, isEmpty, reason: key.debugName);
        await t.sendKeyEvent(LogicalKeyboardKey.escape); // what shift may have selected
        await t.pump();
      }
    });

    testWidgets('opens_what_was_pressed', (t) async {
      await start(t);
      var rev = 1;
      for (final kind in [PointerDeviceKind.mouse, PointerDeviceKind.touch]) {
        opened.clear();
        model.apply(scr(rows, rev: ++rev));
        await t.pump();
        final p = TestPointer(5, kind);
        await down(t, p, cell(t, 1, 5));
        model.apply(scr(['x', 'or https://example.com/other', 'y', 'z'], rev: ++rev));
        await t.pump();
        await up(t, p);
        model.apply(scr(['x', 'nothing', 'y', 'z'], rev: ++rev));
        await t.pump(wait);
        expect(opened, ['https://example.com/x'], reason: '$kind');
      }
    });

    testWidgets('a_scroll_in_between_cancels', (t) async {
      await start(t, hist: 50);
      await click(t, 1, 5);
      await t.pump(const Duration(milliseconds: 100));
      await wheel(t, -1);
      await t.pump(wait);
      expect(opened, isEmpty);
    });

    testWidgets('another press, another pane, or the stage gone in between cancels', (t) async {
      await start(t);
      await click(t, 1, 5);
      await click(t, 2, 2, after: const Duration(milliseconds: 100));
      await t.pump(wait);
      expect(opened, isEmpty);

      await click(t, 1, 5);
      session.apply(WindowsEvent(1, [pane(4)]));
      await t.pump(wait);
      expect(session.currentWindow, 4);
      expect(opened, isEmpty);

      await click(t, 1, 5);
      final first = session;
      session = RemoteSession(2, 'term')..apply(WindowsEvent(2, [pane(3)]));
      port.seed(2, model: model);
      await show(t);
      await t.pump(wait);
      expect(opened, isEmpty);
      session = first;
      await show(t);

      await click(t, 1, 5);
      await t.pumpWidget(const SizedBox());
      await t.pump(wait);
      expect(opened, isEmpty);
    });

    testWidgets('the_waking_click_does_not_open', (t) async {
      await start(t);
      var asleep = true;
      await t.pumpWidget(wrap(StatefulBuilder(
        builder: (_, set) => SizedBox(
          width: 800,
          height: 480,
          child: TermStage(
              state: state, session: session, port: port, asleep: asleep, onWake: () => set(() => asleep = false)),
        ),
      )));
      await click(t, 1, 5);
      await t.pump(wait);
      expect(asleep, isFalse);
      expect(opened, isEmpty);
      await click(t, 1, 5);
      await t.pump(wait);
      expect(opened, hasLength(1));
    });

    for (final kind in [PointerDeviceKind.mouse, PointerDeviceKind.touch]) {
      testWidgets('a double click on a cell that sleeps wakes it and selects the word (${kind.name})', (t) async {
        await start(t);
        var asleep = true;
        await t.pumpWidget(wrap(StatefulBuilder(
          builder: (_, set) => SizedBox(
            width: 800,
            height: 480,
            child: TermStage(
                state: state, session: session, port: port, asleep: asleep, onWake: () => set(() => asleep = false)),
          ),
        )));
        await click(t, 1, 5, kind: kind);
        expect(asleep, isFalse);
        expect(painter(t).selection, isNull);
        await click(t, 1, 5, kind: kind, after: const Duration(milliseconds: 200));
        expect(selectionText(painter(t).selection!, model.lineAt, model.wrappedAt), 'https://example.com/x');
        await t.pump(wait);
        expect(opened, isEmpty);
      });
    }

    testWidgets('back to the latest in between cancels', (t) async {
      // The link stays in view, one row up.
      await start(t, hist: 50);
      for (final back in [() => t.tap(find.byKey(const Key('term-latest'))), () async => session.termSent!()]) {
        await wheel(t, -1);
        expect(model.offset, 1);
        await click(t, 2, 5);
        await back();
        await t.pump();
        expect(model.offset, 0);
        await t.pump(wait);
        expect(opened, isEmpty);
      }
      await click(t, 1, 5);
      await t.pump(wait);
      expect(opened, hasLength(1));
    });

    testWidgets('a trackpad pinch in between cancels', (t) async {
      debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
      try {
        await start(t);
        await click(t, 1, 5);
        final pad = TestPointer(9, PointerDeviceKind.trackpad);
        await t.sendEventToBinding(pad.panZoomStart(cell(t, 1, 5)));
        await t.sendEventToBinding(pad.panZoomUpdate(cell(t, 1, 5), scale: 1.5));
        await t.sendEventToBinding(pad.panZoomEnd());
        await t.pump(wait);
        expect(session.zoomOf(3).z, 1.5);
        expect(opened, isEmpty);
      } finally {
        debugDefaultTargetPlatformOverride = null;
      }
    });

    testWidgets('a new model in between cancels', (t) async {
      await start(t);
      await click(t, 1, 5);
      final other = TermModel()..expect('%3');
      other.apply(scr(rows));
      port.models[1] = other;
      session.apply(WindowsEvent(1, [pane(3)]));
      await t.pump(wait);
      expect(painter(t).model, same(other));
      expect(opened, isEmpty);
    });

    group('in a window that was not in front', () {
      late WindowFront front;
      setUp(() {
        state.dispose();
        state = fs = _FilesState(DataDir(tmp.path), windowFront: front = WindowFront());
        addTearDown(front.dispose);
      });

      for (final kind in [PointerDeviceKind.mouse, PointerDeviceKind.touch]) {
        testWidgets('a click that brings it there does not open (${kind.name})', (t) async {
          await start(t);
          final p = TestPointer(5, kind);
          // The press first, then the focus.
          front.onWindowBlur();
          await down(t, p, cell(t, 1, 5));
          front.onWindowFocus();
          await up(t, p);
          expect(Focus.of(t.element(find.byKey(const Key('term-grid')))).hasFocus, isTrue);
          await t.pump(wait);
          expect(opened, isEmpty);

          // The focus first, then the press.
          front.onWindowBlur();
          front.onWindowFocus();
          await click(t, 1, 5, kind: kind);
          await t.pump(wait);
          expect(opened, isEmpty);

          // In front, a click opens again.
          await click(t, 1, 5, kind: kind);
          await t.pump(wait);
          expect(opened, hasLength(1));
        });
      }

      testWidgets('nor with ⌘, and a double click selects', (t) async {
        await start(t);
        final key =
            defaultTargetPlatform == TargetPlatform.macOS ? LogicalKeyboardKey.metaLeft : LogicalKeyboardKey.controlLeft;
        front.onWindowBlur();
        await t.sendKeyDownEvent(key);
        await click(t, 1, 5);
        await t.sendKeyUpEvent(key);
        await t.pump(wait);
        expect(opened, isEmpty);

        await click(t, 1, 5);
        front.onWindowFocus();
        await click(t, 1, 5, after: const Duration(milliseconds: 200));
        expect(painter(t).selection, isNotNull);
        await t.pump(wait);
        expect(opened, isEmpty);
      }, variant: TargetPlatformVariant.only(TargetPlatform.macOS)..values.add(TargetPlatform.linux));
    });

    testWidgets('a_finger_tap_opens', (t) async {
      await start(t);
      await click(t, 1, 5, kind: PointerDeviceKind.touch);
      expect(opened, isEmpty);
      await t.pump(wait);
      await click(t, 0, 5, kind: PointerDeviceKind.touch);
      await t.pump(wait);
      await land(t);
      expect(opened, ['https://example.com/x', '/here/w/docs/a.pdf']);
    });

    testWidgets('a finger held long, cancelled, or joined by a second one does not open', (t) async {
      await start(t);
      final p = TestPointer(5, PointerDeviceKind.touch), q = TestPointer(6, PointerDeviceKind.touch);
      await down(t, p, cell(t, 1, 5));
      await t.pump(const Duration(milliseconds: 600));
      await up(t, p, held: const Duration(milliseconds: 600));
      await t.pump(wait);
      expect(opened, isEmpty, reason: 'held');

      await down(t, p, cell(t, 1, 5));
      await t.pump(const Duration(milliseconds: 160));
      await t.sendEventToBinding(p.cancel(timeStamp: at + const Duration(milliseconds: 160)));
      await t.pump(wait);
      expect(opened, isEmpty, reason: 'cancelled');

      for (final rest in [Duration.zero, const Duration(milliseconds: 160)]) {
        await down(t, p, cell(t, 1, 5));
        await t.pump(rest);
        await down(t, q, cell(t, 1, 15), after: const Duration(milliseconds: 50));
        await up(t, q);
        await up(t, p);
        await t.pump(wait);
        expect(opened, isEmpty, reason: 'two fingers, the second after $rest');
      }
    });

    testWidgets('zoomed: a pan does not open, a tap does', (t) async {
      debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
      try {
        await start(t);
        session.zoomOf(3).zoomTo(2, Offset.zero, Rect.fromLTWH(0, 0, 40 * cw, 4 * ch), const Size(800, 480));
        await t.pump();
        final p = TestPointer(5, PointerDeviceKind.touch);
        await down(t, p, cell(t, 1, 5));
        await t.sendEventToBinding(p.move(cell(t, 1, 5) + const Offset(0, 30)));
        await up(t, p);
        await t.pump(wait);
        expect(opened, isEmpty);
        await click(t, 1, 5, kind: PointerDeviceKind.touch);
        await t.pump(wait);
        expect(opened, ['https://example.com/x']);
      } finally {
        debugDefaultTargetPlatformOverride = null;
      }
    });

    testWidgets('the_hand_shows_without_a_key', (t) async {
      await start(t);
      MouseCursor cursor() => t
          .widget<MouseRegion>(find
              .ancestor(of: find.byKey(const Key('term-grid')), matching: find.byType(MouseRegion))
              .first)
          .cursor;
      final p = TestPointer(5, PointerDeviceKind.mouse);
      for (final (y, x, hand) in [(0, 5, true), (0, 1, false), (1, 5, true), (2, 5, false), (9, 5, false)]) {
        await t.sendEventToBinding(p.hover(cell(t, y, x)));
        await t.pump();
        expect(cursor(), hand ? SystemMouseCursors.click : SystemMouseCursors.text, reason: '$y $x');
      }
      // The mouse rests, and the words come under it.
      await t.sendEventToBinding(p.hover(cell(t, 2, 5)));
      model.apply(scr(['a', 'b', 'https://example.com/y', 'd'], rev: 2));
      await t.pump();
      expect(cursor(), SystemMouseCursors.click);
    });

    testWidgets('a_tap_on_the_note_stops_the_get', (t) async {
      await start(t, hist: 50);
      await wheel(t, -1);
      await click(t, 1, 5);
      await t.pump(wait);
      await t.pump(const Duration(seconds: 1));
      final note = find.byKey(const Key('term-file-note'));
      expect(find.descendant(of: note, matching: find.text('正在取 a.pdf…（点这里取消）')), findsOneWidget);
      // With the other notes there too, none lies over another.
      model.fail('history read failed');
      await t.pump();
      final boxes = [for (final k in ['term-file-note', 'term-note', 'term-latest']) t.getRect(find.byKey(Key(k)))];
      for (final (i, a) in boxes.indexed) {
        for (final b in boxes.skip(i + 1)) {
          expect(a.overlaps(b), isFalse, reason: '$a $b');
        }
      }
      await t.tap(note);
      await t.pump();
      expect(api.gets.single.stopped, isTrue);
      expect(note, findsNothing);
      expect(opened, isEmpty);
      await t.pump(const Duration(seconds: 4));
    });

    testWidgets('the note stays above what covers the bottom', (t) async {
      await start(t);
      await click(t, 0, 5);
      await t.pump(wait);
      await t.pump(const Duration(seconds: 1));
      await show(t, keyboard: 200);
      final note = find.byKey(const Key('term-file-note'));
      expect(t.getRect(note).bottom, lessThanOrEqualTo(t.getRect(find.byType(TermStage)).bottom - 200));
      await t.tap(note);
      await t.pump();
      expect(api.gets.single.stopped, isTrue);
    });
  });

  group('touch (iOS)', () {
    /// [body] as on an iPad; the override never outlives the test (Flutter asserts on a leaked one).
    Future<void> onIOS(Future<void> Function() body) async {
      debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
      try {
        await body();
      } finally {
        debugDefaultTargetPlatformOverride = null;
      }
    }

    // A pane that fills the 800x480 stage at the base size: row y is words `<letter><two digits>` 4 cells apart.
    final cols = (800 / cw).floor(), rows = (480 / ch).floor();
    String word(int y, int j) => '${String.fromCharCode(97 + y % 26)}${j.toString().padLeft(2, '0')}';
    final lines = [
      for (var y = 0; y < rows; y++) [for (var j = 0; j < cols ~/ 4; j++) word(y, j)].join(' '),
    ];

    /// Where the stage is on the screen: positions below are on the stage, as the zoom's are.
    Offset origin(WidgetTester t) => t.getTopLeft(find.byType(TermStage));
    Offset gridAt(WidgetTester t) => t.getTopLeft(find.byKey(const Key('term-grid'))) - origin(t);

    /// Two fingers [from] each side of [at] (on the stage) spread (or close) to [to] each side in one event batch.
    Future<void> pinch(WidgetTester t, {Offset at = const Offset(400, 240), double from = 100, double to = 200}) async {
      at += origin(t);
      final f1 = await t.createGesture(kind: PointerDeviceKind.touch, pointer: 21);
      final f2 = await t.createGesture(kind: PointerDeviceKind.touch, pointer: 22);
      await f1.down(at - Offset(from, 0));
      await f2.down(at + Offset(from, 0));
      final b = t.binding;
      b.handlePointerEvent(PointerMoveEvent(pointer: 21, kind: PointerDeviceKind.touch, position: at - Offset(to, 0)));
      b.handlePointerEvent(PointerMoveEvent(pointer: 22, kind: PointerDeviceKind.touch, position: at + Offset(to, 0)));
      await t.pump();
      await f1.up();
      await f2.up();
      await t.pump();
    }

    testWidgets('two fingers moving together scroll back through history', (t) async {
      await onIOS(() async {
        model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 100, limit: 2000));
        await show(t);
        final f1 = await t.createGesture(kind: PointerDeviceKind.touch, pointer: 11);
        final f2 = await t.createGesture(kind: PointerDeviceKind.touch, pointer: 12);
        await f1.down(const Offset(300, 100));
        await f2.down(const Offset(400, 100));
        final b = t.binding;
        b.handlePointerEvent(
            const PointerMoveEvent(pointer: 11, kind: PointerDeviceKind.touch, position: Offset(300, 160)));
        b.handlePointerEvent(
            const PointerMoveEvent(pointer: 12, kind: PointerDeviceKind.touch, position: Offset(400, 160)));
        await t.pump();
        await f1.up();
        await f2.up();
        await t.pump();
        expect(model.offset, closeTo(60 / painter(t).metrics.cellH, 1e-9));
        expect(find.byKey(const Key('term-copy')), findsNothing);
      });
    });

    /// Two fingers moved down fast (12 px every 16 ms) and lifted while moving; time stamps from [at].
    Future<void> flick(WidgetTester t, {Duration at = const Duration(seconds: 10)}) async {
      final b = t.binding;
      var y = 100.0;
      for (final p in [11, 12]) {
        b.handlePointerEvent(PointerDownEvent(
            pointer: p, kind: PointerDeviceKind.touch, position: Offset(p == 11 ? 300 : 400, y), timeStamp: at));
      }
      for (var i = 1; i <= 6; i++) {
        y += 12;
        for (final p in [11, 12]) {
          b.handlePointerEvent(PointerMoveEvent(
              pointer: p,
              kind: PointerDeviceKind.touch,
              position: Offset(p == 11 ? 300 : 400, y),
              delta: const Offset(0, 12),
              timeStamp: at + Duration(milliseconds: 16 * i)));
        }
        await t.pump();
      }
      for (final p in [11, 12]) {
        b.handlePointerEvent(PointerUpEvent(
            pointer: p,
            kind: PointerDeviceKind.touch,
            position: Offset(p == 11 ? 300 : 400, y),
            timeStamp: at + const Duration(milliseconds: 16 * 6 + 4)));
      }
    }

    testWidgets('a two-finger flick keeps scrolling after the fingers lift', (t) async {
      await onIOS(() async {
        model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 200, limit: 2000));
        await show(t);
        await flick(t);
        await t.pump();
        final lifted = model.offset;
        expect(lifted, greaterThan(0));
        for (var i = 0; i < 3; i++) {
          await t.pump(const Duration(milliseconds: 100));
        }
        expect(model.offset, greaterThan(lifted + 1));
        // It comes to rest by itself.
        await t.pump(const Duration(seconds: 5));
        final rest = model.offset;
        await t.pump(const Duration(milliseconds: 100));
        expect(model.offset, rest);
      });
    });

    testWidgets('a finger landing stops the flick', (t) async {
      await onIOS(() async {
        model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 200, limit: 2000));
        await show(t);
        await flick(t);
        await t.pump();
        final lifted = model.offset;
        await t.pump(const Duration(milliseconds: 100));
        expect(model.offset, greaterThan(lifted));
        final g = await t.startGesture(const Offset(300, 200), kind: PointerDeviceKind.touch, pointer: 13);
        await t.pump();
        final landed = model.offset;
        await t.pump(const Duration(milliseconds: 100));
        await t.pump(const Duration(milliseconds: 100));
        expect(model.offset, landed);
        await g.up();
        await t.pump(const Duration(seconds: 1));
      });
    });

    /// Fingers 11 and 12 at [a] and [b] on the stage moved by [d] in one event batch, taken up (one scroll) with no
    /// frame yet: as the engine delivers a batch between frames.
    Future<void> moveBoth(WidgetTester t, Offset a, Offset b, Offset d) async {
      final o = origin(t);
      t.binding.handlePointerEvent(PointerMoveEvent(pointer: 11, kind: PointerDeviceKind.touch, position: o + a + d));
      t.binding.handlePointerEvent(PointerMoveEvent(pointer: 12, kind: PointerDeviceKind.touch, position: o + b + d));
      await Future<void>.value();
    }

    testWidgets('two fingers in the alternate screen send rows, once per frame', (t) async {
      await onIOS(() async {
        model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 100, limit: 2000, alt: true));
        await show(t);
        final h = painter(t).metrics.cellH;
        final f1 = await t.createGesture(kind: PointerDeviceKind.touch, pointer: 11);
        final f2 = await t.createGesture(kind: PointerDeviceKind.touch, pointer: 12);
        const a = Offset(100, 40), b = Offset(140, 40);
        await f1.down(origin(t) + a);
        await f2.down(origin(t) + b);
        // Two batches (two scrolls) in one frame: 1.25 rows each.
        await moveBoth(t, a, b, Offset(0, 1.25 * h));
        await moveBoth(t, a, b, Offset(0, 2.5 * h));
        expect(wheels(), isEmpty);
        await t.pump();
        expect(wheels().map((w) => w['lines']), [2]);
        // The half row left over and half a row more: one more line.
        await moveBoth(t, a, b, Offset(0, 3 * h));
        await t.pump();
        expect(wheels().map((w) => w['lines']), [2, 1]);
        expect(model.offset, 0);
        expect(find.byKey(const Key('term-latest')), findsNothing);
        await f1.up();
        await f2.up();
        await t.pump(const Duration(seconds: 5));
      });
    });

    testWidgets('the cell under the fingers is where it wheels', (t) async {
      await onIOS(() async {
        model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 100, limit: 2000, alt: true));
        await show(t);
        final m = painter(t).metrics;
        final g = gridAt(t);
        final f1 = await t.createGesture(kind: PointerDeviceKind.touch, pointer: 11);
        final f2 = await t.createGesture(kind: PointerDeviceKind.touch, pointer: 12);
        const a = Offset(100, 40), b = Offset(140, 40);
        await f1.down(origin(t) + a);
        await f2.down(origin(t) + b);
        final d = Offset(0, 2 * m.cellH);
        await moveBoth(t, a, b, d);
        await t.pump();
        final centre = (a + b) / 2 + d - g;
        expect(wheels().single,
            {'sid': 1, 'x': (centre.dx / m.cellW).floor(), 'y': (centre.dy / m.cellH).floor(), 'lines': 2});
        await f1.up();
        await f2.up();
        await t.pump(const Duration(seconds: 5));
        // Off the grid (below its 10 rows): the nearest cell on the screen.
        port.calls.clear();
        const c = Offset(500, 470), e = Offset(600, 470);
        await f1.down(origin(t) + c);
        await f2.down(origin(t) + e);
        await moveBoth(t, c, e, Offset(0, -2 * m.cellH));
        await t.pump();
        final off = (c + e) / 2 - Offset(0, 2 * m.cellH) - g;
        expect(off.dy / m.cellH, greaterThanOrEqualTo(10), reason: 'below the grid');
        expect(wheels().single,
            {'sid': 1, 'x': math.min(39, (off.dx / m.cellW).floor()), 'y': 9, 'lines': -2});
        await f1.up();
        await f2.up();
        await t.pump(const Duration(seconds: 5));
      });
    });

    testWidgets('a flick in the alternate screen keeps sending wheel', (t) async {
      await onIOS(() async {
        model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 200, limit: 2000, alt: true));
        await show(t);
        await flick(t);
        await t.pump();
        int sent() => wheels().fold(0, (n, w) => n + (w['lines'] as int));
        final lifted = wheels().length;
        expect(sent(), greaterThan(0));
        await t.pump(const Duration(milliseconds: 100));
        // A new screen from the program does not stop it.
        model.apply(scr([for (var i = 0; i < 10; i++) 'new $i'], rev: 2, hist: 200, limit: 2000, alt: true));
        for (var i = 0; i < 3; i++) {
          await t.pump(const Duration(milliseconds: 100));
        }
        expect(wheels().length, greaterThan(lifted + 2));
        expect(wheels().every((w) => (w['lines'] as int) > 0), isTrue);
        expect(model.offset, 0);
        expect(find.byKey(const Key('term-latest')), findsNothing);
        // It comes to rest by itself.
        await t.pump(const Duration(seconds: 5));
        final rest = wheels().length;
        await t.pump(const Duration(milliseconds: 100));
        expect(wheels().length, rest);
      });
    });

    testWidgets('leaving the alternate screen mid-flick stops it: no more wheel, no history scrolled', (t) async {
      await onIOS(() async {
        model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 200, limit: 2000, alt: true));
        await show(t);
        await flick(t);
        await t.pump();
        await t.pump(const Duration(milliseconds: 50));
        expect(wheels(), isNotEmpty);
        final sent = wheels().length;
        // The program quits: the shell's screen, with history to scroll.
        model.apply(scr([for (var i = 0; i < 10; i++) 'sh $i'], rev: 2, hist: 200, limit: 2000));
        for (var i = 0; i < 5; i++) {
          await t.pump(const Duration(milliseconds: 100));
        }
        expect(wheels().length, sent);
        expect(model.offset, 0);
        expect(find.byKey(const Key('term-latest')), findsNothing);
        // Back in a full-screen program: nothing resumes by itself.
        model.apply(scr([for (var i = 0; i < 10; i++) 'vi $i'], rev: 3, hist: 200, limit: 2000, alt: true));
        for (var i = 0; i < 5; i++) {
          await t.pump(const Duration(milliseconds: 100));
        }
        expect(wheels().length, sent);
      });
    });

    testWidgets('a new model mid-flick stops it: the other screen is not scrolled nor wheeled', (t) async {
      await onIOS(() async {
        model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 200, limit: 2000, alt: true));
        await show(t);
        await flick(t);
        await t.pump();
        await t.pump(const Duration(milliseconds: 50));
        expect(wheels(), isNotEmpty);
        final sent = wheels().length;
        // A reconnect: the session's model is a new one, on the main screen with history.
        final other = TermModel()..expect('%3');
        other.apply(scr([for (var i = 0; i < 10; i++) 'sh $i'], hist: 200, limit: 2000));
        port.models[1] = other;
        session.apply(WindowsEvent(1, [pane(3)]));
        for (var i = 0; i < 5; i++) {
          await t.pump(const Duration(milliseconds: 100));
        }
        expect(other.offset, 0);
        expect(wheels().length, sent);
        expect(find.byKey(const Key('term-latest')), findsNothing);
      });
    });

    testWidgets('each two-finger scroll starts clean: part rows do not carry into the next', (t) async {
      await onIOS(() async {
        model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 200, limit: 2000, alt: true));
        await show(t);
        final h = painter(t).metrics.cellH;
        final b = t.binding;
        // Down, moved 0.6 rows a second later, rested a second, lifted: no speed left to fling.
        Future<void> slow(Duration at) async {
          for (final p in [11, 12]) {
            b.handlePointerEvent(PointerDownEvent(
                pointer: p, kind: PointerDeviceKind.touch, position: Offset(p == 11 ? 300 : 400, 100), timeStamp: at));
          }
          for (final p in [11, 12]) {
            b.handlePointerEvent(PointerMoveEvent(
                pointer: p,
                kind: PointerDeviceKind.touch,
                position: Offset(p == 11 ? 300 : 400, 100 + 0.6 * h),
                timeStamp: at + const Duration(seconds: 1)));
          }
          await Future<void>.value();
          await t.pump();
          for (final p in [11, 12]) {
            b.handlePointerEvent(PointerUpEvent(
                pointer: p,
                kind: PointerDeviceKind.touch,
                position: Offset(p == 11 ? 300 : 400, 100 + 0.6 * h),
                timeStamp: at + const Duration(seconds: 2)));
          }
          await t.pump(const Duration(seconds: 1));
        }

        await slow(const Duration(seconds: 10));
        await slow(const Duration(seconds: 20));
        expect(wheels(), isEmpty);
      });
    });

    testWidgets('a new model mid-flick in a full-screen program sends it no wheel', (t) async {
      await onIOS(() async {
        model.apply(scr([for (var i = 0; i < 10; i++) 'row $i'], hist: 200, limit: 2000, alt: true));
        await show(t);
        await flick(t);
        await t.pump();
        await t.pump(const Duration(milliseconds: 50));
        final sent = wheels().length;
        expect(sent, greaterThan(0));
        final other = TermModel()..expect('%3');
        other.apply(scr([for (var i = 0; i < 10; i++) 'vi $i'], hist: 200, limit: 2000, alt: true));
        port.models[1] = other;
        session.apply(WindowsEvent(1, [pane(3)]));
        for (var i = 0; i < 5; i++) {
          await t.pump(const Duration(milliseconds: 100));
        }
        expect(wheels().length, sent);
      });
    });

    testWidgets('one finger held 150 ms then dragged still selects', (t) async {
      await onIOS(() async {
        model.apply(scr(['abcdefghij', 'klmnop'], cols: 10));
        await show(t);
        final g = await t.startGesture(cell(t, 0, 0), kind: PointerDeviceKind.touch);
        await t.pump(const Duration(milliseconds: 160));
        await g.moveTo(cell(t, 0, 2));
        await g.moveTo(cell(t, 0, 3));
        await g.up();
        await t.pump();
        expect(selectionText(painter(t).selection!, model.lineAt, model.wrappedAt), 'abcd');
      });
    });

    testWidgets('zoomed: a one-finger drag pans, never selects', (t) async {
      await onIOS(() async {
        model.apply(scr(lines, cols: cols));
        await show(t);
        await pinch(t);
        expect(session.zoomOf(3).z, 2.0);
        final before = gridAt(t);
        final g = await t.startGesture(origin(t) + const Offset(400, 240), kind: PointerDeviceKind.touch);
        await g.moveTo(origin(t) + const Offset(380, 225));
        await g.moveTo(origin(t) + const Offset(350, 200));
        await g.up();
        await t.pump();
        expect(gridAt(t), offsetMoreOrLessEquals(before + const Offset(-50, -40)));
        expect(painter(t).selection, isNull);
        expect(find.byKey(const Key('term-copy')), findsNothing);
      });
    });

    testWidgets('zoomed: hold 500 ms then drag selects', (t) async {
      await onIOS(() async {
        model.apply(scr(lines, cols: cols));
        await show(t);
        await pinch(t);
        expect(session.zoomOf(3).z, 2.0);
        final before = gridAt(t);
        final g = await t.startGesture(origin(t) + const Offset(400, 240), kind: PointerDeviceKind.touch);
        await t.pump(const Duration(milliseconds: 510));
        await g.moveTo(origin(t) + const Offset(450, 240));
        await g.moveTo(origin(t) + const Offset(500, 240));
        await g.up();
        await t.pump();
        expect(gridAt(t), before);
        expect(painter(t).selection, isNotNull);
        expect(find.byKey(const Key('term-copy')), findsOneWidget);
      });
    });

    testWidgets('zoomed: a tap hits the cell it shows', (t) async {
      await onIOS(() async {
        model.apply(scr(lines, cols: cols));
        await show(t);
        final base = painter(t).metrics;
        await pinch(t);
        // Pan, so the grid is no longer where 2x about the centre put it.
        final g = await t.startGesture(origin(t) + const Offset(400, 240), kind: PointerDeviceKind.touch);
        await g.moveTo(origin(t) + const Offset(440, 260));
        await g.moveTo(origin(t) + const Offset(470, 290));
        await g.up();
        await t.pump();

        // Where the cells are: the zoom's rect for the base grid, cut into cells at twice the font.
        final zoom = session.zoomOf(3);
        expect(zoom.z, 2.0);
        final fit = Rect.fromLTWH(0, 0, cols * base.cellW, rows * base.cellH);
        final zfit = zoom.zfit(fit, const Size(800, 480));
        final big = TermMetrics.measure(base.style.copyWith(fontSize: base.style.fontSize! * 2));
        const at = Offset(523, 311);
        final y = ((at.dy - zfit.top) / big.cellH).floor(), x = ((at.dx - zfit.left) / big.cellW).floor();
        // A word's cell, not a gap.
        expect(x % 4, isNot(3));

        // A double tap selects the word under it.
        final p = TestPointer(31, PointerDeviceKind.touch);
        await t.sendEventToBinding(p.down(origin(t) + at, timeStamp: const Duration(seconds: 10)));
        await t.sendEventToBinding(p.up(timeStamp: const Duration(seconds: 10, milliseconds: 40)));
        await t.pump();
        await t.sendEventToBinding(p.down(origin(t) + at, timeStamp: const Duration(seconds: 10, milliseconds: 200)));
        await t.sendEventToBinding(p.up(timeStamp: const Duration(seconds: 10, milliseconds: 240)));
        await t.pump();
        expect(selectionText(painter(t).selection!, model.lineAt, model.wrappedAt), word(y, x ~/ 4));
        await t.pump(const Duration(seconds: 2));
      });
    });

    testWidgets('zoomed: a drag above a grid shorter than the stage scrolls back', (t) async {
      await onIOS(() async {
        model.apply(scr(['r0', 'r1', 'r2', 'r3'], hist: 100, limit: 2000));
        await show(t);
        await wheel(t, -10);
        expect(model.offset, 10);
        await pinch(t);
        expect(session.zoomOf(3).z, 2.0);
        // Pan the 2x grid (4 rows, far shorter than the stage) down off the stage's top.
        final g = await t.startGesture(origin(t) + const Offset(400, 240), kind: PointerDeviceKind.touch);
        await g.moveTo(origin(t) + const Offset(400, 290));
        await g.moveTo(origin(t) + const Offset(400, 340));
        await g.up();
        await t.pump();
        final top = gridAt(t).dy;
        expect(top, greaterThan(60));
        // Held in the grid, then dragged above it (still on the stage): back into history, a row every 50 ms.
        final d = await t.startGesture(origin(t) + Offset(400, top + 20), kind: PointerDeviceKind.touch);
        await t.pump(const Duration(milliseconds: 510));
        await d.moveTo(origin(t) + Offset(400, top - 10));
        await d.moveTo(origin(t) + Offset(400, top - 40));
        await t.pump(const Duration(milliseconds: 120));
        await d.up();
        await t.pump();
        expect(model.offset, greaterThan(10));
      });
    });

    testWidgets('zoomed: the grid drawn is exactly the zoom rect', (t) async {
      await onIOS(() async {
        // A pane laid out small: its font is not whole, its cells are rounded up.
        final big = [for (var i = 0; i < 60; i++) 'r$i'];
        model.apply(scr(big, cols: 110));
        await show(t, w: 600, h: 400);
        final base = painter(t).metrics;
        expect(base.cellH, isNot(base.style.fontSize));
        await pinch(t, at: const Offset(300, 200), to: 250);
        final zoom = session.zoomOf(3);
        expect(zoom.z, 2.5);
        final zfit = zoom.zfit(Rect.fromLTWH(0, 0, 110 * base.cellW, 60 * base.cellH), const Size(600, 400));
        final m = painter(t).metrics;
        expect(60 * m.cellH, moreOrLessEquals(zfit.height));
        expect(110 * m.cellW, moreOrLessEquals(zfit.width));
        expect(gridAt(t), offsetMoreOrLessEquals(zfit.topLeft));
      });
    });

    testWidgets('zooming never changes the requested rows and columns', (t) async {
      await onIOS(() async {
        model.apply(scr(lines, cols: cols));
        await show(t);
        await t.pump(const Duration(milliseconds: 400));
        final asked = views();
        expect(asked, isNotEmpty);
        final fitted = painter(t).metrics.style.fontSize!;
        await pinch(t, to: 300);
        expect(session.zoomOf(3).z, 3.0);
        expect(painter(t).metrics.style.fontSize, closeTo(3 * fitted, 1e-9));
        await t.pump(const Duration(milliseconds: 400));
        expect(views(), asked);
      });
    });
  });
}
