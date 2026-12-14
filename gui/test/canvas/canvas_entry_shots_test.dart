// The canvas entry on the 项目 block and the example canvases, for a person to look at (SF-261214-05). Not part of the
// suite:
//   RAPP_CANVAS_SHOTS=<dir> flutter test test/canvas/canvas_entry_shots_test.dart
// Writes the overview of a project at 1280 and 390 wide with the 项目 block outlined, the canvas page with the three
// examples (computer and phone), an example opened (the page's frame; the picture itself is drawn by the web page, so
// each example's scene and the page's colours are written as JSON for gui/assets/pages/canvas to draw).
import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_examples.dart';
import 'package:rapp/canvas/canvas_page.dart';
import 'package:rapp/canvas/canvas_pane.dart' show canvasTheme;
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/workspace_store.dart' show AppRef, Project;

import '../fakes.dart';
import 'page_rig.dart';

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
  final dir = Platform.environment['RAPP_CANVAS_SHOTS'];
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';
  const theme = RappTheme.matrix;

  setUpAll(() async {
    if (dir == null) return;
    await _font('JetBrains Mono', ['assets/fonts/JetBrainsMonoNL-Regular.ttf', 'assets/fonts/JetBrainsMonoNL-Bold.ttf']);
    await _font('Inter', ['/System/Library/Fonts/SFNS.ttf']);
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

  Future<void> size(WidgetTester tester, Size s) async {
    await tester.binding.setSurfaceSize(s);
    tester.view.physicalSize = s;
    tester.view.devicePixelRatio = 1;
  }

  Future<void> capture(WidgetTester tester, GlobalKey key, String name) async {
    final boundary = key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: 1);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$dir/$name.png').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  Widget app(GlobalKey key, Size s, Widget child) => MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: themeDataFor(theme, platform: TargetPlatform.macOS),
        home: Scaffold(
          body: RepaintBoundary(key: key, child: SizedBox(width: s.width, height: s.height, child: child)),
        ),
      );

  testWidgets('overview', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    final saved = caps;
    addTearDown(() => caps = saved);
    caps = PlatformCaps.forOs('macos');
    final tmp = Directory.systemTemp.createTempSync('canvas_entry_shots');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final t = FakeTransport();
    var sid = 0;
    t.onSend = (m) {
      if (m['cmd'] == 'hosts') {
        t.emit({
          'event': 'hosts',
          'req': m['req'],
          'hosts': [for (var i = 1; i <= 2; i++) {'id': 'm$i', 'name': '电脑$i'}],
        });
      } else if (m['cmd'] == 'apps') {
        t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
      } else if (m['cmd'] == 'open') {
        t.emit({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'req': m['req']});
      }
    };
    final s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs());
    addTearDown(s.dispose);
    Future<void> flush() async {
      for (var i = 0; i < 4; i++) {
        await Future<void>.delayed(Duration.zero);
      }
    }

    await tester.runAsync(() async {
      await flush();
      await flush();
      for (var h = 1; h <= 2; h++) {
        s.openOrSwitch('m$h', 'app0', '应用0');
        await flush();
      }
    });
    final p = s.createProject('rapp')!;
    s.addMember(p.id, const AppRef('m1', 'app0', '应用0'));
    s.switchProject(p.id);
    s.toggleOverview();
    for (final (name, sz) in [('overview-1280', const Size(1280, 800)), ('overview-390', const Size(390, 844))]) {
      await size(tester, sz);
      final key = GlobalKey();
      Widget page(Rect? mark) => app(
            key,
            sz,
            Stack(children: [
              Positioned.fill(child: Overview(state: s)),
              if (mark != null) ...[
                Positioned.fromRect(
                  rect: mark.inflate(3),
                  child: IgnorePointer(
                    child: DecoratedBox(decoration: BoxDecoration(border: Border.all(color: Colors.red, width: 3))),
                  ),
                ),
                Positioned(
                  left: mark.left,
                  top: mark.bottom + 6,
                  child: Container(
                    color: Colors.red,
                    padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                    child: const Text('左上角：「项目」卡片，右上角是新加的「画布」', style: TextStyle(color: Colors.white, fontSize: 12)),
                  ),
                ),
              ],
            ]),
          );
      await tester.pumpWidget(page(null));
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 300)));
      await tester.pump(const Duration(milliseconds: 1200));
      final mark = tester.getRect(find.byKey(const Key('count-project')));
      await tester.pumpWidget(page(mark));
      await tester.pump();
      expect(tester.takeException(), isNull, reason: name);
      await capture(tester, key, name);
    }
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
    await tester.binding.setSurfaceSize(null);
  });

  testWidgets('canvas page with the examples', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    for (final (name, sz, host, touch) in [
      ('examples-1280', const Size(1280, 800), CanvasHost.embedded, false),
      ('examples-390', const Size(390, 844), CanvasHost.browser, true),
    ]) {
      await size(tester, sz);
      final r = PageRig(canvases: const []);
      await r.open(tester, drag: !touch, touch: touch);
      final key = GlobalKey();
      await tester.pumpWidget(app(
          key,
          sz,
          CanvasPage(state: r.state, controller: r.controller, host: host, onEnter: (_, _, _, _) {}, onBack: () {})));
      await tester.pump();
      expect(tester.takeException(), isNull, reason: name);
      await capture(tester, key, name);
      if (!touch) {
        await tester.tap(find.byKey(const Key('canvas-example-board')));
        await tester.pump();
        await tester.pump();
        await capture(tester, key, 'example-open-frame-1280');
        final colours = canvasTheme(RappTokens.of(tester.element(find.byType(CanvasPage))));
        File('$dir/theme.json').writeAsStringSync(jsonEncode(colours));
      }
      await r.down(tester);
    }
    final now = DateTime.now();
    for (final e in canvasExamples) {
      File('$dir/example-${e.id}.scene.json')
          .writeAsStringSync(jsonEncode(exampleScene(e.id, project: Project('p', 'rapp'), now: now)));
    }
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
    await tester.binding.setSurfaceSize(null);
  });
}
