// A look at 外部风险 for the user (external-risk spec §3.3): on the Mac, a plain card, a marked one (picked and not), the
// Host's card in its round and the bar at the top of a marked session; on the phone, a marked card and row on the home
// page and the mark at the top of the session. In every theme.
// Not part of the suite: RAPP_RISK_SHOTS=<dir> flutter test test/ui/risk_mark_shots_test.dart writes the PNGs there.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/widgets.dart';
import 'package:rapp/ui/card_detail.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/card_menu.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/local_terms.dart';
import 'package:rapp/ui/risk_mark.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/tokens.dart';

Future<void> _font(String family, List<String> paths) async {
  final have = [for (final p in paths) if (File(p).existsSync()) p];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final p in have) {
    l.addFont(File(p).readAsBytes().then(ByteData.sublistView));
  }
  await l.load();
}

Widget _themed(RappTheme theme, TargetPlatform platform, Widget Function(BuildContext, RappTokens) body) {
  final data = themeDataFor(theme, textSize: 15, platform: platform);
  final t = data.extension<RappTokens>()!;
  return Theme(
    data: data,
    child: Builder(
      builder: (context) => DefaultTextStyle(
        style: Theme.of(context).textTheme.bodyMedium!,
        child: Container(color: t.bg, padding: const EdgeInsets.all(16), child: body(context, t)),
      ),
    ),
  );
}

Widget _card(String title, String prog, {RiskKind? risk, bool selected = false, TextStyle? small}) {
  final lines = cardLines(title: title, kind: CardKind.cli, program: prog, status: const CardPart('空闲'), where: 'bot');
  return SessionCard(
    frameKey: Key('shot-$title-$selected'),
    lamp: Lamp.idle,
    title: title,
    second: CardSecondLine(lines, style: small),
    spoken: lines.spoken,
    menu: CardMenu(detail: CardDetail(lines: lines)),
    selected: selected,
    risk: risk,
  );
}

Widget _mac(RappTheme theme) => _themed(theme, TargetPlatform.macOS, (context, t) {
      final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
      final host = TermRow('term:pty:host', 'host', 'claude', null, 1, 0, 1, false, false,
          hostAgent: true, externalRound: true, ps: const TermPs('working', app: 'claude', msg: '看群里转来的话'));
      return SizedBox(
        width: 640,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text('${themeLabel(theme)} · Mac', style: small),
          const SizedBox(height: 8),
          Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            SizedBox(
              width: 256,
              child: Column(children: [
                termRowCard(context, host, frameKey: const Key('shot-host'), host: const HostLook(deviceId: 'd1', name: '森·太一')),
                const SizedBox(height: 6),
                _card('企业微信 bot', 'node', risk: RiskKind.card, small: small),
                const SizedBox(height: 6),
                _card('微信群助手', 'python', risk: RiskKind.card, selected: true, small: small),
                const SizedBox(height: 6),
                _card('修登录的 bug', 'claude', small: small),
              ]),
            ),
            const SizedBox(width: 16),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                Text('会话页顶上', style: small),
                const SizedBox(height: 4),
                const RiskBar(),
                const SizedBox(height: 8),
                const RiskBar(kind: RiskKind.round),
              ]),
            ),
          ]),
        ]),
      );
    });

Widget _phone(RappTheme theme) => _themed(theme, TargetPlatform.iOS, (context, t) {
      final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
      const item = HomeItem(
        kind: HomeKind.waiting,
        id: 'term\nd1\nterm:pty:bot',
        lamp: Lamp.waiting,
        what: '在问你',
        program: 'node',
        term: '企业微信 bot',
        device: 'mac',
        line: '群里有人问服务器密码，要不要回？',
        since: 1,
        button: HomeButton.goLook,
        sessionKey: 'd1/term:pty:bot',
      );
      const done = HomeItem(
        kind: HomeKind.done,
        id: 'term\nd1\nterm:pty:wx',
        lamp: Lamp.idle,
        what: '做完了',
        program: 'python',
        term: '微信群助手',
        device: 'mac',
        line: '回了群里一句',
        since: 1,
        button: HomeButton.gotIt,
        sessionKey: 'd1/term:pty:wx',
      );
      return SizedBox(
        width: 358,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text('${themeLabel(theme)} · 手机首页', style: small),
          const SizedBox(height: 8),
          PhoneCard(item: item, onOpen: () {}, onButton: () {}, risk: RiskKind.card),
          const SizedBox(height: 12),
          PhoneRow(item: done, onTap: () {}, risk: RiskKind.card),
          const SizedBox(height: 8),
          Text('会话页顶上（返回下面）', style: small),
          const SizedBox(height: 4),
          const Align(alignment: Alignment.centerLeft, child: RiskMark(large: true)),
        ]),
      );
    });

void main() {
  final dir = Platform.environment['RAPP_RISK_SHOTS'];
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';

  setUpAll(() async {
    if (dir == null) return;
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

  Future<void> shoot(WidgetTester tester, String name, Widget child, Size surface) async {
    final key = GlobalKey();
    await tester.binding.setSurfaceSize(surface);
    await tester.pumpWidget(MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: themeDataFor(RappTheme.matrix),
      home: Material(child: Align(alignment: Alignment.topLeft, child: RepaintBoundary(key: key, child: child))),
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
    for (final theme in themeOrder) {
      final name = themeLabel(theme).toLowerCase();
      await shoot(tester, 'risk-mac-$name.png', _mac(theme), const Size(700, 600));
      await shoot(tester, 'risk-phone-$name.png', _phone(theme), const Size(400, 700));
    }
  });
}
