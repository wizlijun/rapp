// SF-261213-15: in Paper the selected words in an input sit on a solid light grey, under the words, so they read
// black on grey; the other themes keep Material's selection colour.
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart' show RenderEditable;
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/tokens.dart';

double _lum(Color c) {
  double ch(double v) => v <= 0.03928 ? v / 12.92 : math.pow((v + 0.055) / 1.055, 2.4).toDouble();
  return 0.2126 * ch(c.r) + 0.7152 * ch(c.g) + 0.0722 * ch(c.b);
}

double _contrast(Color a, Color b) {
  final x = _lum(a), y = _lum(b);
  return (math.max(x, y) + 0.05) / (math.min(x, y) + 0.05);
}

Future<RenderEditable> _selected(WidgetTester tester, RappTheme theme) async {
  final c = TextEditingController(text: '看看昨天的日志');
  addTearDown(c.dispose);
  await tester.pumpWidget(MaterialApp(
    theme: themeDataFor(theme, textSize: 13, platform: TargetPlatform.macOS),
    builder: (context, child) => paperScope(context, theme, child!),
    home: Scaffold(body: Padding(padding: const EdgeInsets.all(24), child: TextField(controller: c, autofocus: true))),
  ));
  await tester.pump();
  c.selection = const TextSelection(baseOffset: 0, extentOffset: 4);
  await tester.pump();
  return tester.state<EditableTextState>(find.byType(EditableText)).renderEditable;
}

void main() {
  testWidgets('Paper: selected words in an input are on a solid light grey, black on it at least 4.5:1', (tester) async {
    final r = await _selected(tester, RappTheme.paper);
    final sel = r.selectionColor!;
    final ink = r.text!.style!.color!;
    final ratio = _contrast(ink, sel);
    // ignore: avoid_print
    print('paper selection #${(sel.toARGB32() & 0xFFFFFF).toRadixString(16).toUpperCase()} alpha ${sel.a}; '
        'words #${(ink.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0').toUpperCase()} on it ${ratio.toStringAsFixed(2)}:1');
    expect(sel, paperSelection);
    expect(sel.a, 1.0);
    expect(ink, paperBlack);
    expect(ratio, greaterThanOrEqualTo(4.5));
    expect(r.selection, const TextSelection(baseOffset: 0, extentOffset: 4));
  });

  for (final theme in RappTheme.values.where((t) => t != RappTheme.paper)) {
    testWidgets('${themeLabel(theme)}: the selection colour is Material\'s, as before', (tester) async {
      final r = await _selected(tester, theme);
      final th = themeDataFor(theme, platform: TargetPlatform.macOS);
      expect(th.textSelectionTheme.selectionColor, isNull);
      expect(r.selectionColor, isNot(paperSelection));
      expect(r.selectionColor!.a, lessThan(1.0));
    });
  }
}
