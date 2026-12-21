// Who runs the project, large on 全景's 项目 block (SF-261221-01), for a person to look at. Not part of the suite:
//   RAPP_PM_BLOCK_SHOTS=<dir> flutter test test/ui/pm_block_shots_test.dart
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/workspace_store.dart' show AppRef;

import '../fakes.dart';
import 'pm_center.dart';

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
  final dir = Platform.environment['RAPP_PM_BLOCK_SHOTS'];
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';

  setUpAll(() async {
    if (dir == null) return;
    Directory(dir).createSync(recursive: true);
    await _font('JetBrains Mono', ['assets/fonts/JetBrainsMonoNL-Regular.ttf', 'assets/fonts/JetBrainsMonoNL-Bold.ttf']);
    await _font('Inter', ['/System/Library/Fonts/SFNS.ttf']);
    for (final f in ['PingFang SC', 'SF Mono', 'Menlo', '.SF UI Text', '.SF UI Display', 'Roboto']) {
      await _font(f, ['/System/Library/Fonts/STHeiti Medium.ttc']);
    }
    for (final f in ['Hiragino Sans GB', 'monospace']) {
      await _font(f, ['/System/Library/Fonts/Hiragino Sans GB.ttc']);
    }
    await _font('MaterialIcons', ['$flutterRoot/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf']);
  });

  Map<String, Object?> pm(String project, String device) => {
    'v': 1,
    'projects': {
      project: {'pm': device},
    },
    'free': {'gardener': 'm1'},
  };

  for (final (name, width, language, free, doc) in <(String, double, String, bool, Map<String, Object?> Function(String))>[
    ('1-project', 1280, 'zh', false, (p) => pm(p, 'm1')),
    ('2-free-zone', 1280, 'zh', true, (p) => pm(p, 'm1')),
    ('3-none', 1280, 'zh', false, (_) => {'v': 1, 'projects': <String, Object?>{}}),
    ('4-no-host', 1280, 'zh', false, (p) => pm(p, 'm2')),
    ('5-english', 1280, 'en', false, (p) => pm(p, 'm1')),
    ('6-japanese', 1280, 'ja', false, (p) => pm(p, 'm1')),
    ('7-phone-width', 390, 'zh', false, (p) => pm(p, 'm1')),
  ]) {
    testWidgets(name, skip: dir == null, (tester) async {
      final saved = caps;
      addTearDown(() => caps = saved);
      caps = PlatformCaps.forOs('macos');
      final tmp = Directory.systemTemp.createTempSync('pm_block_shots');
      addTearDown(() => tmp.deleteSync(recursive: true));
      final t = FakeTransport();
      t.onSend = (m) {
        if (m['cmd'] == 'hosts') {
          t.emit({
            'event': 'hosts',
            'req': m['req'],
            'hosts': [
              {'id': 'm1', 'name': 'Bruce的Mac'},
              {'id': 'm2', 'name': '书房 mini'},
            ],
          });
        } else if (m['cmd'] == 'apps') {
          t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
        }
      };
      answerPms(t);
      final sync = PmSync(tmp.path);
      addTearDown(sync.dispose);
      final s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), stateSync: sync);
      addTearDown(s.dispose);
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 50)));
      hostOnDuty(s, 'm1', '森·太一');
      final p = s.createProject('rapp')!;
      s.addMember(p.id, const AppRef('m1', 'app0', '应用0'));
      sync.pmLink.doc = doc(p.id);
      free ? s.switchFreeZone() : s.switchProject(p.id);
      if (!s.overview) s.toggleOverview();
      final size = Size(width, 320);
      await tester.binding.setSurfaceSize(size);
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      addTearDown(() async {
        tester.view.reset();
        await tester.binding.setSurfaceSize(null);
      });
      final key = GlobalKey();
      await tester.pumpWidget(RepaintBoundary(
        key: key,
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          localizationsDelegates: l10nDelegates,
          supportedLocales: supportedLocales,
          locale: Locale(language),
          theme: themeDataFor(RappTheme.matrix, platform: TargetPlatform.macOS),
          home: Scaffold(body: Overview(state: s)),
        ),
      ));
      await tester.pump();
      await tester.runAsync(() => s.projectPms.refresh());
      await tester.pump(const Duration(milliseconds: 1200));
      expect(tester.takeException(), isNull);
      final boundary = key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
      await tester.runAsync(() async {
        final image = await boundary.toImage(pixelRatio: 1.5);
        final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
        File('$dir/$name.png').writeAsBytesSync(bytes!.buffer.asUint8List());
      });
    });
  }
}
