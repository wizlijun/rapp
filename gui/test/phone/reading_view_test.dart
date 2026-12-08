import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/phone/reading_view.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/term/term_model.dart';
import 'package:rapp/term/term_select.dart';
import 'package:rapp/term/term_wire.dart';
import 'package:rapp/ui/tokens.dart';

TermScreen _scr(List<String> rows, {int rev = 1, int? hist, int cols = 40}) => TermScreen(
      pane: '%1',
      rev: rev,
      cols: cols,
      rows: rows.length,
      cx: 0,
      cy: 0,
      cursor: false,
      alt: false,
      full: true,
      more: false,
      lines: [for (var i = 0; i < rows.length; i++) (i, rows[i])],
      hist: hist,
      limit: hist == null ? null : 1000,
      wrapped: const {},
    );

TermModel _model(List<String> rows, {int? hist}) {
  final m = TermModel()..expect('%1');
  m.apply(_scr(rows, hist: hist));
  return m;
}

const _docs = TermFile(addr: 'rapp://1/t/w/docs/a.md', path: '/w/docs/a.md', size: 10, seen: ['docs/a.md']);

Future<void> _pump(WidgetTester tester, TermModel m,
    {List<TermFile> files = const [], void Function(TermTarget t)? onOpen}) async {
  tester.view.physicalSize = const Size(360, 640);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(MaterialApp(
    theme: themeDataFor(RappTheme.matrix),
    home: Scaffold(body: PhoneReadingView(model: m, files: files, onOpen: onOpen)),
  ));
}

void main() {
  testWidgets('reading view anchors at the bottom', (tester) async {
    final m = _model(['⏺ 第一段。', '', '  第二段在最后。']);
    await _pump(tester, m);
    final last = tester.getRect(find.text('第二段在最后。'));
    final view = tester.getRect(find.byType(ListView));
    expect(view.bottom - last.bottom, lessThan(30));
    expect(find.text('第一段。'), findsOneWidget);
  });

  testWidgets('raw block scrolls sideways', (tester) async {
    final m = _model([
      '⏺ 表：',
      '',
      '  名称  │ ${'很长的说明' * 8}',
      '  ──────┼──────',
      '  mean  │ 平均',
    ], hist: 0);
    await _pump(tester, m);
    final raw = find.descendant(
      of: find.byType(PhoneReadingView),
      matching: find.byWidgetPredicate((w) => w is SingleChildScrollView && w.scrollDirection == Axis.horizontal),
    );
    expect(raw, findsOneWidget);
    final sc = tester.state<ScrollableState>(find.descendant(of: raw, matching: find.byType(Scrollable)));
    expect(sc.position.maxScrollExtent, greaterThan(0));
    // The page itself does not scroll sideways: the vertical list is the only other scrollable.
    final lists = tester.widgetList<Scrollable>(find.byType(Scrollable)).where((s) => s.axis == Axis.horizontal);
    expect(lists, hasLength(1));
  });

  testWidgets('only the current screen', (tester) async {
    final m = _model(['⏺ 旧的一行。', '', '  留在屏上的行。', '  最后一行。'], hist: 0);
    m.apply(_scr(['', '  留在屏上的行。', '  最后一行。', '  新来的行。'], rev: 2, hist: 1));
    expect(m.lineAt(-1), isNotNull);
    await _pump(tester, m);
    expect(find.textContaining('旧的一行'), findsNothing);
    expect(find.textContaining('新来的行'), findsOneWidget);
  });

  testWidgets('one column, no speaker sides', (tester) async {
    final m = _model(['❯ 我说的话', '', '⏺ 它回的话', '', '⏺ Ran git diff', '', '  def f(x):', '      return x']);
    await _pump(tester, m);
    final lefts = <double>{
      for (final w in tester.widgetList<Text>(find.descendant(of: find.byType(PhoneReadingView), matching: find.byType(Text))))
        tester.getTopLeft(find.byWidget(w)).dx,
    };
    expect(lefts, hasLength(1));
  });

  group('links', () {
    late List<TermTarget> opened;
    setUp(() => opened = []);

    /// The words that are underlined, each with its recognizer.
    Map<String, GestureRecognizer?> links(WidgetTester tester) {
      final out = <String, GestureRecognizer?>{};
      final all = find.descendant(of: find.byType(PhoneReadingView), matching: find.byType(RichText));
      for (final w in tester.widgetList<RichText>(all)) {
        w.text.visitChildren((s) {
          if (s is TextSpan && s.style?.decoration == TextDecoration.underline) out[s.text!] = s.recognizer;
          return true;
        });
      }
      return out;
    }

    Future<void> tap(WidgetTester tester, String words) => tester.tapOnText(find.textRange.ofSubstring(words));

    testWidgets('a_path_in_prose_can_be_tapped', (tester) async {
      await _pump(tester, _model(['⏺ 写好了 docs/a.md，你看一下。']), files: [_docs], onOpen: opened.add);
      expect(links(tester).keys, ['docs/a.md']);
      await tap(tester, '你看一下');
      expect(opened, isEmpty);
      await tap(tester, 'docs/a.md');
      // At once: there is no double tap here to wait for.
      final t = opened.single as FileTarget;
      expect((t.file, t.written), (_docs, 'docs/a.md'));
    });

    testWidgets('a_url_in_a_tool_block_can_be_tapped', (tester) async {
      await _pump(tester, _model(['⏺ Fetch(https://example.com/x)']), onOpen: opened.add);
      await tap(tester, 'https://example.com/x');
      expect((opened.single as UrlTarget).url, 'https://example.com/x');
    });

    testWidgets('in headings, code and timing lines too, also after a scroll sideways', (tester) async {
      final m = _model([
        '## docs/a.md', '', //
        '  Worked for 3s, docs/a.md', '',
        "  final wide = open('${'x' * 60}', 'docs/a.md');", '  return wide',
      ], hist: 0);
      await _pump(tester, m, files: [_docs], onOpen: opened.add);
      final spans = find.textRange.ofSubstring('docs/a.md');
      expect(spans, findsNWidgets(3));
      // The newest block comes first; its path is beyond the right edge.
      await tester.tapOnText(spans.at(1));
      await tester.tapOnText(spans.at(2));
      expect(opened, hasLength(2));
      await tester.drag(
          find.byWidgetPredicate((w) => w is SingleChildScrollView && w.scrollDirection == Axis.horizontal), const Offset(-1200, 0));
      await tester.pumpAndSettle();
      expect(opened, hasLength(2), reason: 'a drag is no tap');
      await tester.tapOnText(spans.at(0));
      expect(opened, hasLength(3));
    });

    testWidgets('without_files_the_text_is_as_before', (tester) async {
      final m = _model(['⏺ 写好了 docs/a.md，在 https://example.com/x 。']);
      await _pump(tester, m, onOpen: opened.add);
      expect(links(tester).keys, ['https://example.com/x'], reason: 'no file is known');
      await _pump(tester, m, files: [_docs]);
      expect(links(tester), isEmpty, reason: 'nobody opens them');
      expect(find.text('写好了 docs/a.md，在 https://example.com/x 。'), findsOneWidget);
    });

    testWidgets('a tap holds while the screen goes on, and what is gone is let go', (tester) async {
      var alive = 0;
      void count(ObjectEvent e) {
        if (e.object is! TapGestureRecognizer) return;
        if (e is ObjectCreated) alive++;
        if (e is ObjectDisposed) alive--;
      }

      FlutterMemoryAllocations.instance.addListener(count);
      addTearDown(() => FlutterMemoryAllocations.instance.removeListener(count));
      final m = _model(['⏺ 写好了 docs/a.md。', '', '']);
      await _pump(tester, m, files: [_docs], onOpen: opened.add);
      final first = links(tester).values.single;
      final before = alive;
      final g = await tester.startGesture(tester.getCenter(find.textContaining('docs/a.md')));
      m.apply(_scr(['⏺ 写好了 docs/a.md。', '', '  又来了一行 https://example.com/x 。'], rev: 2));
      await tester.pump();
      expect(links(tester)['docs/a.md'], same(first));
      expect(alive, before + 1);
      await g.up();
      expect(opened.single, isA<FileTarget>());
      m.apply(_scr(['⏺ 没有了。', '', ''], rev: 3));
      await tester.pump();
      expect(links(tester), isEmpty);
      expect(alive, before - 1);
      m.apply(_scr(['⏺ 写好了 docs/a.md。', '', ''], rev: 4));
      await tester.pump();
      expect(alive, before);
      await tester.pumpWidget(const SizedBox());
      expect(alive, lessThan(before));
    });
  });
}
