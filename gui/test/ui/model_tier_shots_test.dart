// A look at the model tier screens for the owner (model tier spec §5, §6; no mock): the Host settings' 模型 tab (a draft
// not confirmed, confirmed, a line not read) at desktop width and on an iPad held landscape, 「加一个」 with 更多 folded,
// a project's 「至少用哪一档…」, and 需要你 with a tier reminder and an AI CLI that did not start; in Terminal.
// Not part of the suite: RAPP_MODEL_SHOTS=<dir> flutter test test/ui/model_tier_shots_test.dart writes the PNGs there.
// Real fonts where the machine has them, as model_mark_shots_test.dart does.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/needs_you.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/projects_tab.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/workspace_store.dart';

import '../fakes.dart';
import 'host_settings_page_test.dart' show FakeLink, modelsFixture, profile;

Future<void> _font(String family, List<String> paths) async {
  final have = [for (final p in paths) if (File(p).existsSync()) p];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final p in have) {
    l.addFont(File(p).readAsBytes().then(ByteData.sublistView));
  }
  await l.load();
}

/// rApp's draft: each maker's four tiers, as the table has them.
List<Map<String, dynamic>> _draftRows(ModelTable table) => [
      for (final v in Vendor.values)
        for (final t in Tier.values)
          {'vendor': v.name, 'model': table.tiers[v]![t]!.model, 'effort': table.tiers[v]![t]!.effort.abbr, 'tier': t.name},
    ];

void main() {
  final dir = Platform.environment['RAPP_MODEL_SHOTS'];
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';
  late ModelTable table;
  const theme = RappTheme.matrix;

  setUpAll(() async {
    if (dir == null) return;
    table = ModelTable.current = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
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

  final shot = GlobalKey();

  /// The app at [size] (logical pixels, one to one), its theme Terminal on [platform].
  Future<void> app(WidgetTester tester, Size size, Widget home,
      {TargetPlatform platform = TargetPlatform.macOS, Widget Function(Widget)? around}) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(RepaintBoundary(
      key: shot,
      // A new app each time: nothing left of the one before (its page, a dialog).
      child: MaterialApp(
        key: UniqueKey(),
        debugShowCheckedModeBanner: false,
        theme: themeDataFor(theme, textSize: 15, platform: platform),
        builder: (_, c) => around == null ? c! : around(c!),
        home: home,
      ),
    ));
    await tester.pump();
    await tester.pump();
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

  Widget Function(Widget) hostScopes(FakeLink link) => (c) => HostProfilesScope(
        profiles: HostProfiles((id, tag) async => profile()),
        child: HostSettingsScope(link: link, child: c),
      );

  Future<void> modelsTab(WidgetTester tester, Map<String, dynamic> models, Size size, TargetPlatform platform) async {
    final link = FakeLink()..models = models;
    await app(tester, size, const HostSettingsPage('dev1'), platform: platform, around: hostScopes(link));
    await tester.tap(find.byKey(const Key('host-tab-模型')));
    await tester.pump();
    expect(find.text('哪类活用哪一档'), findsOneWidget);
  }

  testWidgets('host settings 模型', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    final draft = modelsFixture(rows: _draftRows(table));
    final confirmed = modelsFixture(rows: _draftRows(table), confirmed: true);
    final bad = modelsFixture(rows: _draftRows(table).take(12).toList(), errors: [
      {'line': 9, 'text': '| Anthropic | opus | H |', 'why': '要有 4 格：厂家、型号、深度、档'},
    ]);
    for (final (where, size, platform) in const [
      ('desktop', Size(1440, 900), TargetPlatform.macOS),
      ('ipad', Size(1133, 744), TargetPlatform.iOS),
    ]) {
      for (final (what, m) in [('draft', draft), ('confirmed', confirmed), ('unreadable', bad)]) {
        await modelsTab(tester, m, size, platform);
        await save(tester, 'host-models-$what-$where.png');
      }
    }
    // 「加一个」, 更多 folded.
    await modelsTab(tester, modelsFixture(rows: [_draftRows(table)[3]]), const Size(1440, 900), TargetPlatform.macOS);
    await tester.tap(find.byKey(const Key('models-add')));
    await tester.pumpAndSettle();
    await save(tester, 'host-models-add-desktop.png');
    await modelsTab(tester, modelsFixture(rows: [_draftRows(table)[3]]), const Size(1133, 744), TargetPlatform.iOS);
    await tester.tap(find.byKey(const Key('models-add')));
    await tester.pumpAndSettle();
    await save(tester, 'host-models-add-ipad.png');
    // A row tapped: its tier.
    await modelsTab(tester, draft, const Size(1440, 900), TargetPlatform.macOS);
    await tester.tap(find.byKey(const Key('models-row-anthropic/claude-sonnet-5-5·H')));
    await tester.pumpAndSettle();
    await save(tester, 'host-models-row-tier-desktop.png');
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('project 至少用哪一档 and 需要你', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    final tmp = Directory.systemTemp.createTempSync('model_tier_shots');
    addTearDown(() => tmp.deleteSync(recursive: true));
    File('${tmp.path}/local/service.json')
      ..createSync(recursive: true)
      ..writeAsStringSync('{"id":"M1"}');
    final t = FakeTransport();
    final hub = HubClient(t);
    late MainState s;
    await tester.runAsync(() async {
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': '111', 'name': 'mini'},
          {'id': '222', 'name': 'studio'},
        ],
      });
      await Future<void>.delayed(Duration.zero);
    });
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
    addTearDown(s.dispose);
    final p = s.createProject('发版')!;
    p.members.add(Member(const AppRef('111', 'term:pty:1', '修登录')));
    s.setProjectMinTier(p.id, Tier.strong);
    s.togglePanel(PanelTab.projects);
    await app(tester, const Size(760, 520), Scaffold(body: SizedBox(width: 720, height: 500, child: ProjectsTab(state: s))));
    await tester.tap(find.byKey(Key('min-tier-${p.id}')));
    await tester.pumpAndSettle();
    await save(tester, 'project-min-tier.png');

    hub.termLists['111'] = TermList('111', terms: [
      const TermRow('term:pty:1', '修登录', 'claude', null, 1, 0, 0, false, false,
          ai: AiRun(prog: 'claude', model: 'claude-sonnet-5-5', effort: 'high')),
    ]);
    hub.termLists['222'] = TermList('222', terms: [
      const TermRow('term:pty:2', '部署脚本', 'zsh', null, 1, 0, 0, false, false,
          need: '这台电脑的 codex 用不了默认模型 GPT-6.2 Sol（套餐或版本不支持）。写明模型再开，比如：codex -m gpt-6-luna'),
    ]);
    await app(
      tester,
      const Size(1000, 640),
      Scaffold(
        body: Align(alignment: Alignment.topRight, child: SizedBox(height: 48, child: NeedsYouAnchor(state: s))),
      ),
    );
    expect(s.needs.map((n) => n.kind), containsAll([NeedKind.modelTier, NeedKind.modelStop]), reason: '${s.needs.map((n) => n.text)} ${s.quietNeeds.length}');
    s.toggleCorner(Corner.needs);
    await tester.pump();
    await tester.pump();
    await save(tester, 'needs-you-model-rows.png');
    await tester.pumpWidget(const SizedBox());
  });
}
