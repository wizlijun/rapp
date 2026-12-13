// Words on a solid button read on its fill (SF-261213-16): the label's colour against the button's fill is at least
// 4.5:1 in every theme, once the button has settled. Material fades a label in over 200 ms when a button turns on
// (a text field gets its first character, say); a picture taken in that first frame shows the fill with no words,
// which is what the SF-261213-14 shots caught. These tests measure after the fade, and the first test shows the
// fade itself, so the next person who sees an empty button in a shot knows why. Paper has no fade (SF-261213-20):
// there the first frame must read too.
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/password_prompt.dart';
import 'package:rapp/ui/tokens.dart';

double _lum(Color c) {
  double g(double v) => v <= 0.03928 ? v / 12.92 : math.pow((v + 0.055) / 1.055, 2.4).toDouble();
  return 0.2126 * g(c.r) + 0.7152 * g(c.g) + 0.0722 * g(c.b);
}

/// WCAG contrast of two opaque colours.
double contrast(Color a, Color b) {
  final x = _lum(a), y = _lum(b);
  return (math.max(x, y) + .05) / (math.min(x, y) + .05);
}

/// The label [text]'s colour and its button's fill as drawn: the fill over the page, the words over the fill.
({Color fg, Color fill}) drawnColours(WidgetTester tester, Finder text, Color page) {
  final p = tester.renderObject<RenderParagraph>(text);
  final words = (p.text as TextSpan).style!.color!;
  RenderObject? o = p.parent;
  while (o != null && o is! RenderPhysicalShape) {
    o = o.parent;
  }
  final shape = o! as RenderPhysicalShape;
  final fill = Color.alphaBlend(shape.color, page);
  return (fg: Color.alphaBlend(words, fill), fill: fill);
}

Widget _app(RappTheme theme, Widget home) => MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: themeDataFor(theme, textSize: 13, platform: TargetPlatform.macOS),
      home: Scaffold(body: Center(child: home)),
    );

void main() {
  for (final theme in themeOrder) {
    final label = themeLabel(theme);

    testWidgets('$label: 被控端密码的「确定」reads on its fill once it has turned on', (tester) async {
      await tester.pumpWidget(_app(
        theme,
        Builder(
          builder: (c) => TextButton(
            key: const Key('open'),
            onPressed: () => askDevicePassword(c, device: '工作室 Mac', login: (_) async {}),
            child: const Text('输入密码'),
          ),
        ),
      ));
      await tester.tap(find.byKey(const Key('open')));
      await tester.pumpAndSettle();
      final page = Theme.of(tester.element(find.text('确定'))).dialogTheme.backgroundColor ??
          Theme.of(tester.element(find.text('确定'))).colorScheme.surface;
      await tester.enterText(find.byKey(const Key('device-password')), 'Ab3#x');
      await tester.pump();
      // The first frame after it turned on: the label is still the off colour, fading in.
      final first = drawnColours(tester, find.text('确定'), page);
      await tester.pumpAndSettle();
      final settled = drawnColours(tester, find.text('确定'), page);
      final r = contrast(settled.fg, settled.fill);
      // ignore: avoid_print
      print('$label 确定: first frame ${contrast(first.fg, first.fill).toStringAsFixed(2)}:1, '
          'settled ${r.toStringAsFixed(2)}:1 (words ${_hex(settled.fg)} on ${_hex(settled.fill)})');
      expect(r, greaterThanOrEqualTo(4.5));
      // Paper has no fade (SF-261213-20): the words read in the very first frame.
      if (theme == RappTheme.paper) expect(contrast(first.fg, first.fill), greaterThanOrEqualTo(4.5));
    });

    final buttons = <String, Widget Function()>{
      'RappButton.primary': () => RappButton.primary(label: '确定', onPressed: () {}),
      'RappButton.accent': () => RappButton.accent(label: '确定', onPressed: () {}),
      'FilledButton (theme)': () => FilledButton(onPressed: () {}, child: const Text('确定')),
      'ConfirmButton armed': () => ConfirmButton(label: '确定', confirmLabel: '再点一次确认', onConfirmed: () {}),
    };
    for (final MapEntry(key: name, value: build) in buttons.entries) {
      testWidgets('$label: $name words read on its fill', (tester) async {
        await tester.pumpWidget(_app(theme, build()));
        await tester.pumpAndSettle();
        var text = find.text('确定');
        if (name.startsWith('ConfirmButton')) {
          await tester.tap(text);
          await tester.pumpAndSettle();
          text = find.text('再点一次确认');
        }
        final page = Theme.of(tester.element(text)).scaffoldBackgroundColor;
        final c = drawnColours(tester, text, page);
        final r = contrast(c.fg, c.fill);
        // ignore: avoid_print
        print('$label $name: ${r.toStringAsFixed(2)}:1 (words ${_hex(c.fg)} on ${_hex(c.fill)})');
        expect(r, greaterThanOrEqualTo(4.5));
      });
    }
  }
}

String _hex(Color c) => '#${(c.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0').toUpperCase()}';
