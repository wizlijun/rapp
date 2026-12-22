// Writing a note, and a paragraph anew (live documents step 2 spec §12.2): no words are lost on the way.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart' show HubException;
import 'package:rapp/l10n/language.dart' show l10nDelegates;
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/doc_edit.dart';
import 'package:rapp/view/doc_work.dart';

void main() {
  final box = find.byKey(const Key('doc-write-text')), save = find.byKey(const Key('doc-write-save'));

  /// Opens a sheet with a tap; what it gave is in the list.
  Future<List<bool?>> open(WidgetTester t, Future<bool?> Function(BuildContext c) sheet, {Locale? locale}) async {
    final gave = <bool?>[];
    await t.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      locale: locale,
      supportedLocales: const [Locale('en'), Locale('zh'), Locale('ja')],
      localizationsDelegates: locale == null ? null : l10nDelegates,
      home: Scaffold(body: Builder(builder: (c) => TextButton(onPressed: () async => gave.add(await sheet(c)), child: const Text('go')))),
    ));
    await t.tap(find.text('go'));
    await t.pumpAndSettle();
    return gave;
  }

  testWidgets('the paragraph is its source; what is not changed cannot be saved', (t) async {
    final kept = <String>[];
    final gave = await open(t, (c) => editParagraph(c, old: '先**换**缓存。', save: (s) async => kept.add(s)));
    expect(t.widget<TextField>(box).controller!.text, '先**换**缓存。');
    await t.tap(save);
    await t.pumpAndSettle();
    expect(kept, isEmpty);
    expect(box, findsOneWidget);
    await t.enterText(box, '先**换**缓存，观察一天。');
    await t.pump();
    await t.tap(save);
    await t.pumpAndSettle();
    expect(kept, ['先**换**缓存，观察一天。']);
    expect(gave, [true]);
    expect(box, findsNothing);
  });

  testWidgets('it can be taken out', (t) async {
    final kept = <String>[];
    await open(t, (c) => editParagraph(c, old: 'a', save: (s) async => kept.add(s)));
    await t.enterText(box, '');
    await t.pump();
    await t.tap(save);
    await t.pumpAndSettle();
    expect(kept, ['']);
  });

  testWidgets('what cannot be kept stays in the box, and it says why', (t) async {
    String? why = 'queue_full';
    final gave = await open(t, (c) => editParagraph(c, old: 'a', save: (s) async {
          if (why case final w?) throw HubException(w);
        }));
    await t.enterText(box, 'b');
    await t.pump();
    await t.tap(save);
    await t.pumpAndSettle();
    expect(find.text('没送出去的太多了，先连上网'), findsOneWidget);
    expect(t.widget<TextField>(box).controller!.text, 'b');
    why = 'disk';
    await t.tap(save);
    await t.pumpAndSettle();
    expect(find.text('没存上，再试一次'), findsOneWidget);
    expect(gave, isEmpty);
    why = null;
    await t.tap(save);
    await t.pumpAndSettle();
    expect(gave, [true]);
  });

  final cancel = find.byKey(const Key('doc-write-cancel')), dialog = find.byKey(const Key('quit-dialog'));

  testWidgets('a slip beside the sheet loses nothing; Cancel asks first', (t) async {
    final gave = await open(t, (c) => editParagraph(c, old: 'a', save: (_) async => fail('not saved')));
    await t.enterText(box, 'b');
    await t.tapAt(const Offset(10, 10));
    await t.pumpAndSettle();
    expect(box, findsOneWidget);
    await t.tap(cancel);
    await t.pumpAndSettle();
    expect(find.text('不要这段了？'), findsOneWidget);
    await t.tap(find.text('接着写'));
    await t.pumpAndSettle();
    expect(gave, isEmpty);
    expect(t.widget<TextField>(box).controller!.text, 'b');
    await t.tap(cancel);
    await t.pumpAndSettle();
    await t.tap(find.text('不要了'));
    await t.pumpAndSettle();
    expect(gave, [false]);
    expect(box, findsNothing);
  });

  testWidgets('Cancel asks nothing when nothing was written', (t) async {
    for (final sheet in <Future<bool?> Function(BuildContext)>[
      (c) => editParagraph(c, old: 'a', save: (_) async {}),
      (c) => writeNote(c, quote: 'q', save: (_, _) async {}),
      (c) => writeNote(c, quote: 'q', text: 'was', save: (_, _) async {}),
    ]) {
      final gave = await open(t, sheet);
      await t.tap(cancel);
      await t.pumpAndSettle();
      expect(dialog, findsNothing);
      expect(gave, [false]);
    }
  });

  testWidgets('Cancel asks before the words of a note go, also those of a sheet that was closed', (t) async {
    for (final (sheet, write) in <(Future<bool?> Function(BuildContext), String?)>[
      ((c) => writeNote(c, quote: 'q', save: (_, _) async {}), 'x'),
      ((c) => writeNote(c, quote: 'q', text: 'was', save: (_, _) async {}), 'was more'),
      ((c) => writeNote(c, quote: 'q', now: ('half', true), save: (_, _) async {}), null),
      ((c) => editParagraph(c, old: 'a', now: 'half', save: (_) async {}), null),
    ]) {
      final gave = await open(t, sheet);
      if (write != null) await t.enterText(box, write);
      await t.tap(cancel);
      await t.pumpAndSettle();
      expect(dialog, findsOneWidget);
      expect(gave, isEmpty);
      await t.tap(find.byKey(const Key('quit-ok')));
      await t.pumpAndSettle();
      expect(gave, [false]);
    }
  });

  for (final (lang, question, keep, drop) in [
    ('en', 'Discard what you wrote?', 'Keep writing', 'Discard'),
    ('zh', '不要这段了？', '接着写', '不要了'),
    ('ja', '書いた内容を破棄しますか？', '書き続ける', '破棄'),
  ]) {
    testWidgets('that question in $lang', (t) async {
      await open(t, (c) => editParagraph(c, old: 'a', save: (_) async {}), locale: Locale(lang));
      await t.enterText(box, 'b');
      await t.tap(cancel);
      await t.pumpAndSettle();
      for (final s in [question, keep, drop]) {
        expect(find.descendant(of: dialog, matching: find.text(s)), findsOneWidget, reason: s);
      }
    });
  }

  testWidgets('more than a request holds is said, and not saved', (t) async {
    await open(t, (c) => editParagraph(c, old: 'a', save: (_) async => fail('too long')));
    await t.enterText(box, '字' * (mostEdit ~/ 3 + 1));
    await t.pump();
    expect(find.text('太长了，存不下，删短一点'), findsOneWidget);
    await t.tap(save, warnIfMissed: false);
    await t.pumpAndSettle();
    expect(box, findsOneWidget);
  });

  testWidgets('a note: the words it is on, and whether an answer is wanted', (t) async {
    final kept = <(String, bool)>[];
    final gave = await open(t, (c) => writeNote(c, quote: '先换缓存', save: (s, q) async => kept.add((s, q))));
    expect(find.text('先换缓存'), findsOneWidget);
    await t.enterText(box, ' 能不能再拆小 ');
    await t.tap(find.byKey(const Key('doc-note-ask')));
    await t.pump();
    await t.tap(save);
    await t.pumpAndSettle();
    expect(kept, [('能不能再拆小', true)]);
    expect(gave, [true]);
  });

  testWidgets('a note is only a note until an answer is asked for, and an empty one is none', (t) async {
    final kept = <(String, bool)>[];
    await open(t, (c) => writeNote(c, quote: 'q', save: (s, q) async => kept.add((s, q))));
    await t.enterText(box, '  ');
    await t.pump();
    await t.tap(save, warnIfMissed: false);
    await t.pumpAndSettle();
    expect(kept, isEmpty);
    await t.enterText(box, 'x');
    await t.pump();
    await t.tap(save);
    await t.pumpAndSettle();
    expect(kept, [('x', false)]);
  });

  for (final (w, h) in [(320.0, 568.0), (390.0, 844.0)]) {
    testWidgets('with the keyboard up it can be saved on a phone of $w by $h', (t) async {
      t.view.physicalSize = Size(w, h);
      t.view.devicePixelRatio = 1;
      t.view.viewInsets = FakeViewPadding(bottom: w < 350 ? 253 : 336);
      addTearDown(t.view.reset);
      await open(t, (c) => writeNote(c, quote: '一句很长的话 ' * 40, save: (_, _) async {}));
      await t.enterText(box, 'line\n' * 8);
      await t.pumpAndSettle();
      expect(t.takeException(), isNull);
      expect(t.getBottomLeft(save).dy, lessThanOrEqualTo(h - (w < 350 ? 253 : 336)));
      // Nor is it hidden that an answer can be asked for.
      expect(find.byKey(const Key('doc-note-ask')).hitTestable(), findsOneWidget);
      expect(find.byKey(const Key('doc-note-just')).hitTestable(), findsOneWidget);
    });
  }

  testWidgets('one that is changed is not asked what it is', (t) async {
    await open(t, (c) => writeNote(c, quote: 'q', text: 'was', save: (_, _) async {}));
    expect(t.widget<TextField>(box).controller!.text, 'was');
    expect(find.byKey(const Key('doc-note-ask')), findsNothing);
  });
}
