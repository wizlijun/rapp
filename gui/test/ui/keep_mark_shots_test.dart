// A look at 「常驻」 on cards for the user (SF-261213-28): a card that stays, one at work, one that stays with a model
// mark, and one picked; in every theme at 256 and 220.
// Not part of the suite: RAPP_KEEP_SHOTS=<dir> flutter test test/ui/keep_mark_shots_test.dart writes the PNGs there.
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
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/working_line.dart';

typedef _Card = ({String title, String prog, String status, Lamp lamp, AiRun? ai, bool keep, bool selected, bool working});

const _cards = <_Card>[
  (title: '看服务日志', prog: 'tail', status: '活动', lamp: Lamp.active, ai: null, keep: true, selected: false, working: false),
  (title: '审查登录改动', prog: 'claude', status: '在干活', lamp: Lamp.active,
    ai: AiRun(prog: 'claude', model: 'claude-opus-5-5', effort: 'high'), keep: false, selected: false, working: true),
  (title: '一直开着的文档助手', prog: 'claude', status: '空闲', lamp: Lamp.idle,
    ai: AiRun(prog: 'claude', model: 'claude-sonnet-5-5', effort: 'high'), keep: true, selected: false, working: false),
  (title: '跑开发服务器', prog: 'npm', status: '活动', lamp: Lamp.active, ai: null, keep: true, selected: true, working: false),
];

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
            for (final c in _cards) Padding(padding: const EdgeInsets.only(bottom: 6), child: _card(c, t, small)),
          ]),
        ),
      );
    }),
  );
}

Widget _card(_Card c, RappTokens t, TextStyle? small) {
  final lines = cardLines(title: c.title, kind: CardKind.cli, program: c.prog, status: CardPart(c.status), where: 'rapp');
  final ai = c.ai;
  return SessionCard(
    frameKey: Key('shot-${c.title}'),
    lamp: c.lamp,
    title: c.title,
    second: CardSecondLine(lines, style: small),
    spoken: lines.spoken,
    menu: CardMenu(detail: CardDetail(lines: lines)),
    model: ai == null ? null : modelMarkOf(ai),
    keep: c.keep,
    selected: c.selected,
    by: '由 Host 开',
    border: rowBorder(c.lamp, t, selected: c.selected),
    backdrop: rowBackdrop(c.lamp, t),
    working: c.working ? const WorkingLine(strain: Strain.push, pace: Duration(seconds: 2)) : null,
  );
}

void main() {
  final dir = Platform.environment['RAPP_KEEP_SHOTS'];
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
    for (final theme in themeOrder) {
      for (final w in [256.0, 220.0]) {
        await shoot(tester, 'keep-${themeLabel(theme).toLowerCase()}-${w.round()}.png', _column(theme, w), Size(w + 32, 600));
      }
    }
  });
}
