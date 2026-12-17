// A look at 项目经理 for the owner (ctx-project-pm; no mock): the line on a project's card in the side panel's 项目 tab,
// its states (set, none, offline, no Host on duty), the picker, a refusal in it, and why it cannot be set without a
// center service; at desktop width and on a phone. Not part of the suite:
// RAPP_PM_SHOTS=<dir> flutter test test/ui/project_pm_shots_test.dart writes the PNGs there.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/project_pm_model.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/project_pm.dart';
import 'package:rapp/ui/projects_tab.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import 'project_pm_test.dart' show FakeCenter, FakeLogic, info;

Future<void> _font(String family, List<String> paths) async {
  final have = [
    for (final p in paths)
      if (File(p).existsSync()) p,
  ];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final p in have) {
    l.addFont(File(p).readAsBytes().then(ByteData.sublistView));
  }
  await l.load();
}

void main() {
  final dir = Platform.environment['RAPP_PM_SHOTS'];
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';
  const theme = RappTheme.matrix;

  setUpAll(() async {
    if (dir == null) return;
    await _font('JetBrains Mono', [
      'assets/fonts/JetBrainsMonoNL-Regular.ttf',
      'assets/fonts/JetBrainsMonoNL-Bold.ttf',
    ]);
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

  final shot = GlobalKey();

  Future<void> app(
    WidgetTester tester,
    Size size,
    Widget home, {
    TargetPlatform platform = TargetPlatform.macOS,
  }) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      RepaintBoundary(
        key: shot,
        child: MaterialApp(
          key: UniqueKey(),
          debugShowCheckedModeBanner: false,
          theme: themeDataFor(theme, textSize: 15, platform: platform),
          home: home,
        ),
      ),
    );
    await tester.pump();
  }

  Future<void> save(WidgetTester tester, String name) async {
    await tester.pump(const Duration(milliseconds: 400));
    expect(tester.takeException(), isNull, reason: name);
    final boundary = shot.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage();
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$dir/$name').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  /// Four projects, one for each state of the line.
  FakeCenter fourStates() => FakeCenter()
    ..data = {
      'v': 1,
      'projects': {
        'p1': {'repo': 'git@x:rapp', 'pm': '250068177'},
        'p2': {'repo': 'git@x:hemory', 'pm': '537063009'},
        'p3': {'pm': '811111111'},
        'p4': {'repo': 'git@x:notemd'},
      },
    };

  ProjectPms model(FakeCenter? c) =>
      ProjectPms(center: () => c, whyNot: () => PmBlock.noCenter, logic: () => FakeLogic(), own: () => '250068177');

  Widget states(ProjectPms m, {double? minHeight, double width = 520}) {
    const names = {'p1': 'rapp', 'p2': 'hemory', 'p3': '写周报', 'p4': 'notemd'};
    return Builder(
      builder: (context) {
        final t = RappTokens.of(context);
        return Scaffold(
          backgroundColor: t.bg,
          body: SafeArea(
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: SizedBox(
                width: width,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    for (final e in names.entries) ...[
                      Text(
                        e.value,
                        style: TextStyle(color: t.text, fontWeight: FontWeight.w600),
                      ),
                      ProjectPmLine(pms: m, project: e.key, projectName: e.value, info: info, minHeight: minHeight),
                      const SizedBox(height: 12),
                    ],
                  ],
                ),
              ),
            ),
          ),
        );
      },
    );
  }

  Future<void> openPicker(WidgetTester tester, String project) async {
    await tester.tap(find.byKey(Key('pm-line-$project')));
    await tester.pump();
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
    await tester.pumpAndSettle();
  }

  testWidgets('项目经理 shots', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    for (final (where, size, platform, tall) in const [
      ('desktop', Size(1440, 900), TargetPlatform.macOS, false),
      ('phone', Size(390, 844), TargetPlatform.iOS, true),
    ]) {
      final c = fourStates();
      final m = model(c);
      await app(
        tester,
        size,
        states(m, minHeight: tall ? 56 : null, width: tall ? 358 : 520),
        platform: platform,
      );
      await tester.runAsync(m.refresh);
      await tester.pump();
      await save(tester, 'pm-states-$where.png');
      await openPicker(tester, 'p4');
      await save(tester, 'pm-picker-$where.png');
      // The key's list changed after it was shown: the shared rule says no, and it stays open.
      c.keyDevices = {'537063009'};
      await tester.tap(find.byKey(const Key('pm-option-811111111')));
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
      await tester.pumpAndSettle();
      await save(tester, 'pm-refused-$where.png');
      await tester.tap(find.byKey(const Key('pm-close')));
      await tester.pumpAndSettle();
      await openPicker(tester, 'p1');
      await save(tester, 'pm-picker-set-$where.png');

      final none = model(null);
      await app(
        tester,
        size,
        states(none, minHeight: tall ? 56 : null, width: tall ? 358 : 520),
        platform: platform,
      );
      await tester.runAsync(none.refresh);
      await tester.pump();
      await openPicker(tester, 'p1');
      await save(tester, 'pm-no-center-$where.png');
    }
  });

  testWidgets('项目经理 on the project card', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    late MainState s;
    late Directory tmp;
    await tester.runAsync(() async {
      tmp = Directory.systemTemp.createTempSync('pm_shots');
      final t = FakeTransport();
      t.onSend = (cmd) {
        if (cmd['cmd'] == 'hosts') t.emit({'event': 'hosts', 'req': cmd['req'], 'hosts': <Object>[]});
      };
      s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs());
      await Future<void>.delayed(Duration.zero);
    });
    addTearDown(() {
      s.dispose();
      tmp.deleteSync(recursive: true);
    });
    s.createProject('rapp');
    await app(
      tester,
      const Size(760, 600),
      Builder(
        builder: (context) => Scaffold(
          backgroundColor: RappTokens.of(context).bg,
          body: SizedBox(width: 720, child: ProjectsTab(state: s)),
        ),
      ),
    );
    await tester.pump();
    await save(tester, 'pm-card-desktop.png');
  });
}
