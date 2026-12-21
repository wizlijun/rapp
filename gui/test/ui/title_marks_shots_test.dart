// A look at the marks on a card's title line (sf-marks): all four, 常驻 alone, the model alone, a narrow card, and the phone.
// Not part of the suite: RAPP_TITLE_MARKS_SHOTS=<dir> flutter test test/ui/title_marks_shots_test.dart writes the PNGs there.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/widgets.dart';
import 'package:rapp/ui/card_detail.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/card_menu.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/local_terms.dart';
import 'package:rapp/ui/model_mark.dart';
import 'package:rapp/ui/risk_mark.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/tokens.dart';

const _opus = AiRun(prog: 'claude', model: 'claude-opus-5-5', effort: 'high');

Future<void> _font(String family, List<String> paths) async {
  final have = [for (final p in paths) if (File(p).existsSync()) p];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final p in have) {
    l.addFont(File(p).readAsBytes().then(ByteData.sublistView));
  }
  await l.load();
}

Widget _page(TargetPlatform platform, double width, List<Widget> Function(BuildContext context, TextStyle? small) body) {
  final data = themeDataFor(RappTheme.matrix, textSize: 15, platform: platform);
  final t = data.extension<RappTokens>()!;
  return Theme(
    data: data,
    child: Builder(
      builder: (context) => DefaultTextStyle(
        style: Theme.of(context).textTheme.bodyMedium!,
        child: Container(
          color: t.bg,
          width: width + 32,
          padding: const EdgeInsets.all(16),
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            for (final w in body(context, Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted)))
              Padding(padding: const EdgeInsets.only(bottom: 6), child: w),
          ]),
        ),
      ),
    ),
  );
}

Widget _card(String title, TextStyle? small, {bool keep = false, bool adopted = false, bool risk = false, bool model = false}) {
  final lines = cardLines(
      title: title, kind: CardKind.cli, program: model ? 'claude' : 'tail', status: CardPart(currentLanguage == AppLanguage.en ? 'Idle' : '空闲'), where: 'rapp');
  return SessionCard(
    frameKey: Key('shot-$title-$keep-$model-$risk'),
    lamp: Lamp.idle,
    title: title,
    second: CardSecondLine(lines, style: small),
    spoken: lines.spoken,
    menu: CardMenu(detail: CardDetail(lines: lines)),
    keep: keep,
    adopted: adopted,
    risk: risk ? RiskKind.card : null,
    model: model ? modelMarkOf(_opus) : null,
  );
}

const _long = '一直开着看群消息的文档助手，名字很长';

/// The three cards with all four marks: a short title, a long one, and a 本机 row whose title wraps.
List<Widget> _four(BuildContext context, TextStyle? small, {String short = '文档助手', String long = _long}) => [
      _card(short, small, keep: true, adopted: true, risk: true, model: true),
      _card(long, small, keep: true, adopted: true, risk: true, model: true),
      termRowCard(
          context,
          TermRow('term:pty:a', long, 'claude', null, 1, 0, 1, false, false,
              fg: 'claude', ai: _opus, keep: true, adopted: true, risk: true)),
    ];

HomeItem _item(HomeKind kind, String what) => HomeItem(
      kind: kind,
      id: 'term\nd1\nterm:pty:bot',
      lamp: kind == HomeKind.waiting ? Lamp.waiting : Lamp.idle,
      what: what,
      program: 'claude',
      term: '企业微信 bot',
      device: 'mac',
      line: '群里有人问周报，要不要回？',
      since: 1,
      button: HomeButton.goLook,
      sessionKey: 'd1/term:pty:bot',
    );

void main() {
  final dir = Platform.environment['RAPP_TITLE_MARKS_SHOTS'];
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

  Future<void> shoot(WidgetTester tester, String name, Widget child, {AppLanguage lang = AppLanguage.zh}) async {
    final key = GlobalKey();
    currentLanguageForTest = lang;
    addTearDown(() => currentLanguageForTest = null);
    await tester.binding.setSurfaceSize(const Size(600, 900));
    await tester.pumpWidget(MaterialApp(
      debugShowCheckedModeBanner: false,
      locale: lang.locale,
      supportedLocales: [for (final l in AppLanguage.values) l.locale],
      localizationsDelegates: l10nDelegates,
      theme: themeDataFor(RappTheme.matrix),
      home: Align(alignment: Alignment.topLeft, child: Material(type: MaterialType.transparency, child: RepaintBoundary(key: key, child: child))),
    ));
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
    const mac = TargetPlatform.macOS;
    await shoot(tester, '1-mac-four.png', _page(mac, 380, _four));
    await shoot(tester, '2-mac-keep-only.png',
        _page(mac, 256, (c, small) => [_card('看日志', small, keep: true), _card(_long, small, keep: true)]));
    await shoot(tester, '3-mac-model-only.png',
        _page(mac, 256, (c, small) => [_card('改登录', small, model: true), _card(_long, small, model: true)]));
    await shoot(
        tester,
        '4-phone.png',
        _page(TargetPlatform.iOS, 360, (c, small) {
          final m = modelMarkOf(_opus);
          return [
            PhoneCard(item: _item(HomeKind.done, '做完了'), onOpen: () {}, onButton: () {}, model: m, risk: RiskKind.card),
            PhoneRow(item: _item(HomeKind.done, '做完了'), onTap: () {}, model: m, risk: RiskKind.card),
            PhoneRow(item: _item(HomeKind.done, '做完了'), onTap: () {}, risk: RiskKind.card),
          ];
        }));
    for (final (lang, end) in [(AppLanguage.zh, ''), (AppLanguage.en, '-en')]) {
      final short = lang == AppLanguage.zh ? '文档助手' : 'Docs helper';
      final long = lang == AppLanguage.zh ? _long : 'Docs helper that keeps watching the group chat';
      await shoot(tester, '5-mac-four-256$end.png', _page(mac, 256, (c, small) => _four(c, small, short: short, long: long)), lang: lang);
      await shoot(
          tester,
          '6-mac-three-220$end.png',
          _page(mac, 220, (c, small) => [
                _card(short, small, keep: true, adopted: true, model: true),
                _card(long, small, keep: true, adopted: true, model: true),
              ]),
          lang: lang);
    }
  });
}
