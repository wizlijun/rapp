// Bull (SF-261213-11) beside Terminal, for the owner: the overview, cards (model marks with a 「?」, a warning, an
// error, 需要你), a terminal with git diff's colours and the cursor, the Host settings, the side panel, the phone's
// home with a card waiting for you, and a dialog with an error. Terminal's pictures are taken here and on the commit
// before Bull, and compared pixel for pixel.
// Not part of the suite:
//   RAPP_BULL_SHOTS=<dir> [RAPP_BULL_THEMES=bull,matrix] [RAPP_BULL_TAG=after] flutter test test/ui/bull_shots_test.dart
// writes <theme>[-<tag>]-<category>.png there. The themes go by their enum names, so this file compiles where Bull is
// not there yet (RAPP_BULL_THEMES=matrix). Real fonts where the machine has them, as model_mark_shots_test.dart does.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/demo/demo_hub.dart';
import 'package:rapp/demo/demo_mode.dart';
import 'package:rapp/demo/demo_term.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/phone_shell.dart';
import 'package:rapp/term/term_model.dart';
import 'package:rapp/term/term_layout.dart';
import 'package:rapp/term/term_painter.dart';
import 'package:rapp/term/term_palette.dart';
import 'package:rapp/term/term_stage.dart' show termTextStyle;
import 'package:rapp/term/term_wire.dart';
import 'package:rapp/ui/alert_marks.dart';
import 'package:rapp/ui/card_detail.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/card_menu.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart' show PanelTab;
import 'package:rapp/ui/main_window.dart';
import 'package:rapp/ui/model_mark.dart';
import 'package:rapp/ui/password_prompt.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/working_line.dart';

import 'host_settings_page_test.dart' show FakeLink, modelsFixture, profile;
import 'main_window_test.dart' show FakeFullscreen;

Future<void> _font(String family, List<String> paths) async {
  final have = [for (final p in paths) if (File(p).existsSync()) p];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final p in have) {
    l.addFont(File(p).readAsBytes().then(ByteData.sublistView));
  }
  await l.load();
}

/// A demo terminal with an AI CLI in front: its model on the row, and what it says it is doing.
class _AiTerm extends DemoTerm {
  _AiTerm(super.name, super.command, {required super.since, this.ai, this.state});
  final Map<String, Object?>? ai;
  final Map<String, Object?>? state;

  @override
  Map<String, Object?>? get ps => state == null ? null : {...state!, 'since': since, 'seq': seq};

  @override
  Map<String, Object?> row() => {...super.row(), 'ai': ?ai};

  @override
  void enter(String text) {}
}

/// The demo's two devices, with more terminals: models of each tier, one not read (「?」), one waiting, one in error.
DemoHub _hub() {
  final hub = DemoHub(every: const Duration(days: 1));
  final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
  hub.devices[0].terms.addAll([
    _AiTerm('审查登录改动', 'claude', since: now - 30,
        ai: {'prog': 'claude', 'model': 'claude-opus-5-5', 'effort': 'high'},
        state: {'state': 'working', 'app': 'claude', 'msg': '在看 auth.rs'}),
    _AiTerm('修 CI', 'codex', since: now - 300, ai: {'prog': 'codex'},
        state: {'state': 'error', 'app': 'codex', 'msg': '连不上模型服务'}),
    _AiTerm('官网文案', 'claude', since: now - 90,
        ai: {'prog': 'claude', 'model': 'claude-sonnet-5-5', 'effort': 'high'},
        state: {'state': 'blocked', 'kind': 'permission', 'app': 'claude', 'msg': '要运行 npm run build，允许吗？'}),
  ]);
  hub.devices[1].terms.add(_AiTerm('查 API 文档', 'codex', since: now - 700,
      ai: {'prog': 'codex', 'model': 'gpt-6.2-sol', 'effort': 'medium'}, state: {'state': 'idle', 'app': 'codex'}));
  return hub;
}

typedef _Card = ({String title, String prog, CardPart status, String where, Lamp lamp, AiRun ai, bool host, bool working});

const _cards = <_Card>[
  (title: '小明', prog: 'claude', status: CardPart('在干活'), where: 'Ghostty', lamp: Lamp.active,
    ai: AiRun(prog: 'claude', model: 'claude-opus-5-5', effort: 'high'), host: true, working: true),
  (title: '架构评审：同步层重写方案', prog: 'claude', status: CardPart('在干活'), where: 'Ghostty', lamp: Lamp.active,
    ai: AiRun(prog: 'claude', model: 'claude-fable-5-2', effort: 'max'), host: false, working: true),
  (title: '查 API 文档', prog: 'codex', status: CardPart('空闲'), where: 'rapp', lamp: Lamp.idle,
    ai: AiRun(prog: 'codex', model: 'gpt-6.2-sol', effort: 'medium'), host: false, working: false),
  (title: '批量改名', prog: 'opencode', status: CardPart('空闲'), where: 'Ghostty', lamp: Lamp.idle,
    ai: AiRun(prog: 'opencode', model: 'deepseek/deepseek-v4.1-flash#low'), host: false, working: false),
  (title: '修 CI（模型没读到）', prog: 'codex', status: CardPart('在干活'), where: 'Ghostty', lamp: Lamp.active,
    ai: AiRun(prog: 'codex'), host: false, working: true),
  (title: '官网文案', prog: 'claude', status: CardPart('等确认', CardTone.attention), where: 'iTerm', lamp: Lamp.waiting,
    ai: AiRun(prog: 'claude', model: 'claude-sonnet-5-5', effort: 'high'), host: false, working: false),
  (title: '部署脚本', prog: 'agy', status: CardPart('在等你', CardTone.attention), where: 'Ghostty', lamp: Lamp.waiting,
    ai: AiRun(prog: 'agy', model: 'gemini-4-neon-high'), host: false, working: false),
  (title: '跑迁移', prog: 'codex', status: CardPart('出错', CardTone.fault), where: 'rapp', lamp: Lamp.idle,
    ai: AiRun(prog: 'codex', model: 'gpt-6.2-sol', effort: 'high'), host: false, working: false),
  (title: '旧会话', prog: 'zsh', status: CardPart('断开了'), where: 'Terminal', lamp: Lamp.disconnected,
    ai: AiRun(prog: 'claude', model: 'claude-haiku-5-5', effort: 'medium'), host: false, working: false),
];

Widget _cardsBoard(RappTheme theme) {
  final data = themeDataFor(theme, textSize: 15, platform: TargetPlatform.macOS);
  final t = data.extension<RappTokens>()!;
  ModelMarkInfo mark(String model, String? effort, [String prog = 'claude']) =>
      markOf(AiRun(prog: prog, model: model, effort: effort), ModelTable.current);
  final legend = <(String, ModelMarkInfo)>[
    ('顶级', mark('claude-fable-5-2', 'high')),
    ('强', mark('claude-opus-5-5', 'high')),
    ('中', mark('claude-sonnet-5-5', 'high')),
    ('轻', mark('claude-haiku-5-5', 'medium')),
    ('MX', mark('claude-opus-5-5', 'max')),
    ('读不到', markOf(const AiRun(prog: 'codex'), ModelTable.current)),
  ];
  return Theme(
    data: data,
    child: Builder(builder: (context) {
      final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
      return DefaultTextStyle(
        style: Theme.of(context).textTheme.bodyMedium!,
        child: Container(
          color: t.bg,
          padding: const EdgeInsets.all(16),
          width: 860,
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Text('${themeLabel(theme)} · 卡片', style: small),
            const SizedBox(height: 8),
            Wrap(spacing: 8, runSpacing: 8, children: [
              for (final (word, m) in legend)
                Container(
                  width: 132,
                  height: 36,
                  padding: const EdgeInsets.symmetric(horizontal: 8),
                  decoration: t.panelBox(),
                  child: Row(children: [Expanded(child: Text(word, style: small)), ModelMark(m)]),
                ),
            ]),
            const SizedBox(height: 12),
            Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              SizedBox(
                width: 320,
                child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                  for (final c in _cards) Padding(padding: const EdgeInsets.only(bottom: 6), child: _card(c, t, small)),
                ]),
              ),
              const SizedBox(width: 16),
              Expanded(
                child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text('状态灯', style: small),
                  const SizedBox(height: 6),
                  Wrap(spacing: 12, runSpacing: 8, children: [
                    for (final l in Lamp.values)
                      Row(mainAxisSize: MainAxisSize.min, children: [
                        StatusLamp(l),
                        const SizedBox(width: 4),
                        Text(lampWord(l), style: small),
                      ]),
                  ]),
                  const SizedBox(height: 16),
                  Text('警告', style: small),
                  const SizedBox(height: 4),
                  Builder(builder: (c) => alertText(c, '磁盘快满了：只剩 3 GB')),
                  const SizedBox(height: 12),
                  Text('出错', style: small),
                  const SizedBox(height: 4),
                  Builder(builder: (c) => alertText(c, '连不上：密码不对', kind: AlertKind.fault)),
                  const SizedBox(height: 12),
                  Text('需要你（卡片第二行）', style: small),
                  const SizedBox(height: 4),
                  const CardSecondLine(CardLines(title: 'x', kind: CardKind.cli, parts: [
                    CardPart('claude'),
                    CardPart('等确认', CardTone.attention),
                    CardPart('iTerm'),
                  ])),
                  const SizedBox(height: 12),
                  Text('出错（卡片第二行）', style: small),
                  const SizedBox(height: 4),
                  const CardSecondLine(CardLines(title: 'x', kind: CardKind.cli, parts: [
                    CardPart('codex'),
                    CardPart('出错', CardTone.fault),
                    CardPart('rapp'),
                  ])),
                  const SizedBox(height: 12),
                  Text('正文 / 次要 / 主色', style: small),
                  const SizedBox(height: 4),
                  Text('正文的字', style: TextStyle(color: t.text)),
                  Text('次要的字', style: TextStyle(color: t.muted)),
                  Text('主色的字', style: TextStyle(color: t.accent)),
                ]),
              ),
            ]),
          ]),
        ),
      );
    }),
  );
}

Widget _card(_Card c, RappTokens t, TextStyle? small) {
  final lines = cardLines(title: c.title, kind: CardKind.cli, program: c.prog, status: c.status, where: c.where);
  return SessionCard(
    frameKey: Key('shot-${c.title}'),
    lamp: c.lamp,
    title: c.title,
    second: CardSecondLine(lines, style: small),
    spoken: lines.spoken,
    menu: CardMenu(detail: CardDetail(lines: lines)),
    host: c.host ? const HostLook(deviceId: 'shot', name: '小明') : null,
    model: modelMarkOf(c.ai),
    border: rowBorder(c.lamp, t),
    backdrop: rowBackdrop(c.lamp, t),
    working: c.working ? const WorkingLine(strain: Strain.push, pace: Duration(seconds: 2)) : null,
  );
}

const _e = '\x1b';
const _diff = [
  '~/rapp % git diff --stat',
  ' gui/lib/ui/tokens.dart | 12 $_e[32m+++++++++$_e[31m---$_e[0m',
  ' 1 file changed, 9 insertions(+), 3 deletions(-)',
  '~/rapp % git diff',
  '$_e[1mdiff --git a/gui/lib/ui/tokens.dart b/gui/lib/ui/tokens.dart$_e[0m',
  '$_e[1mindex 99a5f1c..269ae6a 100644$_e[0m',
  '$_e[1m--- a/gui/lib/ui/tokens.dart$_e[0m',
  '$_e[1m+++ b/gui/lib/ui/tokens.dart$_e[0m',
  '$_e[36m@@ -10,7 +10,7 @@$_e[0m enum RappTheme',
  ' const themeOrder = [',
  '$_e[31m-enum RappTheme { avatar, matrix, westworld }$_e[0m',
  '$_e[32m+enum RappTheme { avatar, matrix, westworld, bull }$_e[0m',
  '$_e[31m-  // three themes$_e[0m',
  '$_e[32m+  RappTheme.bull, // warm red$_e[0m',
  ' ];',
  '$_e[33mwarning:$_e[0m LF will be replaced by CRLF',
  '$_e[1;35mmagenta$_e[0m $_e[34mblue$_e[0m $_e[90mgrey$_e[0m $_e[97mwhite$_e[0m $_e[38;5;208m256色$_e[0m',
  '~/rapp % ',
];

Widget _termBoard(RappTheme theme, TermModel model, TermRowCache cache) {
  final data = themeDataFor(theme, textSize: 15, platform: TargetPlatform.macOS);
  final t = data.extension<RappTokens>()!;
  final metrics = TermMetrics.measure(termTextStyle(t));
  final palette = termPaletteFor(theme, t);
  final size = Size(model.cols * metrics.cellW, model.rows * metrics.cellH);
  return Container(
    color: t.bg,
    padding: const EdgeInsets.all(12),
    child: SizedBox.fromSize(
      size: size,
      child: CustomPaint(
        size: size,
        painter: TermPainter(model: model, metrics: metrics, palette: palette, cache: cache, version: 1, focused: true),
      ),
    ),
  );
}

List<Map<String, dynamic>> _draftRows(ModelTable table) => [
      for (final v in Vendor.values)
        for (final t in Tier.values)
          {'vendor': v.name, 'model': table.tiers[v]![t]!.model, 'effort': table.tiers[v]![t]!.effort.abbr, 'tier': t.name},
    ];

void main() {
  final dir = Platform.environment['RAPP_BULL_SHOTS'];
  final themes = [
    for (final n in (Platform.environment['RAPP_BULL_THEMES'] ?? 'bull,matrix').split(','))
      if (n.trim().isNotEmpty) RappTheme.values.byName(n.trim()),
  ];
  final tag = Platform.environment['RAPP_BULL_TAG'] ?? '';
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';
  String name(RappTheme th, String what) => '${themeLabel(th).toLowerCase()}${tag.isEmpty ? '' : '-$tag'}-$what.png';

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

  Future<void> size(WidgetTester tester, Size s) async {
    tester.view.physicalSize = s;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.binding.setSurfaceSize(s);
    addTearDown(() => tester.binding.setSurfaceSize(null));
  }

  Future<void> save(WidgetTester tester, String file, {double ratio = 1}) async {
    expect(tester.takeException(), isNull, reason: file);
    final boundary = shot.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: ratio);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$dir/$file').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  /// The demo app's state over [_hub], both devices read.
  Future<Demo> demo(WidgetTester tester, RappTheme theme, Directory tmp) async {
    late Demo d;
    await tester.runAsync(() async {
      d = Demo.start(theme: theme, tmp: tmp, transport: _hub());
      for (var i = 0; i < 300 && d.state.hub!.termLists.length < 2; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 10));
      }
      await Future<void>.delayed(const Duration(milliseconds: 100));
    });
    return d;
  }

  Future<void> settle(WidgetTester tester) async {
    await tester.pump();
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 300)));
    await tester.pump(const Duration(milliseconds: 1200));
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 300)));
    await tester.pump();
  }

  Future<void> endDemo(WidgetTester tester, Demo d, Directory tmp, [PhoneNav? nav]) async {
    await tester.pumpWidget(const SizedBox());
    nav?.replies.dispose();
    nav?.dispose();
    await tester.runAsync(d.stop);
    await tester.pump(const Duration(seconds: 5));
    if (tmp.existsSync()) tmp.deleteSync(recursive: true);
  }

  Widget mainWindow(Demo d) =>
      MainWindow(state: d.state, monitor: null, control: null, fullscreen: FakeFullscreen());

  for (final theme in themes) {
    final data = themeDataFor(theme, platform: TargetPlatform.macOS);

    testWidgets('${theme.name}: a overview', skip: dir == null, (tester) async {
      Directory(dir!).createSync(recursive: true);
      await size(tester, const Size(1440, 900));
      final tmp = Directory.systemTemp.createTempSync('bull_shots');
      final d = await demo(tester, theme, tmp);
      await tester.pumpWidget(RepaintBoundary(
          key: shot, child: MaterialApp(debugShowCheckedModeBanner: false, theme: data, home: mainWindow(d))));
      await settle(tester);
      await save(tester, name(theme, 'a-overview'));
      await endDemo(tester, d, tmp);
    });

    testWidgets('${theme.name}: b cards', skip: dir == null, (tester) async {
      Directory(dir!).createSync(recursive: true);
      await size(tester, const Size(900, 900));
      await tester.pumpWidget(MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: data,
        home: Align(alignment: Alignment.topLeft, child: RepaintBoundary(key: shot, child: _cardsBoard(theme))),
      ));
      // The working line part way along, and the waiting lamp (it blinks: shown 0–0.5 s of each second) in sight.
      await tester.pump(const Duration(milliseconds: 1200));
      await save(tester, name(theme, 'b-cards'), ratio: 2);
    });

    testWidgets('${theme.name}: c terminal', skip: dir == null, (tester) async {
      Directory(dir!).createSync(recursive: true);
      await size(tester, const Size(1000, 600));
      final model = TermModel()..expect('%1');
      const cols = 76, rows = 20;
      model.apply(TermScreen(
        pane: '%1', rev: 1, cols: cols, rows: rows, cx: 9, cy: _diff.length - 1, cursor: true, alt: false,
        full: true, more: false,
        lines: [for (var i = 0; i < rows; i++) (i, i < _diff.length ? _diff[i] : '')],
      ));
      final cache = TermRowCache();
      addTearDown(cache.dispose);
      await tester.pumpWidget(MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: data,
        home: Align(alignment: Alignment.topLeft, child: RepaintBoundary(key: shot, child: _termBoard(theme, model, cache))),
      ));
      await tester.pump();
      await save(tester, name(theme, 'c-term'), ratio: 2);
    });

    testWidgets('${theme.name}: d Host settings', skip: dir == null, (tester) async {
      Directory(dir!).createSync(recursive: true);
      await size(tester, const Size(1440, 900));
      Future<void> page(FakeLink link) async {
        await tester.pumpWidget(RepaintBoundary(
          key: shot,
          child: MaterialApp(
            key: UniqueKey(),
            debugShowCheckedModeBanner: false,
            theme: themeDataFor(theme, textSize: 15, platform: TargetPlatform.macOS),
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
      }

      await page(FakeLink());
      await tester.pump(const Duration(milliseconds: 400));
      await save(tester, name(theme, 'd-host-settings'));
      // 模型 with a line it could not read: the warning words.
      final bad = modelsFixture(rows: _draftRows(ModelTable.current!).take(12).toList(), errors: [
        {'line': 9, 'text': '| Anthropic | opus | H |', 'why': '要有 4 格：厂家、型号、深度、档'},
      ]);
      await page(FakeLink()..models = bad);
      await tester.tap(find.byKey(const Key('host-tab-模型')));
      await tester.pump(const Duration(milliseconds: 400));
      await save(tester, name(theme, 'd2-host-models-warn'));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('${theme.name}: e side panel', skip: dir == null, (tester) async {
      Directory(dir!).createSync(recursive: true);
      await size(tester, const Size(1440, 900));
      final tmp = Directory.systemTemp.createTempSync('bull_shots');
      final d = await demo(tester, theme, tmp);
      d.state.overview = false;
      d.state.togglePanel(PanelTab.devices);
      await tester.pumpWidget(RepaintBoundary(
          key: shot, child: MaterialApp(debugShowCheckedModeBanner: false, theme: data, home: mainWindow(d))));
      await settle(tester);
      await save(tester, name(theme, 'e-side-panel'));
      await endDemo(tester, d, tmp);
    });

    testWidgets('${theme.name}: f phone home', skip: dir == null, (tester) async {
      Directory(dir!).createSync(recursive: true);
      await size(tester, const Size(390, 844));
      final tmp = Directory.systemTemp.createTempSync('bull_shots');
      final d = await demo(tester, theme, tmp);
      final nav = PhoneNav(d.state);
      await tester.pumpWidget(RepaintBoundary(
        key: shot,
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: themeDataFor(theme, textSize: 15, platform: TargetPlatform.iOS),
          home: phoneFormSwitch(state: d.state, nav: nav, data: d.state.data, pad: (_) => mainWindow(d)),
        ),
      ));
      await settle(tester);
      await save(tester, name(theme, 'f-phone-home'), ratio: 2);
      await endDemo(tester, d, tmp, nav);
    });

    testWidgets('${theme.name}: g dialog with an error', skip: dir == null, (tester) async {
      Directory(dir!).createSync(recursive: true);
      await size(tester, const Size(900, 560));
      await tester.pumpWidget(RepaintBoundary(
        key: shot,
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: data,
          home: Scaffold(
            body: Builder(
              builder: (c) => Center(
                child: TextButton(
                  key: const Key('open'),
                  onPressed: () => askDevicePassword(c, device: '工作室 Mac', login: (_) async => throw Exception('bad password')),
                  child: const Text('输入密码'),
                ),
              ),
            ),
          ),
        ),
      ));
      await tester.tap(find.byKey(const Key('open')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('device-password')), 'abc123');
      await tester.pump();
      await tester.tap(find.text('确定'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
      await save(tester, name(theme, 'g-dialog-error'));
      await tester.pumpWidget(const SizedBox());
    });
  }
}
