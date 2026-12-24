// A canvas in a computer's main area (canvas-top): one bar at the top, as high as the phone's, with the canvas's
// name, where the picture comes from in small type under it, and the window's panel, 需要你 and fullscreen. The strip
// of its own is gone; what needs saying (an old picture, an example) says it in the bar.
//
// RAPP_CANVAS_SHOTS=<dir> [RAPP_CANVAS_SHOT_TAG=before|after] flutter test test/canvas/canvas_top_test.dart
// also writes the window at 1280×800 as <dir>/canvas-top-<tag>-1280.png (and the stale picture at -stale-).
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_link.dart' show CanvasFail;
import 'package:rapp/platform_caps.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/fullscreen.dart';
import 'package:rapp/ui/main_window.dart';
import 'package:rapp/ui/top_bar.dart';
import 'package:rapp/ui/tokens.dart';

import 'page_rig.dart';

class _Fs implements FullscreenControl {
  @override
  Stream<bool> get changes => const Stream.empty();
  @override
  Future<bool> isFullScreen() async => false;
  @override
  Future<void> setFullScreen(bool v) async {}
}

Future<void> _font(String family, List<String> paths) async {
  final have = [for (final p in paths) if (File(p).existsSync()) p];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final p in have) {
    l.addFont(File(p).readAsBytes().then(ByteData.sublistView));
  }
  await l.load();
}

void main() {
  final shots = Platform.environment['RAPP_CANVAS_SHOTS'];
  final tag = Platform.environment['RAPP_CANVAS_SHOT_TAG'] ?? 'after';
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';
  late PlatformCaps saved;

  setUpAll(() async {
    if (shots == null) return;
    await _font('JetBrains Mono', ['assets/fonts/JetBrainsMonoNL-Regular.ttf', 'assets/fonts/JetBrainsMonoNL-Bold.ttf']);
    await _font('Inter', ['/System/Library/Fonts/SFNS.ttf']);
    // As canvas_entry_shots_test: the Chinese faces stand in for the monospace ones, which have no Chinese.
    for (final (f, p) in [
      ('PingFang SC', '/System/Library/Fonts/STHeiti Medium.ttc'),
      ('Hiragino Sans GB', '/System/Library/Fonts/Hiragino Sans GB.ttc'),
      ('SF Mono', '/System/Library/Fonts/STHeiti Medium.ttc'),
      ('Menlo', '/System/Library/Fonts/STHeiti Medium.ttc'),
      ('monospace', '/System/Library/Fonts/Hiragino Sans GB.ttc'),
    ]) {
      await _font(f, [p]);
    }
    await _font('MaterialIcons', ['$flutterRoot/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf']);
  });
  setUp(() {
    saved = caps;
    caps = PlatformCaps.forOs('macos');
  });
  tearDown(() => caps = saved);

  final shotKey = GlobalKey();

  /// The main window with [r]'s canvas in its main area, [size] wide and high.
  Future<void> pumpWindow(WidgetTester t, PageRig r, {Size size = const Size(1280, 800)}) async {
    t.view.physicalSize = size;
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.resetPhysicalSize);
    addTearDown(t.view.resetDevicePixelRatio);
    r.state.canvas = r.controller;
    r.state.canvasShown = true;
    await t.pumpWidget(MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: themeDataFor(RappTheme.matrix, platform: TargetPlatform.macOS),
      builder: (context, c) => MediaQuery(data: MediaQuery.of(context).copyWith(disableAnimations: true), child: c!),
      home: RepaintBoundary(
        key: shotKey,
        child: MainWindow(
          state: r.state,
          monitor: ServiceMonitor(readToken: () async => null),
          control: null,
          fullscreen: _Fs(),
        ),
      ),
    ));
    await t.pump();
    await t.pump();
  }

  Future<void> capture(WidgetTester t, String name) async {
    if (shots == null) return;
    Directory(shots).createSync(recursive: true);
    final boundary = shotKey.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await t.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: 1);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$shots/canvas-top-$tag-$name.png').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  Future<void> down(WidgetTester t, PageRig r) async {
    await t.pumpWidget(const SizedBox());
    r.state.canvas = null;
    r.state.canvasShown = false;
    await r.down(t);
  }

  Finder inBar(Finder f) => find.descendant(of: find.byKey(const Key('canvas-bar')), matching: f);

  testWidgets('one bar at the top, as high as the phone\'s; where the picture comes from is small type in it', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpWindow(t, r);
    await capture(t, '1280');
    // The window's own bar is not there while the canvas is: the canvas's bar is the only one.
    expect(find.byType(TopBar), findsNothing);
    final bar = find.byKey(const Key('canvas-bar'));
    expect(bar, findsOneWidget);
    expect(t.getSize(bar).height, topBarHeight);
    expect(t.getTopLeft(bar).dy, 0);
    // Right under it, the canvas: no strip between.
    expect(t.getTopLeft(find.byKey(const Key('fake-pane'))).dy, t.getBottomLeft(bar).dy);
    expect(find.byKey(const Key('canvas-strip')), findsNothing);
    // 画面来自: under the name, muted, in the bar.
    final source = inBar(find.byKey(const Key('canvas-source')));
    expect(source, findsOneWidget);
    expect(t.widget<Text>(source).data, 'rapp 的画布 · 画面来自 mini-mac');
    expect(t.widget<Text>(source).style?.color, tokensFor(RappTheme.matrix).muted);
    // What the window's bar had that still matters here: the panel, fullscreen; and the canvas's own buttons.
    for (final k in ['panel-button', 'fullscreen-button', 'canvas-back', 'doc-fit', 'canvas-more', 'canvas-switch']) {
      expect(inBar(find.byKey(Key(k))), findsOneWidget, reason: k);
    }
    await t.tap(inBar(find.byKey(const Key('panel-button'))));
    await t.pump();
    expect(r.state.panel, isNotNull);
    await down(t, r);
  });

  testWidgets('an old picture says so in the bar, not on a line of its own', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpWindow(t, r);
    r.link.filesFail['d1'] = const CanvasFail('offline');
    await t.pump(const Duration(seconds: 4));
    await r.settle(t);
    final strip = inBar(find.byKey(const Key('canvas-strip')));
    expect(strip, findsOneWidget);
    final text = t.widget<Text>(strip);
    expect(text.data, matches(RegExp(r'^mini-mac 不在线，这是 \d\d:\d\d 的样子$')));
    expect(text.style?.color, tokensFor(RappTheme.matrix).attention);
    expect(find.byKey(const Key('canvas-source')), findsNothing);
    final bar = find.byKey(const Key('canvas-bar'));
    expect(t.getSize(bar).height, topBarHeight);
    expect(t.getTopLeft(find.byKey(const Key('fake-pane'))).dy, t.getBottomLeft(bar).dy);
    await capture(t, 'stale-1280');
    await down(t, r);
  });

  testWidgets('the repo on this computer: nothing under the name', (t) async {
    final r = PageRig();
    r.link.localId = 'd1';
    await r.open(t);
    await pumpWindow(t, r);
    expect(find.byKey(const Key('canvas-source')), findsNothing);
    expect(find.byKey(const Key('canvas-strip')), findsNothing);
    await down(t, r);
  });

  testWidgets('an example says so in the bar, with the way back to the list', (t) async {
    final r = PageRig(canvases: const []);
    await r.open(t);
    await pumpWindow(t, r);
    await t.tap(find.byKey(const Key('canvas-example-board')));
    await t.pump();
    await t.pump();
    expect(inBar(find.byKey(const Key('canvas-example-strip'))), findsOneWidget);
    expect(inBar(find.text('示例：不是 rapp 的数据，只在这台设备上')), findsOneWidget);
    final bar = find.byKey(const Key('canvas-bar'));
    expect(t.getTopLeft(find.byKey(const Key('fake-pane'))).dy, t.getBottomLeft(bar).dy);
    await t.tap(inBar(find.byKey(const Key('canvas-example-back'))));
    await t.pump();
    expect(r.controller.example, isNull);
    await down(t, r);
  });

  testWidgets('a narrow window keeps the bar in one row', (t) async {
    for (final w in [320.0, 420.0, 700.0]) {
      final r = PageRig();
      await r.open(t);
      await pumpWindow(t, r, size: Size(w, 700));
      expect(t.takeException(), isNull, reason: '$w');
      expect(t.getSize(find.byKey(const Key('canvas-bar'))).height, topBarHeight, reason: '$w');
      expect(find.byKey(const Key('canvas-back')), findsOneWidget, reason: '$w');
      expect(find.byKey(const Key('canvas-more')), findsOneWidget, reason: '$w');
      await down(t, r);
    }
  });

  testWidgets('back from the canvas: the window\'s bar again', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpWindow(t, r);
    expect(find.byType(TopBar), findsNothing);
    r.state.canvasShown = false;
    r.state.notifyListeners();
    await t.pump();
    expect(find.byType(TopBar), findsOneWidget);
    expect(find.byKey(const Key('canvas-bar')), findsNothing);
    await down(t, r);
  });
}
