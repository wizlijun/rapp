// The maze UI fixes (maze-ui task, 2026-12-21), for a person to look at. Not part of the suite:
//   RAPP_MAZE_UI_SHOTS=<dir> flutter test test/ui/maze_ui_shots_test.dart
// Writes the dream window dialog (02:59 kept as it is), 全景 in 自由区 with the 畅想家 button outlined, the 畅想家
// picker, and the phone's 项目经理 page with its 自由区 row.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_settings_model.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/project_pm_page.dart';
import 'package:rapp/phone/widgets.dart' show PhonePage;
import 'package:rapp/platform_caps.dart';
import 'package:rapp/project_pm_model.dart';
import 'package:rapp/ui/gardener_pm.dart';
import 'package:rapp/ui/host_settings_page.dart' show HostMazeBlock;
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/workspace_store.dart' show AppRef, Project;

import '../fakes.dart';
import 'host_settings_page_test.dart' show hostConfig;
import 'project_pm_test.dart' show FakeCenter, FakeLogic, info;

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
  final dir = Platform.environment['RAPP_MAZE_UI_SHOTS'];
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';
  const theme = RappTheme.matrix;

  setUpAll(() async {
    if (dir == null) return;
    Directory(dir).createSync(recursive: true);
    await _font('JetBrains Mono', ['assets/fonts/JetBrainsMonoNL-Regular.ttf', 'assets/fonts/JetBrainsMonoNL-Bold.ttf']);
    await _font('Inter', ['/System/Library/Fonts/SFNS.ttf']);
    for (final (f, p) in [
      ('PingFang SC', '/System/Library/Fonts/STHeiti Medium.ttc'),
      ('Hiragino Sans GB', '/System/Library/Fonts/Hiragino Sans GB.ttc'),
      ('SF Mono', '/System/Library/Fonts/STHeiti Medium.ttc'),
      ('Menlo', '/System/Library/Fonts/STHeiti Medium.ttc'),
      ('monospace', '/System/Library/Fonts/Hiragino Sans GB.ttc'),
      ('.SF UI Text', '/System/Library/Fonts/STHeiti Medium.ttc'),
      ('.SF UI Display', '/System/Library/Fonts/STHeiti Medium.ttc'),
      ('Roboto', '/System/Library/Fonts/STHeiti Medium.ttc'),
    ]) {
      await _font(f, [p]);
    }
    await _font('MaterialIcons', ['$flutterRoot/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf']);
  });

  Future<void> size(WidgetTester tester, Size s) async {
    await tester.binding.setSurfaceSize(s);
    tester.view.physicalSize = s;
    tester.view.devicePixelRatio = 1;
    addTearDown(() async {
      tester.view.resetPhysicalSize();
      tester.view.resetDevicePixelRatio();
      await tester.binding.setSurfaceSize(null);
    });
  }

  Future<void> capture(WidgetTester tester, GlobalKey key, String name) async {
    expect(tester.takeException(), isNull, reason: name);
    final boundary = key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: 2);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$dir/$name.png').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  // The boundary holds the whole app, so dialogs (in its overlay) are in the picture.
  Widget app(GlobalKey key, Widget home) => RepaintBoundary(
        key: key,
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: themeDataFor(theme, platform: TargetPlatform.macOS),
          home: Scaffold(body: home),
        ),
      );

  ProjectPms pms(FakeCenter center) =>
      ProjectPms(center: () => center, whyNot: () => PmBlock.noCenter, logic: () => FakeLogic(), own: () => '250068177');

  testWidgets('1 dream window dialog', skip: dir == null, (tester) async {
    await size(tester, const Size(560, 520));
    final d = HostSettingsDraft({'dir': '/h', 'start': ['claude'], 'name': 'Host', 'patrol': true}, 3, hostConfig(), 'r1')
      ..dream = (start: '02:59', end: '10:00', adapt: true);
    final key = GlobalKey();
    await tester.pumpWidget(app(key, Align(alignment: Alignment.topCenter, child: SizedBox(width: 480, child: HostMazeBlock(d: d, hasRole: true)))));
    await tester.tap(find.byKey(const Key('host-row-maze-dream')));
    await tester.pumpAndSettle();
    await capture(tester, key, '1-dream-dialog');
  });

  testWidgets('2 全景 in 自由区, the 畅想家 button', skip: dir == null, (tester) async {
    final saved = caps;
    addTearDown(() => caps = saved);
    caps = PlatformCaps.forOs('macos');
    final tmp = Directory.systemTemp.createTempSync('maze_ui_shots');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final t = FakeTransport();
    t.onSend = (m) {
      if (m['cmd'] == 'hosts') {
        t.emit({'event': 'hosts', 'req': m['req'], 'hosts': [for (var i = 1; i <= 2; i++) {'id': 'm$i', 'name': '电脑$i'}]});
      } else if (m['cmd'] == 'apps') {
        t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
      }
    };
    final s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs());
    addTearDown(s.dispose);
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await Future<void>.delayed(Duration.zero);
      }
    });
    final p = s.createProject('rapp')!;
    s.addMember(p.id, const AppRef('m1', 'app0', '应用0'));
    s.switchFreeZone();
    if (!s.overview) s.toggleOverview();
    const sz = Size(1280, 800);
    await size(tester, sz);
    final key = GlobalKey();
    Widget page(Rect? mark) => app(
          key,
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
                  child: const Text('自由区的「项目」块：右上角是「畅想家」（这里没接中心服务，所以只写名字）',
                      style: TextStyle(color: Colors.white, fontSize: 12)),
                ),
              ),
            ],
          ]),
        );
    await tester.pumpWidget(page(null));
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 300)));
    await tester.pump(const Duration(milliseconds: 1200));
    expect(find.byKey(const Key('count-gardener')), findsOneWidget);
    final mark = tester.getRect(find.byKey(const Key('count-project')));
    await tester.pumpWidget(page(mark));
    await tester.pump();
    await capture(tester, key, '2-free-zone-button');
  });

  testWidgets('3 the 畅想家 picker', skip: dir == null, (tester) async {
    await size(tester, const Size(640, 560));
    final center = FakeCenter()..data = {
      'v': 1,
      'projects': <String, Object?>{},
      'free': {'gardener': '537063009'},
    };
    final m = pms(center);
    await tester.runAsync(m.refresh);
    final key = GlobalKey();
    await tester.pumpWidget(app(key, Center(child: GardenerChip(pms: m, info: info))));
    await tester.tap(find.byKey(const Key('count-gardener')));
    await tester.pump();
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
    await tester.pumpAndSettle();
    expect(find.text('自由区的畅想家'), findsOneWidget);
    await capture(tester, key, '3-gardener-dialog');
  });

  testWidgets('4 the phone 项目经理 page', skip: dir == null, (tester) async {
    await size(tester, const Size(390, 844));
    final center = FakeCenter()..data = {
      'v': 1,
      'projects': {
        'p1': {'pm': '250068177'},
        'p2': <String, Object?>{},
      },
      'free': {'gardener': '250068177'},
    };
    final m = pms(center);
    await tester.runAsync(m.refresh);
    final key = GlobalKey();
    await tester.pumpWidget(app(
      key,
      PhonePage(
        title: '项目经理',
        onBack: () {},
        child: ProjectPmList(pms: m, projects: [Project('p1', 'rapp'), Project('p2', 'hemory')], info: info),
      ),
    ));
    await tester.pump();
    await capture(tester, key, '4-phone-pm-page');
  });
}
