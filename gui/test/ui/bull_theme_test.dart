// Bull, the red theme (SF-261213-11): it is kept across a restart, Terminal is untouched, every word reads on its
// ground, and a warning, an error and 需要你 are never red and carry a shape of their own.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/term/term_palette.dart';
import 'package:rapp/ui/alert_marks.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

String hex(Color c) => '#${(c.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0').toUpperCase()}';

/// Hue in degrees and saturation (HSV), for "is this red".
(double, double) hueSat(Color c) {
  final h = HSVColor.fromColor(c);
  return (h.hue, h.saturation);
}

/// Red: a saturated colour with its hue within 25° of pure red (orange-red and pink-red count too).
bool reddish(Color c) {
  final (h, s) = hueSat(c);
  return s > 0.15 && (h <= 25 || h >= 335);
}

Widget app(RappTheme th, Widget child) =>
    MaterialApp(theme: themeDataFor(th), home: Scaffold(body: Center(child: child)));

void main() {
  test('Bull is offered next to Hologram, Terminal, Carbon and Paper, as "bull" in the prefs', () {
    final labels = [for (final t in themeOrder) themeLabel(t)];
    expect(labels, ['Hologram', 'Terminal', 'Carbon', 'Paper', 'Bull']);
    expect(RappTheme.bull.name, 'bull');
    expect(RappTheme.values.where((t) => t.name == 'bull'), hasLength(1));
  });

  test('Bull picked is Bull after a restart (saved to gui.json, loaded back)', () {
    final dir = Directory.systemTemp.createTempSync('bull_prefs');
    addTearDown(() => dir.deleteSync(recursive: true));
    final p = UiPrefs()..theme = RappTheme.bull;
    p.save(dir.path);
    expect(File('${dir.path}/gui.json').readAsStringSync(), contains('"theme":"bull"'));
    expect(UiPrefs.load(dir.path).theme, RappTheme.bull);
  });

  test('Terminal: every token as it was before Bull', () {
    final t = tokensFor(RappTheme.matrix);
    expect(t.bg, const Color(0xFF020A04));
    expect(t.panel, const [Color(0xFF041208)]);
    expect(t.raise, const [Color(0xFF07200F)]);
    expect(t.float, const [Color(0xFF041208)]);
    expect(t.line, const Color(0xFF176A33));
    expect(t.text, const Color(0xFF7DFF9E));
    expect(t.muted, const Color(0xFF3FBF68));
    expect(t.on, const Color(0xFFB6FFC8));
    expect(t.accent, const Color(0xFFF2FFF5));
    expect(t.accentInk, const Color(0xFF02240C));
    expect(t.tint, const Color.fromRGBO(125, 255, 158, .17));
    expect(t.warn, const Color(0xFFFFB347));
    expect(t.danger, const Color(0xFFFF5C5C));
    expect(t.r, 0);
    expect(t.glow, [BoxShadow(color: const Color(0xFFB6FFC8).withValues(alpha: .6), blurRadius: 8)]);
    expect(t.textGlow, const [Shadow(color: Color.fromRGBO(125, 255, 158, .55), blurRadius: 6)]);
    expect((t.font, t.mono, t.monoBody, t.labelSpacing), ('Inter', 'JetBrains Mono', true, 0.06));
    expect(t.fontFallback, ['PingFang SC', 'Hiragino Sans GB', 'Noto Sans SC', 'Microsoft YaHei']);
    expect(t.monoFallback, ['SF Mono', 'Menlo', 'Cascadia Mono', 'Consolas', 'Symbols Nerd Font Mono', 'monospace']);
    // What Bull added keeps Terminal's own colours.
    expect((t.attention, t.attentionInk, t.fault, t.select, t.alertShapes), (t.accent, t.accentInk, t.accent, t.text, false));
    final scheme = themeDataFor(RappTheme.matrix).colorScheme;
    expect((scheme.error, scheme.onError), (t.accent, t.accentInk));
    final p = termPaletteFor(RappTheme.matrix, t);
    expect((p.fg, p.bg, p.cursor), (t.text, t.bg, t.text));
    expect(p.base16.map(hex), [
      '#2B3036', '#FF7B72', '#56D364', '#E3B341', '#79C0FF', '#D2A8FF', '#56D4DD', '#C9D1D9',
      '#747B86', '#FFA198', '#7EE787', '#F2CC60', '#A5D6FF', '#E2C5FF', '#8BE9F0', '#F0F6FC',
    ]);
  });

  test('Bull brings no picture: no overview_bull.png, none listed in pubspec.yaml', () {
    expect(File('assets/themes/overview_bull.png').existsSync(), isFalse);
    expect(File('pubspec.yaml').readAsStringSync(), isNot(contains('bull')));
  });

  test('Bull: the colours the task set, no glow', () {
    final t = tokensFor(RappTheme.bull);
    expect([t.bg, t.panel.first, t.line, t.text, t.muted, t.accent, t.raise.first].map(hex),
        ['#140A0A', '#1E0F0E', '#4A1F1C', '#F2C4BC', '#C08A82', '#FF5A4E', '#3A1512']);
    expect((hex(t.warn), hex(t.fault), hex(t.attention), hex(t.attentionInk)), ('#FFD54A', '#FFFFFF', '#FFD54A', '#000000'));
    expect(t.glow, isEmpty);
    expect(t.textGlow, isEmpty);
    expect((t.select, t.alertShapes), (t.accent, true));
    final p = termPaletteFor(RappTheme.bull, t);
    expect((hex(p.fg), hex(p.bg), hex(p.cursor), hex(p.base16[1]), hex(p.base16[3])),
        ('#F2C4BC', '#140A0A', '#FF5A4E', '#FF5A4E', '#FFD54A'));
  });

  test('Bull: every word reads on its ground (contrast, printed)', () {
    final t = tokensFor(RappTheme.bull);
    final scheme = themeDataFor(RappTheme.bull).colorScheme;
    final grounds = {'底 bg': t.bg, '面板 panel': t.panel.first, '选中 pick': t.raise.first};
    final words = {'正文 text': t.text, '次要 muted': t.muted, '主红 accent': t.accent, '警告 warn': t.warn, '出错 fault': t.fault};
    final rows = <String>[];
    for (final w in words.entries) {
      for (final g in grounds.entries) {
        final r = contrastRatio(w.value, g.value);
        rows.add('${w.key} ${hex(w.value)} on ${g.key} ${hex(g.value)}: ${r.toStringAsFixed(2)}:1');
        expect(r, greaterThanOrEqualTo(4.5), reason: rows.last);
      }
    }
    final own = {
      '需要你 attentionInk on attention': (t.attentionInk, t.attention),
      '按钮字 accentInk on accent': (t.accentInk, t.accent),
      'onError on error': (scheme.onError, scheme.error),
    };
    for (final e in own.entries) {
      final r = contrastRatio(e.value.$1, e.value.$2);
      rows.add('${e.key} ${hex(e.value.$1)} on ${hex(e.value.$2)}: ${r.toStringAsFixed(2)}:1');
      expect(r, greaterThanOrEqualTo(4.5), reason: rows.last);
    }
    final p = termPaletteFor(RappTheme.bull, t);
    for (var i = 1; i < 16; i++) {
      final r = contrastRatio(p.base16[i], p.bg);
      rows.add('终端 ANSI $i ${hex(p.base16[i])} on ${hex(p.bg)}: ${r.toStringAsFixed(2)}:1');
      expect(r, greaterThanOrEqualTo(4.5), reason: rows.last);
    }
    expect(contrastRatio(t.text, t.bg), greaterThanOrEqualTo(10));
    expect(contrastRatio(t.muted, t.bg), greaterThanOrEqualTo(4.5));
    // ignore: avoid_print
    print(rows.join('\n'));
  });

  test('Bull: a warning, an error and 需要你 are not red; the theme red is', () {
    final t = tokensFor(RappTheme.bull);
    final scheme = themeDataFor(RappTheme.bull).colorScheme;
    final alerts = {'warn': t.warn, 'danger': t.danger, 'fault': t.fault, 'error': scheme.error, 'attention': t.attention};
    for (final e in alerts.entries) {
      final (h, s) = hueSat(e.value);
      // ignore: avoid_print
      print('${e.key} ${hex(e.value)} hue ${h.toStringAsFixed(0)}° sat ${s.toStringAsFixed(2)} reddish=${reddish(e.value)}');
      expect(reddish(e.value), isFalse, reason: e.key);
    }
    expect(reddish(t.accent), isTrue);
  });

  group('Bull widgets', () {
    testWidgets('a warning: yellow words after ⚠', (tester) async {
      await tester.pumpWidget(app(RappTheme.bull, Builder(builder: (c) => alertText(c, '磁盘快满了', key: const Key('w')))));
      final t = tokensFor(RappTheme.bull);
      final text = tester.widget<Text>(find.byKey(const Key('w')));
      expect(text.style?.color, t.warn);
      expect(reddish(text.style!.color!), isFalse);
      final icon = tester.widget<Icon>(find.byIcon(alertWarnIcon));
      expect(icon.color, t.warn);
      expect(find.textContaining('磁盘快满了', findRichText: true), findsOneWidget);
    });

    testWidgets('an error: bold white words after ✕, in a 2 px yellow frame', (tester) async {
      await tester.pumpWidget(app(RappTheme.bull,
          Builder(builder: (c) => alertText(c, '连不上', key: const Key('e'), kind: AlertKind.fault))));
      final t = tokensFor(RappTheme.bull);
      final text = tester.widget<Text>(find.byKey(const Key('e')));
      expect((text.style?.color, text.style?.fontWeight), (const Color(0xFFFFFFFF), FontWeight.w700));
      expect(tester.widget<Icon>(find.byIcon(alertFaultIcon)).color, const Color(0xFFFFFFFF));
      final box = tester.widget<DecoratedBox>(find.byKey(const Key('alert-fault-frame')));
      final border = (box.decoration as BoxDecoration).border as Border;
      expect((border.top.color, border.top.width), (t.warn, 2.0));
      expect(reddish(border.top.color), isFalse);
    });

    testWidgets('需要你 on a card line: a solid yellow block, bold black words, a bell', (tester) async {
      const lines = CardLines(title: 'x', kind: null, parts: [CardPart('等确认', CardTone.attention), CardPart('出错', CardTone.fault)]);
      await tester.pumpWidget(app(RappTheme.bull, const SizedBox(width: 400, child: CardSecondLine(lines))));
      final t = tokensFor(RappTheme.bull);
      final block = tester.widget<DecoratedBox>(find.byKey(const Key('alert-needs-block')));
      expect((block.decoration as BoxDecoration).color, t.attention);
      expect(reddish(t.attention), isFalse);
      final bell = tester.widget<Icon>(find.byIcon(alertNeedsIcon));
      expect(bell.color, const Color(0xFF000000));
      final words = tester.widget<Text>(find.descendant(of: find.byKey(const Key('alert-needs-block')), matching: find.byType(Text)));
      expect((words.style?.color, words.style?.fontWeight), (const Color(0xFF000000), FontWeight.w700));
      expect(find.byIcon(alertFaultIcon), findsOneWidget);
      expect(find.byKey(const Key('alert-fault-frame')), findsOneWidget);
    });

    testWidgets('Terminal: the same words, only coloured, no icon or frame', (tester) async {
      await tester.pumpWidget(app(RappTheme.matrix, Builder(builder: (c) => Column(children: [
            alertText(c, '磁盘快满了', key: const Key('w')),
            alertText(c, '连不上', key: const Key('e'), kind: AlertKind.fault),
          ]))));
      final t = tokensFor(RappTheme.matrix);
      expect(tester.widget<Text>(find.byKey(const Key('w'))).data, '磁盘快满了');
      expect(tester.widget<Text>(find.byKey(const Key('w'))).style?.color, t.warn);
      expect(tester.widget<Text>(find.byKey(const Key('e'))).style?.color, t.accent);
      expect(find.byType(Icon), findsNothing);
      expect(find.byKey(const Key('alert-fault-frame')), findsNothing);
    });
  });
}
