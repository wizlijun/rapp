// The model mark on the phone's home (model-tier spec §4): a row's `ai`, from the device's own list or the center
// service's row, reaches the cards and rows, which show it at the first line's right end and say it.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/widgets.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/model_mark.dart';
import 'package:rapp/ui/tokens.dart';

const _opus = AiRun(prog: 'claude', model: 'claude-opus-5-5', effort: 'high');

TermRow _row(String id, String state, {AiRun? ai, bool unread = true}) => TermRow(id, id, 'zsh', null, 1, 0, 100, false, unread,
    ps: TermPs(state, since: 1, seq: 1), fg: 'claude', ai: ai);

HomeModel _build({
  List<NeedItem> needs = const [],
  Map<String, TermList> lists = const {},
  List<(String, Map<String, Object?>)> sessions = const [],
}) =>
    buildHome(
      needs: needs,
      lists: lists,
      serviceSessions: sessions,
      serviceRows: const [],
      fromService: sessions.isNotEmpty,
      offline: const {},
      gotIt: const {},
      deviceName: (id) => id,
      sessionKeyOf: (d, t) => '$d/$t',
      termByOf: (d, t) => null,
      parentLives: (by) => null,
    );

void main() {
  final table = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
  setUpAll(() => ModelTable.current = table);

  test('a terminal row\'s ai reaches working rows, done cards and the done list', () {
    final m = _build(lists: {
      'A': TermList('A', terms: [_row('w', 'working', ai: _opus), _row('d', 'done', ai: _opus), _row('v', 'done')]),
    });
    expect(m.working.single.ai, _opus);
    expect(m.items.where((i) => i.termAt?.term == 'd').single.ai, _opus);
    expect(m.items.where((i) => i.termAt?.term == 'v').single.ai, isNull);
    expect(m.recentDone.where((d) => d.id.endsWith('d')).single.ai, _opus);
  });

  test('a waiting terminal takes its row\'s; the center service\'s rows are parsed too', () {
    final m = _build(
      needs: [NeedItem(NeedKind.terminal, 'w', 'w @ A：等确认', 1, device: 'A', title: 'w', at: 1, askKind: 'permission')],
      lists: {
        'A': TermList('A', terms: [_row('w', 'blocked', ai: _opus)]),
      },
    );
    expect(m.items.single.ai, _opus);

    final s = _build(sessions: [
      ('B', {
        'session': 'term:pty:1',
        'state': 'working',
        'at': 1,
        'ai': {'prog': 'codex', 'model': 'gpt-6.2-sol', 'effort': 'medium'},
      }),
      ('B', {'session': 'term:pty:2', 'state': 'working', 'at': 1}),
    ]);
    expect(s.working.map((w) => w.ai).toList(), [const AiRun(prog: 'codex', model: 'gpt-6.2-sol', effort: 'medium'), null]);
  });

  test('no ai, an AI CLI in front (SF-261213-04): the CLI with the model not read, from the device\'s list or the center '
      'service\'s row; zsh or vim, none', () {
    final list = termListFromJson({
      'terms': [
        for (final (id, fg, by) in [
          ('term:pty:1', 'claude', false),
          ('term:pty:2', 'codex', false),
          ('term:pty:3', 'agy', false),
          ('term:pty:4', 'opencode', false),
          ('term:pty:5', 'zsh', false),
          ('term:pty:6', 'vim', false),
          ('term:pty:7', 'claude', true),
        ])
          {
            'id': id,
            'fg': fg,
            'ps': {'state': 'done', 'since': 1, 'seq': 1},
            'unread': true,
            if (by) 'by': {'dev': 'A', 'name': 'h', 'term': 'term:pty:1'},
          },
      ],
    }, 'A');
    final m = _build(lists: {'A': list});
    AiRun? aiOf(String term) => m.items.where((i) => i.termAt?.term == term).single.ai;
    expect(aiOf('term:pty:1'), const AiRun(prog: 'claude'));
    expect(aiOf('term:pty:2'), const AiRun(prog: 'codex'));
    expect(aiOf('term:pty:3'), const AiRun(prog: 'agy'));
    expect(aiOf('term:pty:4'), const AiRun(prog: 'opencode'));
    expect(aiOf('term:pty:5'), isNull);
    expect(aiOf('term:pty:6'), isNull);
    expect(aiOf('term:pty:7'), const AiRun(prog: 'claude'));
    for (final term in ['term:pty:1', 'term:pty:2', 'term:pty:3', 'term:pty:4']) {
      expect(modelMarkOf(aiOf(term))?.text, '?', reason: term);
    }

    final s = _build(sessions: [
      ('B', {'session': 'term:pty:1', 'state': 'working', 'at': 1, 'fg': 'opencode'}),
      ('B', {'session': 'term:pty:2', 'state': 'working', 'at': 1, 'fg': 'zsh'}),
    ]);
    expect(s.working.map((w) => w.ai).toList(), [const AiRun(prog: 'opencode'), null]);
  });

  group('cards and rows', () {
    final item = HomeItem(
      kind: HomeKind.done,
      id: 'term\nA\nw',
      lamp: Lamp.idle,
      what: '做完了',
      program: 'claude',
      device: 'mini',
      line: '周报写好了',
      since: 1,
      button: HomeButton.gotIt,
      sessionKey: 'A/w',
      ai: _opus,
    );
    Widget app(Widget child) => MaterialApp(
          theme: themeDataFor(RappTheme.matrix),
          home: Scaffold(body: SizedBox(width: 360, child: child)),
        );

    testWidgets('the focus card: the mark on the first line, said with the card', (tester) async {
      final h = tester.ensureSemantics();
      final mark = modelMarkOf(_opus)!;
      await tester.pumpWidget(app(PhoneCard(item: item, onOpen: () {}, onButton: () {}, model: mark)));
      expect(find.text('Op·H'), findsOneWidget);
      final first = tester.getRect(find.textContaining('做完了 · claude'));
      // Its first line, where it wraps (sf-marks), not the middle of all its lines.
      expect(tester.getRect(find.byKey(const Key('model-mark'))).center.dy, lessThan(first.top + 14));
      expect(tester.getSemantics(find.byType(PhoneCard)).label, contains(mark.spoken));
      h.dispose();
    });

    testWidgets('a list row: the same', (tester) async {
      await tester.pumpWidget(app(PhoneRow(item: item, onTap: () {}, model: modelMarkOf(_opus))));
      expect(find.text('Op·H'), findsOneWidget);
      await tester.pumpWidget(app(PhoneRow(item: item, onTap: () {})));
      expect(find.byKey(const Key('model-mark')), findsNothing);
    });

    testWidgets('no ai, an AI CLI in front: the focus card and a row write ?', (tester) async {
      for (final prog in ['claude', 'codex', 'agy', 'opencode']) {
        final mark = modelMarkOf(aiRunOfRow(null, prog));
        await tester.pumpWidget(app(PhoneCard(item: item, onOpen: () {}, onButton: () {}, model: mark)));
        expect(find.descendant(of: find.byKey(const Key('model-mark')), matching: find.text('?')), findsOneWidget, reason: prog);
        await tester.pumpWidget(app(PhoneRow(item: item, onTap: () {}, model: mark)));
        expect(find.descendant(of: find.byKey(const Key('model-mark')), matching: find.text('?')), findsOneWidget, reason: prog);
      }
    });
  });
}
