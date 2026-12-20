// A look at Host settings 「岗位」 (host roles and maze spec §11): 「职责」 and 「迷宫」 at tablet width and height, with
// roles and for a plain Host, in Chinese and English. Not part of the suite:
// RAPP_MAZE_SHOTS=<dir> flutter test test/ui/host_roles_shots_test.dart writes the PNGs there.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/project_pm_model.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/tokens.dart';

import 'host_settings_page_test.dart' show FakeLink, profile;
import 'project_pm_test.dart' show FakeCenter, FakeLogic;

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

PmDevice _info(String id) => switch (id) {
  'dev1' => const PmDevice(id: 'dev1', name: 'mini', host: '森·太一', online: true, here: true),
  '537063009' => const PmDevice(id: '537063009', name: 'MacBook', host: 'Taichi Mori', online: true),
  _ => PmDevice(id: id, name: id, online: false),
};

const _names = {'p1': 'rapp', 'p2': 'hemory'};

const _maze = {
  'phase': 'standby',
  'awake': {'say': '3 个终端在干活', 'code': 'maze_awake_terms', 'args': {'n': 3}},
  'checks': {'headroom': 72, 'sub_left': 41.0, 'quota_left': true, 'busy_terms': 3},
  'budget': {'daily': 24800000, 'share': 30, 'maze': 7440000, 'used': 1200000},
  'sleep': {'asleep': '01:10', 'wake': '08:40'},
  'center': true,
};

void main() {
  final dir = Platform.environment['RAPP_MAZE_SHOTS'];
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';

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

  /// The page for dev1 on 「岗位」; [roles]: dev1 manages p1 and is the gardener; else a plain Host.
  Future<void> page(WidgetTester tester, {required Size size, required bool roles, Locale? locale}) async {
    currentLanguageForTest = locale == null ? AppLanguage.zh : AppLanguage.en;
    final center = FakeCenter()
      ..data = {
        'v': 1,
        'projects': {
          'p1': {'pm': roles ? 'dev1' : '537063009'},
          'p2': <String, Object?>{},
        },
        if (roles) 'free': {'gardener': 'dev1'},
      };
    final m = ProjectPms(center: () => center, whyNot: () => PmBlock.noCenter, logic: () => FakeLogic(), own: () => 'dev1');
    await tester.runAsync(m.refresh);
    final link = FakeLink()
      ..roles = HostRoles(pms: m, projectNames: () => _names, info: _info)
      ..extra = {'maze': _maze};
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final profiles = HostProfiles((id, tag) async => profile());
    await tester.pumpWidget(RepaintBoundary(
      key: shot,
      child: MaterialApp(
        key: UniqueKey(),
        debugShowCheckedModeBanner: false,
        localizationsDelegates: locale == null ? null : l10nDelegates,
        supportedLocales: locale == null ? const [Locale('en', 'US')] : supportedLocales,
        locale: locale,
        theme: themeDataFor(RappTheme.avatar, textSize: 15, platform: TargetPlatform.iOS),
        builder: (_, child) => HostProfilesScope(profiles: profiles, child: HostSettingsScope(link: link, child: child!)),
        home: const HostSettingsPage('dev1'),
      ),
    ));
    await tester.pump();
    await tester.pump();
    await tester.pump();
    await tester.tap(find.byKey(const Key('host-tab-岗位')));
    await tester.pumpAndSettle();
  }

  /// The same page scrolled to its end, where 职责 and 迷宫 are.
  Future<void> bottom(WidgetTester tester, String name) async {
    final scroll = tester.state<ScrollableState>(
        find.ancestor(of: find.byKey(const Key('host-maze')), matching: find.byType(Scrollable)).first);
    scroll.position.jumpTo(scroll.position.maxScrollExtent);
    await tester.pumpAndSettle();
    await save(tester, name);
  }

  testWidgets('岗位 shots', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    const wide = Size(1194, 834);
    const tall = Size(834, 1194);

    await page(tester, size: wide, roles: true);
    await tester.tap(find.byKey(const Key('maze-status')));
    await tester.pumpAndSettle();
    await save(tester, 'zh-wide-roles.png');
    await bottom(tester, 'zh-wide-roles-bottom.png');

    await page(tester, size: wide, roles: false);
    await save(tester, 'zh-wide-plain.png');
    await bottom(tester, 'zh-wide-plain-bottom.png');

    await page(tester, size: tall, roles: true);
    await save(tester, 'zh-tall-roles.png');
    await bottom(tester, 'zh-tall-roles-bottom.png');

    await page(tester, size: wide, roles: true, locale: const Locale('en'));
    await save(tester, 'en-wide-roles.png');
    await bottom(tester, 'en-wide-roles-bottom.png');

    await page(tester, size: tall, roles: false, locale: const Locale('en'));
    await save(tester, 'en-tall-plain.png');
    await bottom(tester, 'en-tall-plain-bottom.png');
  });
}
