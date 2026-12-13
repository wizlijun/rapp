// The overview for a person to look at: every theme at four widths (Duo landscape 951, Duo portrait 669, iPad
// landscape 1194, Mac 1700), project row at the bottom (default) and above the wall (projectsFirst). Started for
// SF-261213-05, widened to every theme for SF-261213-12. Not part of the suite:
//   RAPP_OVERVIEW_SHOTS=<dir> flutter test test/ui/overview_shots_test.dart
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/workspace_store.dart' show AppRef;

import '../fakes.dart';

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
  final dir = Platform.environment['RAPP_OVERVIEW_SHOTS'];
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';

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

  testWidgets('shots', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    final tmp = Directory.systemTemp.createTempSync('overview_shots');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final t = FakeTransport();
    var sid = 0;
    t.onSend = (m) {
      if (m['cmd'] == 'hosts') {
        t.emit({
          'event': 'hosts',
          'req': m['req'],
          'hosts': [for (var i = 1; i <= 3; i++) {'id': 'm$i', 'name': '电脑$i'}],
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
      for (var h = 1; h <= 3; h++) {
        for (var k = 0; k < 3; k++) {
          s.openOrSwitch('m$h', 'app$k', '应用$k');
          await flush();
        }
      }
    });
    for (final (i, name) in ['写周报', '发版', '网站', '安卓'].indexed) {
      final p = s.createProject(name)!;
      s.addMember(p.id, AppRef('m${i % 3 + 1}', 'app0', '应用0'));
    }
    s.toggleOverview();
    for (final theme in themeOrder) {
    final data = themeDataFor(theme, platform: TargetPlatform.macOS);
    for (final (name, size) in [
      ('duo-landscape-951', const Size(951, 669)),
      ('duo-portrait-669', const Size(669, 951)),
      ('ipad-landscape-1194', const Size(1194, 834)),
      ('mac-1700', const Size(1700, 1000)),
    ]) {
      for (final first in FirstLayer.values) {
        s.setFirst(first);
        await tester.binding.setSurfaceSize(size);
        tester.view.physicalSize = size;
        tester.view.devicePixelRatio = 1;
        final key = GlobalKey();
        await tester.pumpWidget(MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: data,
          home: Scaffold(
            body: RepaintBoundary(
              key: key,
              child: SizedBox(width: size.width, height: size.height, child: Overview(state: s)),
            ),
          ),
        ));
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 300)));
        await tester.pump(const Duration(milliseconds: 1200));
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 300)));
        await tester.pump();
        expect(tester.takeException(), isNull, reason: '$name $first');
        final boundary = key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
        await tester.runAsync(() async {
          final image = await boundary.toImage(pixelRatio: 1);
          final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
          final mode = first == FirstLayer.project ? 'projects-first' : 'projects-bottom';
          File('$dir/${themeLabel(theme).toLowerCase()}-$name-$mode.png').writeAsBytesSync(bytes!.buffer.asUint8List());
        });
      }
    }
    }
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
    await tester.binding.setSurfaceSize(null);
  });
}