// SF-261213-13: what a phone's width used to cut short on the Host settings shows whole, in the fonts a real phone has.
// The test font draws every letter and digit a square as wide as it is tall, about twice a real one, so a line that fits a
// phone does not fit it: this file loads the Mac's own Chinese font and the bundled mono, and skips where they are not.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/host_settings_page.dart';

import 'host_settings_page_test.dart' show FakeLink, show, tab;

const _cjk = '/System/Library/Fonts/STHeiti Medium.ttc';

Future<void> _font(String family, List<String> paths) async {
  final have = [for (final p in paths) if (File(p).existsSync()) p];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final p in have) {
    l.addFont(File(p).readAsBytes().then(ByteData.sublistView));
  }
  await l.load();
}

void main() {
  final fonts = File(_cjk).existsSync();

  setUpAll(() async {
    if (!fonts) return;
    await _font('JetBrains Mono', ['assets/fonts/JetBrainsMonoNL-Regular.ttf', 'assets/fonts/JetBrainsMonoNL-Bold.ttf']);
    await _font('Inter', ['/System/Library/Fonts/SFNS.ttf']);
    for (final f in ['PingFang SC', 'Hiragino Sans GB', 'SF Mono', 'Menlo', 'monospace']) {
      await _font(f, [_cjk]);
    }
  });

  /// The single lines on screen whose text is wider than their box, and the lines cut at their last.
  List<String> cut(WidgetTester tester) => [
        for (final e in find.byType(RichText).evaluate())
          if (e.renderObject case final RenderParagraph p when p.hasSize)
            if (p.didExceedMaxLines ||
                ((p.maxLines == 1 || !p.softWrap) &&
                    (TextPainter(text: p.text, textDirection: TextDirection.ltr, textScaler: p.textScaler)..layout()).width > p.size.width + .5))
              p.text.toPlainText(),
      ];

  for (final (what, size, safe) in const [
    ('390x844', Size(390, 844), FakeViewPadding(top: 47, bottom: 34)),
    ('375x667', Size(375, 667), FakeViewPadding(top: 20)),
  ]) {
    testWidgets('phone $what: no line cut short on any Host settings tab', skip: !fonts, (tester) async {
      tester.view.padding = safe;
      tester.view.viewPadding = safe;
      await show(tester, FakeLink(), size: size);
      expect(tester.takeException(), isNull);
      for (final name in ['档案', soulTab, modelsTab, '巡检', '岗位']) {
        await tester.tap(tab(name));
        await tester.pump();
        expect(tester.takeException(), isNull, reason: name);
        expect(cut(tester), isEmpty, reason: '$what $name');
        // What used to be cut is on screen, whole.
        for (final k in [
          'host-version-line',
          'host-rounds',
          'host-readonly',
          if (name == '档案') 'host-row-version-value',
          if (name == modelsTab) 'models-default',
          if (name == '岗位') 'host-row-dir-value',
        ]) {
          expect(find.byKey(Key(k)), findsOneWidget, reason: '$what $name: $k');
        }
      }
      // The numbers' labels on one line, and the four numbers at one size (none squeezed smaller than the rest).
      final labels = [for (final x in ['DAY', 'WORK', 'LOAD', 'ASK']) tester.getRect(find.byKey(Key('host-vital-$x')))];
      for (final r in labels) {
        expect(r.top, labels.first.top, reason: '$what: the labels on one line');
      }
      final numbers = [for (final n in ['7', '6.9', '0.6', '—']) tester.getRect(find.text(n).last).height];
      for (final h in numbers) {
        expect(h, closeTo(numbers.first, .5), reason: '$what: the numbers at one size');
      }
    });
  }

  testWidgets('iPad landscape 1194x834: the four English tags all show, there is room for them', skip: !fonts, (tester) async {
    tester.view.padding = const FakeViewPadding(top: 32, bottom: 20);
    await show(tester, FakeLink(), size: const Size(1194, 834));
    expect(tester.takeException(), isNull);
    for (final x in ['DAY', 'WORK', 'LOAD', 'ASK']) {
      expect(find.descendant(of: find.byKey(Key('host-vital-$x')), matching: find.text(x)), findsOneWidget, reason: x);
    }
    expect(cut(tester), isEmpty);
  });
}
