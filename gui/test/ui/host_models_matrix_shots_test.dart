// The Host settings' 模型 tab as a matrix (SF-261213-03, plan A) for the owner and for a look against the mock
// (sotvault project/rapp/mocks/2026-12-13-host-models-matrix/A-*.png): the widths the task names, the mock's special
// cases, the other two themes, and the dialogs. Terminal like the mock (its monospaced text is the widest).
// Not part of the suite: RAPP_MODEL_SHOTS=<dir> flutter test test/ui/host_models_matrix_shots_test.dart writes the PNGs.
// Real fonts where the machine has them, as model_tier_shots_test.dart does.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/tokens.dart';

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

/// The mock's cases: two models in a cell (Opus XH and H, Flash-Lite M and L), empty cells (OpenAI 中, DeepSeek 轻), a
/// maker the table does not know (qwen), the longest name.
List<Map<String, dynamic>> _cases() => [
      {'vendor': 'anthropic', 'model': 'claude-fable-5-2', 'effort': 'H', 'tier': 'top'},
      {'vendor': 'anthropic', 'model': 'claude-opus-5-5', 'effort': 'XH', 'tier': 'strong'},
      {'vendor': 'anthropic', 'model': 'claude-opus-5-5', 'effort': 'H', 'tier': 'strong'},
      {'vendor': 'anthropic', 'model': 'claude-sonnet-5-5', 'effort': 'H', 'tier': 'mid'},
      {'vendor': 'anthropic', 'model': 'claude-haiku-5-5', 'effort': 'M', 'tier': 'light'},
      {'vendor': 'openai', 'model': 'gpt-6.2-astra', 'effort': 'H', 'tier': 'top'},
      {'vendor': 'openai', 'model': 'gpt-6.2-sol', 'effort': 'H', 'tier': 'strong'},
      {'vendor': 'openai', 'model': 'gpt-luna', 'effort': 'M', 'tier': 'light'},
      {'vendor': 'google', 'model': 'gemini-4-carbon', 'effort': 'H', 'tier': 'top'},
      {'vendor': 'google', 'model': 'gemini-4-neon', 'effort': 'H', 'tier': 'strong'},
      {'vendor': 'google', 'model': 'gemini-4-hydrogen', 'effort': 'H', 'tier': 'mid'},
      {'vendor': 'google', 'model': 'gemini-3.5-flash-lite', 'effort': 'M', 'tier': 'light'},
      {'vendor': 'google', 'model': 'gemini-3.5-flash-lite', 'effort': 'L', 'tier': 'light'},
      {'vendor': 'deepseek', 'model': 'deepseek-v4-pro', 'effort': 'MX', 'tier': 'top'},
      {'vendor': 'deepseek', 'model': 'deepseek-v4-pro', 'effort': 'H', 'tier': 'strong'},
      {'vendor': 'deepseek', 'model': 'deepseek-v4.1-flash', 'effort': 'H', 'tier': 'mid'},
      {'vendor': 'qwen', 'model': 'qwen3-max', 'effort': 'H', 'tier': 'strong'},
    ];

void main() {
  final dir = Platform.environment['RAPP_MODEL_SHOTS'];
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';

  setUpAll(() async {
    if (dir == null) return;
    ModelTable.current = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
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

  /// The 模型 tab at [size] (logical pixels, one to one) in [theme] on [platform]; Mac text is 13, an iPad's 15.
  Future<void> open(WidgetTester tester, Size size, TargetPlatform platform, Map<String, dynamic> models,
      {RappTheme theme = RappTheme.matrix}) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final link = FakeLink()..models = models;
    await tester.pumpWidget(RepaintBoundary(
      key: shot,
      child: MaterialApp(
        key: UniqueKey(),
        debugShowCheckedModeBanner: false,
        theme: themeDataFor(theme, textSize: platform == TargetPlatform.macOS ? 13 : 15, platform: platform),
        builder: (_, c) => HostProfilesScope(
          profiles: HostProfiles((id, tag) async => profile()),
          child: HostSettingsScope(link: link, child: c!),
        ),
        home: const HostSettingsPage('dev1'),
      ),
    ));
    await tester.pump();
    await tester.pump();
    await tester.pump();
    await tester.tap(find.byKey(const Key('host-tab-模型')));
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

  testWidgets('host settings 模型 matrix', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    final confirmed = modelsFixture(rows: _cases(), confirmed: true);
    final draft = modelsFixture(rows: _cases());
    for (final (name, size, platform, m) in [
      ('A-mac-1280.png', const Size(1280, 820), TargetPlatform.macOS, draft),
      ('A-mac-1700.png', const Size(1700, 1000), TargetPlatform.macOS, confirmed),
      ('A-mac-2400.png', const Size(2400, 1300), TargetPlatform.macOS, confirmed),
      ('A-cases-mac-1000.png', const Size(1000, 820), TargetPlatform.macOS, confirmed),
      ('A-ipad-landscape-1194.png', const Size(1194, 834), TargetPlatform.iOS, confirmed),
      ('A-ipad-portrait-834.png', const Size(834, 1194), TargetPlatform.iOS, confirmed),
    ]) {
      await open(tester, size, platform, m);
      await save(tester, name);
    }
    for (final (name, theme) in const [('A-theme-hologram-1194.png', RappTheme.avatar), ('A-theme-ink-1194.png', RappTheme.westworld)]) {
      await open(tester, const Size(1194, 834), TargetPlatform.iOS, confirmed, theme: theme);
      await save(tester, name);
    }
    // An empty cell's 「＋」: OpenAI's models only, into 中.
    await open(tester, const Size(1280, 820), TargetPlatform.macOS, confirmed);
    await tester.tap(find.byKey(const Key('models-add-openai-mid')));
    await tester.pumpAndSettle();
    await save(tester, 'A-dialog-add-cell-mac-1280.png');
    // A model tapped: the four tiers and 删除这一行, as before.
    await open(tester, const Size(1280, 820), TargetPlatform.macOS, confirmed);
    await tester.tap(find.byKey(const Key('models-row-anthropic/claude-opus-5-5·H')));
    await tester.pumpAndSettle();
    await save(tester, 'A-dialog-tier-mac-1280.png');
    await tester.pumpWidget(const SizedBox());
  });
}
