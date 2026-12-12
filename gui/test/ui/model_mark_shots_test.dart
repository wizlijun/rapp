// A look at the model marks on cards for the user (model-tier spec §4), next to the mock's column: a Host, two 小弟,
// two terminals people opened, one 顶级 with 贵, one not read; in Terminal, Hologram and Ink at 256 and 220.
// Not part of the suite: RAPP_MODEL_SHOTS=<dir> flutter test test/ui/model_mark_shots_test.dart writes the PNGs there.
// Real fonts where the machine has them (JetBrains Mono from the app's assets, a system Chinese font and SF), so the
// widths read as in the app; the test font draws every glyph a square.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/ui/card_detail.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/card_menu.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/model_mark.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/term_tree.dart' show termIndent;
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/working_line.dart';

typedef _Card = ({String title, String prog, String status, String where, Lamp lamp, AiRun ai, bool host, int depth, bool working});

const _cards = <_Card>[
  (title: '小明', prog: 'claude', status: '在干活', where: 'Ghostty', lamp: Lamp.active,
    ai: AiRun(prog: 'claude', model: 'claude-opus-5-5', effort: 'high'), host: true, depth: 0, working: true),
  (title: '审查登录改动', prog: 'claude', status: '在干活', where: 'rapp', lamp: Lamp.active,
    ai: AiRun(prog: 'claude', model: 'claude-sonnet-5-5', effort: 'high'), host: false, depth: 1, working: true),
  (title: '查 API 文档', prog: 'codex', status: '空闲', where: 'rapp', lamp: Lamp.idle,
    ai: AiRun(prog: 'codex', model: 'gpt-6.2-sol', effort: 'medium'), host: false, depth: 1, working: false),
  (title: '官网文案', prog: 'agy', status: '等确认', where: 'iTerm', lamp: Lamp.waiting,
    ai: AiRun(prog: 'agy', model: 'gemini-4-neon-high'), host: false, depth: 0, working: false),
  (title: '批量改名', prog: 'opencode', status: '空闲', where: 'Ghostty', lamp: Lamp.idle,
    ai: AiRun(prog: 'opencode', model: 'deepseek/deepseek-v4.1-flash#low'), host: false, depth: 0, working: false),
  (title: '架构评审：同步层重写方案', prog: 'claude', status: '在干活', where: 'Ghostty', lamp: Lamp.active,
    ai: AiRun(prog: 'claude', model: 'claude-fable-5-2', effort: 'max'), host: false, depth: 0, working: true),
  (title: '修 CI', prog: 'codex', status: '在干活', where: 'Ghostty', lamp: Lamp.active,
    ai: AiRun(prog: 'codex'), host: false, depth: 0, working: true),
];

const _themes = [RappTheme.matrix, RappTheme.avatar, RappTheme.westworld];

Future<void> _font(String family, List<String> paths) async {
  final have = [for (final p in paths) if (File(p).existsSync()) p];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final p in have) {
    l.addFont(File(p).readAsBytes().then(ByteData.sublistView));
  }
  await l.load();
}

Widget _column(RappTheme theme, double width) {
  final data = themeDataFor(theme, textSize: 15, platform: TargetPlatform.macOS);
  final t = data.extension<RappTokens>()!;
  return Theme(
    data: data,
    child: Builder(builder: (context) {
      final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
      return DefaultTextStyle(
        style: Theme.of(context).textTheme.bodyMedium!,
        child: Container(
          color: t.bg,
          padding: const EdgeInsets.all(16),
          width: width + 32,
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Padding(
              padding: const EdgeInsets.only(bottom: 8),
              child: Text('${themeLabel(theme)} · ${width.round()}', style: small),
            ),
            for (final (i, c) in _cards.indexed) ...[
              if (i == 3) const SizedBox(height: 8),
              Padding(
                padding: EdgeInsets.only(left: termIndent * c.depth, bottom: 6),
                child: _card(c, t, small),
              ),
            ],
          ]),
        ),
      );
    }),
  );
}

Widget _card(_Card c, RappTokens t, TextStyle? small) {
  final lines = cardLines(
    title: c.title,
    kind: CardKind.cli,
    program: c.prog,
    status: CardPart(c.status, c.lamp == Lamp.waiting ? CardTone.attention : CardTone.plain),
    where: c.where,
  );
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

/// The legend: each tier, 贵, and ? in each theme.
Widget _legend(RappTheme theme) {
  final data = themeDataFor(theme, textSize: 15, platform: TargetPlatform.macOS);
  final t = data.extension<RappTokens>()!;
  ModelMarkInfo mark(String model, String? effort, [String prog = 'claude']) =>
      markOf(AiRun(prog: prog, model: model, effort: effort), ModelTable.current);
  final items = <(String, ModelMarkInfo)>[
    ('顶级', mark('claude-fable-5-2', 'high')),
    ('强', mark('claude-opus-5-5', 'high')),
    ('中', mark('claude-sonnet-5-5', 'high')),
    ('轻', mark('claude-haiku-5-5', 'medium')),
    ('MX', mark('claude-opus-5-5', 'max')),
    ('读不到', markOf(const AiRun(prog: 'codex'), ModelTable.current)),
    ('不认得', markOf(const AiRun(prog: 'agy'), ModelTable.current)),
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
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            SizedBox(width: 90, child: Text(themeLabel(theme), style: small)),
            for (final (word, m) in items)
              Container(
                width: 130,
                height: 40,
                margin: const EdgeInsets.only(right: 8),
                padding: const EdgeInsets.symmetric(horizontal: 8),
                decoration: t.panelBox(),
                child: Row(children: [
                  Expanded(child: Text(word, style: small)),
                  ModelMark(m),
                ]),
              ),
          ]),
        ),
      );
    }),
  );
}

void main() {
  final dir = Platform.environment['RAPP_MODEL_SHOTS'];
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';

  setUpAll(() async {
    if (dir == null) return;
    ModelTable.current = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
    await _font('JetBrains Mono', ['assets/fonts/JetBrainsMonoNL-Regular.ttf', 'assets/fonts/JetBrainsMonoNL-Bold.ttf']);
    // The UI font stands in for Inter, which the app ships with on no machine here; Chinese from the system.
    await _font('Inter', ['/System/Library/Fonts/SFNS.ttf']);
    // Each family takes one face, so the Chinese faces go under the fallback names the themes list.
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

  Future<void> shoot(WidgetTester tester, String name, Widget child, Size surface) async {
    final key = GlobalKey();
    await tester.binding.setSurfaceSize(surface);
    await tester.pumpWidget(MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: themeDataFor(RappTheme.matrix),
      home: Align(alignment: Alignment.topLeft, child: RepaintBoundary(key: key, child: child)),
    ));
    // The working line part way along, and the waiting lamp (it blinks: shown 0–0.5 s of each second) in sight.
    await tester.pump(const Duration(milliseconds: 1200));
    expect(tester.takeException(), isNull, reason: name);
    final boundary = key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: 2);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$dir/$name').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  testWidgets('shots', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    for (final theme in _themes) {
      for (final w in [256.0, 220.0]) {
        await shoot(tester, 'cards-${themeLabel(theme).toLowerCase()}-${w.round()}.png', _column(theme, w), const Size(400, 900));
      }
    }
    await shoot(
      tester,
      'cards-themes.png',
      Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
        for (final w in [256.0, 220.0])
          Row(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            for (final theme in _themes) _column(theme, w),
          ]),
      ]),
      const Size(1100, 1700),
    );
    await shoot(
      tester,
      'tier-colors.png',
      Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
        for (final theme in _themes) _legend(theme),
      ]),
      const Size(1200, 400),
    );
    await tester.binding.setSurfaceSize(null);
  });
}
