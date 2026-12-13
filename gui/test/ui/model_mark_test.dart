// The model mark on cards (model-tier spec §4): the four tiers' looks, 贵, the ?, the makers' icons, where the mark
// sits on a card's first line, and which cards have one.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/card_detail.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/card_menu.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/local_terms.dart' show termRowCard;
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/model_mark.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/session_model.dart';
import 'package:rapp/ui/svg_path.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/vendor_mark_paths.dart';

import '../fakes.dart';
import 'helpers.dart';

final _mark = find.byKey(const Key('model-mark'));
final _box = find.byKey(const Key('model-mark-box'));
final _pricey = find.byKey(const Key('model-mark-pricey'));

void main() {
  final table = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
  setUpAll(() => ModelTable.current = table);

  ModelMarkInfo info(String? model, {String? effort, String prog = 'claude'}) =>
      markOf(AiRun(prog: prog, model: model, effort: effort), table);

  group('the box', () {
    test('each tier by how full it is, in the theme\'s own text, muted and line', () {
      for (final theme in RappTheme.values.where((th) => th != RappTheme.paper)) {
        final t = tokensFor(theme);
        expect(modelBoxLook(info('claude-fable-5-2', effort: 'high'), t),
            ModelBoxLook(fill: t.muted.withValues(alpha: .42), border: t.muted, text: t.text), reason: '$theme top');
        expect(modelBoxLook(info('claude-opus-5-5', effort: 'high'), t),
            ModelBoxLook(fill: t.muted.withValues(alpha: .22), border: t.muted.withValues(alpha: .7), text: t.muted),
            reason: '$theme strong');
        expect(modelBoxLook(info('claude-sonnet-5-5', effort: 'high'), t), ModelBoxLook(border: t.line, text: t.muted),
            reason: '$theme mid');
        expect(modelBoxLook(info('claude-haiku-5-5', effort: 'medium'), t),
            ModelBoxLook(border: t.line, dashed: true, text: t.muted.withValues(alpha: .7)), reason: '$theme light');
        // Not read, or not in the table: the faint attention colour.
        final warn = ModelBoxLook(border: t.warn.withValues(alpha: .45), text: t.warn.withValues(alpha: .85));
        expect(modelBoxLook(info(null), t), warn, reason: '$theme ?');
        expect(modelBoxLook(info('mystery-9'), t), warn, reason: '$theme unknown model');
      }
    });

    // SF-261213-10: Paper has no faint fills. 顶级 a solid black block with white words, 强 a solid frame, 中 a dashed
    // one, 轻 no frame; ? a solid orange frame and orange words. All four and ? told apart without colour.
    test('Paper: the tiers by shape, nothing see-through', () {
      final t = tokensFor(RappTheme.paper);
      expect(modelBoxLook(info('claude-fable-5-2', effort: 'high'), t), ModelBoxLook(fill: t.text, border: t.text, text: t.bg));
      expect(modelBoxLook(info('claude-opus-5-5', effort: 'high'), t), ModelBoxLook(border: t.text, text: t.text));
      expect(modelBoxLook(info('claude-sonnet-5-5', effort: 'high'), t), ModelBoxLook(border: t.text, dashed: true, text: t.text));
      expect(modelBoxLook(info('claude-haiku-5-5', effort: 'medium'), t), ModelBoxLook(border: Colors.transparent, text: t.muted));
      final warn = ModelBoxLook(border: t.warn, text: t.warn);
      expect(modelBoxLook(info(null), t), warn);
      expect(modelBoxLook(info('mystery-9'), t), warn);
      // On a picked card's black block: white, 顶级 a white block with black words.
      expect(modelBoxLook(info('claude-fable-5-2', effort: 'high'), t, onBlock: true), ModelBoxLook(fill: t.bg, border: t.bg, text: t.text));
      expect(modelBoxLook(info('claude-opus-5-5', effort: 'high'), t, onBlock: true), ModelBoxLook(border: t.bg, text: t.bg));
      expect(modelBoxLook(info(null), t, onBlock: true), ModelBoxLook(border: t.bg, text: t.bg));
      // Not on Paper, onBlock changes nothing.
      final c = tokensFor(RappTheme.westworld);
      expect(modelBoxLook(info('claude-fable-5-2', effort: 'high'), c, onBlock: true), modelBoxLook(info('claude-fable-5-2', effort: 'high'), c));
    });

    for (final theme in RappTheme.values.where((th) => th != RappTheme.paper)) {
      testWidgets('drawn: 17 high, 12 px at 500, 4 a side, corners at most 3 ($theme)', (tester) async {
        final t = tokensFor(theme);
        for (final (model, effort) in [('claude-fable-5-2', 'high'), ('claude-opus-5-5', 'high'), ('claude-sonnet-5-5', 'high')]) {
          final i = info(model, effort: effort);
          await tester.pumpWidget(wrap(ModelMark(i), theme: theme));
          await tester.pumpAndSettle();
          final look = modelBoxLook(i, t);
          final box = tester.widget<DecoratedBox>(find.descendant(of: _box, matching: find.byType(DecoratedBox)).first);
          final d = box.decoration as BoxDecoration;
          expect(d.color, look.fill, reason: model);
          expect(d.border, Border.all(color: look.border), reason: model);
          expect(d.borderRadius, BorderRadius.circular(t.r < 3 ? t.r : 3));
          expect(tester.getSize(_box).height, modelMarkBoxHeight);
          final text = tester.widget<Text>(find.descendant(of: _box, matching: find.byType(Text)));
          expect(text.style!.fontSize, 12);
          expect(text.style!.fontWeight, FontWeight.w500);
          expect(text.style!.color, look.text);
          // The theme's own glow on the words: only Terminal has one.
          expect(text.style!.shadows ?? const <Shadow>[], t.textGlow);
          final w = tester.getSize(find.descendant(of: _box, matching: find.byType(Text))).width;
          expect(tester.getSize(_box).width, w + 8);
          expect(find.descendant(of: _mark, matching: find.byType(CustomPaint)).evaluate().where((e) {
            final p = (e.widget as CustomPaint).foregroundPainter;
            return p is ModelDashedFrame;
          }), isEmpty);
        }
        // 轻: no fill, a dashed frame in line.
        await tester.pumpWidget(wrap(ModelMark(info('claude-haiku-5-5', effort: 'medium')), theme: theme));
        await tester.pumpAndSettle();
        final dashed = tester
            .widgetList<CustomPaint>(find.descendant(of: _box, matching: find.byType(CustomPaint)))
            .map((c) => c.foregroundPainter)
            .whereType<ModelDashedFrame>()
            .single;
        expect(dashed.color, t.line);
        final d = tester.widget<DecoratedBox>(find.descendant(of: _box, matching: find.byType(DecoratedBox)).first).decoration
            as BoxDecoration;
        expect((d.color, d.border), (null, null));
      });
    }

    testWidgets('the words: model·depth', (tester) async {
      await tester.pumpWidget(wrap(ModelMark(info('claude-opus-5-5', effort: 'high'))));
      expect(find.text('Op·H'), findsOneWidget);
    });
  });

  group('贵', () {
    testWidgets('only at 顶级 or MX: 11 px bold muted, 5 left of the icon', (tester) async {
      final t = tokensFor(RappTheme.matrix);
      await tester.pumpWidget(wrap(ModelMark(info('claude-fable-5-2', effort: 'high'))));
      expect(_pricey, findsOneWidget);
      final s = tester.widget<Text>(_pricey).style!;
      expect((s.fontSize, s.fontWeight, s.color), (11, FontWeight.bold, t.muted));
      final icon = tester.getRect(find.byKey(const Key('vendor-mark-anthropic')));
      expect(icon.left - tester.getRect(_pricey).right, 5);
      expect(tester.getRect(_box).left - icon.right, 4);

      await tester.pumpWidget(wrap(ModelMark(info('claude-opus-5-5', effort: 'max'))));
      expect(_pricey, findsOneWidget, reason: 'MX');
      for (final (m, e) in [('claude-opus-5-5', 'high'), ('claude-sonnet-5-5', 'high'), ('claude-haiku-5-5', 'low')]) {
        await tester.pumpWidget(wrap(ModelMark(info(m, effort: e))));
        expect(_pricey, findsNothing, reason: '$m $e');
      }
    });
  });

  group('?', () {
    testWidgets('a known maker: its icon and ?; none known: only ?', (tester) async {
      await tester.pumpWidget(wrap(ModelMark(info(null, prog: 'codex'))));
      expect(find.text('?'), findsOneWidget);
      expect(find.byKey(const Key('vendor-mark-openai')), findsOneWidget);
      final d = tester.widget<DecoratedBox>(find.descendant(of: _box, matching: find.byType(DecoratedBox)).first).decoration
          as BoxDecoration;
      final t = tokensFor(RappTheme.matrix);
      expect(d.color, isNull);
      expect(d.border, Border.all(color: t.warn.withValues(alpha: .45)));

      await tester.pumpWidget(wrap(ModelMark(info(null, prog: 'agy'))));
      expect(find.text('?'), findsOneWidget);
      expect(find.byType(VendorMark), findsNothing);
      expect(_pricey, findsNothing);
    });
  });

  group('the makers\' icons', () {
    test('every path parses; OpenAI fills even-odd', () {
      for (final d in [anthropicSvg, openaiSvg, geminiSvg, deepseekSvg]) {
        final b = parseSvgPath(d).getBounds();
        // On the 24 grid (the bounds take in curve control points, a little outside it).
        expect(b.left, greaterThanOrEqualTo(-0.5));
        expect(b.top, greaterThanOrEqualTo(-0.5));
        expect(b.right, lessThanOrEqualTo(24.5));
        expect(b.bottom, lessThanOrEqualTo(24.5));
      }
      expect(vendorPath(Vendor.openai).fillType, PathFillType.evenOdd);
      expect(vendorPath(Vendor.anthropic).fillType, PathFillType.nonZero);
    });

    testWidgets('13 px in muted; Gemini drawn 10% bigger in the same room', (tester) async {
      for (final theme in RappTheme.values) {
        for (final v in Vendor.values) {
          await tester.pumpWidget(wrap(VendorMark(v), theme: theme));
          await tester.pumpAndSettle();
          final f = find.byKey(Key('vendor-mark-${v.name}'));
          expect(tester.getSize(f), const Size.square(13));
          final p = tester.widget<CustomPaint>(f).painter! as VendorMarkPainter;
          expect(p.color, tokensFor(theme).muted);
          expect(vendorMarkScale(v), v == Vendor.google ? 1.1 : 1.0);
        }
      }
    });
  });

  group('on a card', () {
    final menu = CardMenu(detail: CardDetail(lines: cardLines(title: 'x', kind: CardKind.cli)));
    Widget card({String title = '审查登录改动', ModelMarkInfo? model, HostLook? host, double width = 256, CardMenu? m}) => wrap(
          SizedBox(
            width: width,
            child: SessionCard(
              frameKey: const Key('f'),
              lamp: Lamp.active,
              title: title,
              second: const Text('claude · 在干活'),
              spoken: '$title，claude · 在干活',
              model: model,
              host: host,
              menu: m ?? menu,
            ),
          ),
        );

    testWidgets('first line, right end 8 from the border, lined up with the 「⋯」', (tester) async {
      await tester.pumpWidget(card(model: info('claude-opus-5-5', effort: 'high')));
      final frame = tester.getRect(find.byKey(const Key('f')));
      final mark = tester.getRect(_mark);
      expect(frame.right - 1 - mark.right, 8);
      final more = tester.getRect(find.byType(CardMoreGlyph));
      expect(mark.right, more.right - 6);
      // On the title's line, above the second.
      final title = tester.getRect(find.text('审查登录改动'));
      expect(mark.center.dy, closeTo(title.center.dy, 1));
      expect(mark.bottom, lessThanOrEqualTo(tester.getRect(find.text('claude · 在干活')).top + 1));
    });

    testWidgets('narrow: the title is cut first, the mark stays whole, 8 apart at least', (tester) async {
      final wide = info('claude-fable-5-2', effort: 'max');
      await tester.pumpWidget(card(model: wide, width: 400));
      final whole = tester.getSize(_mark);
      await tester.pumpWidget(card(title: '架构评审：同步层重写方案', model: wide, width: 220));
      expect(tester.takeException(), isNull);
      expect(tester.getSize(_mark), whole);
      final title = find.text('架构评审：同步层重写方案');
      expect(tester.widget<Text>(title).overflow, TextOverflow.ellipsis);
      expect(tester.getRect(_mark).left - tester.getRect(title).right, greaterThanOrEqualTo(8));
      expect(_pricey, findsOneWidget);
    });

    testWidgets('no model: no mark, the title as before', (tester) async {
      await tester.pumpWidget(card());
      expect(_mark, findsNothing);
    });

    testWidgets('the Host card: its name alone, no brackets, the mark at the right', (tester) async {
      await tester.pumpWidget(card(
          host: const HostLook(deviceId: 'd1', name: '小明'), model: info('claude-opus-5-5', effort: 'high')));
      expect(find.text('小明'), findsOneWidget);
      expect(find.textContaining('('), findsNothing);
      expect(find.textContaining('（'), findsNothing);
      expect(find.text('Op·H'), findsOneWidget);
    });

    testWidgets('a screen reader hears the model with the card', (tester) async {
      final h = tester.ensureSemantics();
      final i = info('claude-opus-5-5', effort: 'high');
      await tester.pumpWidget(card(model: i));
      expect(tester.getSemantics(find.byKey(const Key('f'))).label, contains(i.spoken));
      h.dispose();
    });
  });

  group('which cards', () {
    late FakeTransport t;
    late HubClient hub;
    late MainState s;
    late Directory tmp;

    setUp(() async {
      tmp = Directory.systemTemp.createTempSync('model_mark_test');
      t = FakeTransport();
      hub = HubClient(t);
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': 'A', 'name': 'mini'},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
    });

    tearDown(() {
      s.dispose();
      tmp.deleteSync(recursive: true);
    });

    TermRow row(String id, {AiRun? ai, String fg = 'zsh'}) =>
        TermRow(id, 'rapp', fg, null, 1, 0, 1, false, false, fg: fg, ai: ai);

    SessionEntry entry(String app, {String appName = 'claude'}) => SessionEntry(
          sid: 1,
          id: 'A',
          app: app,
          appName: appName,
          device: 'mini',
          path: 'lan',
          lamp: Lamp.active,
        );

    Widget block(SessionEntry e) => wrap(SizedBox(width: 260, child: SessionBlock(state: s, entry: e)));

    testWidgets('a terminal with an AI CLI in front has it, and its detail says 模型', (tester) async {
      hub.termLists['A'] = TermList('A', terms: [
        row('term:pty:1', fg: 'claude', ai: const AiRun(prog: 'claude', model: 'claude-sonnet-5-5', effort: 'high')),
      ]);
      await tester.pumpWidget(block(entry('term:pty:1')));
      expect(find.text('So·H'), findsOneWidget);
      final detail = tester.widget<SessionCard>(find.byType(SessionCard)).menu!.detail!;
      expect(detail.facts.where((f) => f.label == '模型').single.value, info('claude-sonnet-5-5', effort: 'high').spoken);
    });

    testWidgets('a terminal with no AI CLI in front, and a GUI card: none', (tester) async {
      hub.termLists['A'] = TermList('A', terms: [row('term:pty:1', fg: 'vim')]);
      await tester.pumpWidget(block(entry('term:pty:1')));
      expect(_mark, findsNothing);
      expect(tester.widget<SessionCard>(find.byType(SessionCard)).menu!.detail!.facts.where((f) => f.label == '模型'),
          isEmpty);
      await tester.pumpWidget(block(entry('com.apple.Safari', appName: 'Safari')));
      expect(_mark, findsNothing);
    });

    // SF-261213-04: a row with no `ai` (its terminal started before its device read models) and one of the AI CLIs in
    // front still marks ?, on every card; any other program in front, none.
    TermRow parsed(String fg, {bool host = false, bool crew = false}) => termListFromJson({
          'terms': [
            {
              'id': 'term:pty:7',
              'name': 'old',
              'fg': fg,
              if (host) 'host_agent': true,
              if (crew) 'by': {'dev': 'A', 'name': '森太一', 'term': 'term:pty:1'},
            },
          ],
        }, 'A')
            .terms
            .single;

    testWidgets('no ai, an AI CLI in front: ? on a terminal\'s card, for claude, codex, agy and opencode', (tester) async {
      for (final prog in ['claude', 'codex', 'agy', 'opencode']) {
        final r = parsed(prog);
        expect(r.ai, AiRun(prog: prog), reason: prog);
        hub.termLists['A'] = TermList('A', terms: [r]);
        await tester.pumpWidget(block(entry('term:pty:7', appName: prog)));
        expect(find.descendant(of: _mark, matching: find.text('?')), findsOneWidget, reason: prog);
        expect(tester.widget<SessionCard>(find.byType(SessionCard)).menu!.detail!.facts.where((f) => f.label == '模型').single.value,
            '模型读不到', reason: prog);
        // The 本机 row card the same.
        await tester.pumpWidget(wrap(SizedBox(width: 260, child: Builder(builder: (c) => termRowCard(c, r)))));
        expect(find.descendant(of: _mark, matching: find.text('?')), findsOneWidget, reason: '$prog row');
      }
      // The maker's icon where the CLI tells it.
      await tester.pumpWidget(wrap(SizedBox(width: 260, child: Builder(builder: (c) => termRowCard(c, parsed('claude'))))));
      expect(find.byKey(const Key('vendor-mark-anthropic')), findsOneWidget);
    });

    testWidgets('no ai, an AI CLI in front: ? on the Host card and a crew card', (tester) async {
      const look = HostLook(deviceId: 'A', name: '森太一');
      final host = parsed('claude', host: true);
      hub.termLists['A'] = TermList('A', terms: [host]);
      // The Host slot with the session open, and from its row.
      await tester.pumpWidget(wrap(SizedBox(width: 260, child: SessionBlock(state: s, entry: entry('term:pty:7'), host: look))));
      expect(find.descendant(of: _mark, matching: find.text('?')), findsOneWidget);
      await tester.pumpWidget(wrap(SizedBox(width: 260, child: Builder(builder: (c) => termRowCard(c, host, host: look)))));
      expect(find.descendant(of: _mark, matching: find.text('?')), findsOneWidget);
      // A crew card: a terminal the Host opened.
      final crew = parsed('codex', crew: true);
      expect(crew.by?.term, 'term:pty:1');
      hub.termLists['A'] = TermList('A', terms: [crew]);
      await tester.pumpWidget(block(entry('term:pty:7', appName: 'codex')));
      expect(find.descendant(of: _mark, matching: find.text('?')), findsOneWidget);
      await tester.pumpWidget(wrap(SizedBox(width: 260, child: Builder(builder: (c) => termRowCard(c, crew)))));
      expect(find.descendant(of: _mark, matching: find.text('?')), findsOneWidget);
    });

    testWidgets('no ai, zsh or vim in front: no mark', (tester) async {
      for (final fg in ['zsh', 'vim', '-zsh', 'node']) {
        final r = parsed(fg);
        expect(r.ai, isNull, reason: fg);
        hub.termLists['A'] = TermList('A', terms: [r]);
        await tester.pumpWidget(block(entry('term:pty:7', appName: fg)));
        expect(_mark, findsNothing, reason: fg);
        await tester.pumpWidget(wrap(SizedBox(width: 260, child: Builder(builder: (c) => termRowCard(c, r)))));
        expect(_mark, findsNothing, reason: '$fg row');
      }
    });

    testWidgets('an ai the row carries wins: its model, not ?', (tester) async {
      final r = termListFromJson({
        'terms': [
          {
            'id': 'term:pty:7',
            'fg': 'claude',
            'ai': {'prog': 'claude', 'model': 'claude-opus-5-5', 'effort': 'high'},
          },
        ],
      }, 'A')
          .terms
          .single;
      hub.termLists['A'] = TermList('A', terms: [r]);
      await tester.pumpWidget(block(entry('term:pty:7')));
      expect(find.text('Op·H'), findsOneWidget);
    });

    testWidgets('a terminal row card (本机, the Host slot) takes its row\'s', (tester) async {
      final r = row('term:pty:9', fg: 'codex', ai: const AiRun(prog: 'codex'));
      await tester.pumpWidget(wrap(SizedBox(width: 260, child: Builder(builder: (c) => termRowCard(c, r)))));
      expect(find.text('?'), findsOneWidget);
      expect(find.byKey(const Key('vendor-mark-openai')), findsOneWidget);
      await tester.pumpWidget(wrap(SizedBox(width: 260, child: Builder(builder: (c) => termRowCard(c, row('term:pty:8'))))));
      expect(_mark, findsNothing);
    });
  });
}
