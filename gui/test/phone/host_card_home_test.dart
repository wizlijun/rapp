import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show LogicalKeyboardKey;
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_presence.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_screen.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/ui/host_badge.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';

/// Presence by hand.
class _State extends MainState {
  _State({required super.hub, required super.data, required super.prefs, super.port});
  final presence = <String, HostPresence>{};

  @override
  HostPresence? hostPresenceOf(String deviceId) => presence[deviceId];
}

void main() {
  late Directory tmp;
  late FakeTransport t;
  late _State s;
  late PhoneNav nav;

  setUp(() => tmp = Directory.systemTemp.createTempSync('host_card_home_test'));
  tearDown(() {
    nav.dispose();
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  TermRow hostRow(String id, String state, {String? kind}) => TermRow(id, id, 'claude', null, 1, 0, 1, false, false,
      hostAgent: true, ps: TermPs(state, kind: kind, msg: kind == null ? '' : 'ok?', since: 10, seq: 1));

  Future<void> boot(WidgetTester tester, {String state = 'idle', String? kind, List<TermRow> crew = const []}) async {
    tester.view.physicalSize = const Size(390, 844);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    t = FakeTransport();
    final hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': 'mb', 'name': 'B 机'},
        {'id': 'ma', 'name': 'A 机'},
      ],
    });
    await tester.runAsync(() => Future<void>.delayed(Duration.zero));
    s = _State(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort());
    for (final id in ['mb', 'ma']) {
      hub.components[id] = [
        {'id': 'host', 'name': 'Host', 'on': true, 'supported': true, 'status': 'on'},
      ];
      hub.termLists[id] = TermList(id, terms: [hostRow('term:pty:h$id', state, kind: kind), if (id == 'ma') ...crew]);
      s.presence[id] = HostPresence(HostKind.on, id == 'ma' ? '小甲' : '小乙', termId: 'term:pty:h$id');
    }
    nav = PhoneNav(s);
    addTearDown(() => tester.pumpWidget(const SizedBox()));
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: Scaffold(body: HomeScreen(state: s, nav: nav)),
    ));
    s.notifyListeners();
    await tester.pump();
  }

  Finder card(String id) => find.byKey(Key('phone-host-$id'));

  testWidgets('host_card_on_top', (tester) async {
    await boot(tester, state: 'blocked', kind: 'permission');
    expect(card('ma'), findsOneWidget);
    expect(card('mb'), findsOneWidget);
    expect(tester.getTopLeft(card('ma')).dy, lessThan(tester.getTopLeft(card('mb')).dy));
    expect(tester.getTopLeft(card('mb')).dy, lessThan(tester.getTopLeft(find.textContaining('件等你')).dy));
  });

  testWidgets('host_not_in_working_rows', (tester) async {
    await boot(tester, state: 'working');
    expect(card('ma'), findsOneWidget);
    expect(find.text('在干活的'), findsNothing);
    expect(find.textContaining('个在干活'), findsNothing);
  });

  testWidgets('crew_right_under_its_host_card_one_level_in', (tester) async {
    // A 机's Host opened c1, c1 opened c2; both work. They follow A 机's card, not the 「在干活的」 rows.
    TermRow w(String id, String by) => TermRow(id, id, 'zsh', null, 1, 0, 1, false, false,
        fg: 'codex', by: TermBy('ma', by, by), ps: const TermPs('working', since: 10, seq: 1));
    await boot(tester, crew: [w('term:pty:c1', 'term:pty:hma'), w('term:pty:c2', 'term:pty:c1')]);
    final c1 = find.byKey(const Key('phone-crew-ma/term:pty:c1')), c2 = find.byKey(const Key('phone-crew-ma/term:pty:c2'));
    expect(c1, findsOneWidget);
    expect(c2, findsOneWidget);
    final a = tester.getRect(card('ma'));
    expect(tester.getRect(c1).top, greaterThanOrEqualTo(a.bottom));
    expect(tester.getRect(c2).top, greaterThan(tester.getRect(c1).top));
    expect(tester.getRect(c2).bottom, lessThanOrEqualTo(tester.getRect(card('mb')).top));
    // The row's text one level in under the card, what c1 opened one more.
    double textLeft(Finder f) => tester.getTopLeft(find.descendant(of: f, matching: find.byType(Text)).first).dx;
    expect(textLeft(c1), a.left + 16);
    expect(textLeft(c2), a.left + 32);
    expect(find.text('在干活的'), findsNothing);
    expect(find.textContaining('由 '), findsNothing);
    // Still counted as working.
    expect(find.textContaining('2 个在干活'), findsOneWidget);
    await tester.tap(c1);
    await tester.pump();
    expect(nav.now, PhoneView.session);
  });

  testWidgets('only_crew_works_no_empty_list_and_the_count_row_takes_you_there', (tester) async {
    // Nothing waits, nothing else works: only the Host's crew. No 「我的设备」 as if the page were empty, and
    // 「1 个在干活」 is a row that does something: it scrolls to the crew under the Host card.
    await boot(tester, crew: [
      TermRow('term:pty:c1', 'c1', 'zsh', null, 1, 0, 1, false, false,
          fg: 'codex', by: const TermBy('ma', 'term:pty:hma', 'h'), ps: const TermPs('working', since: 10, seq: 1)),
    ]);
    expect(find.text('我的设备'), findsNothing);
    final count = find.ancestor(of: find.textContaining('1 个在干活'), matching: find.byType(InkWell)).first;
    expect(tester.widget<InkWell>(count).onTap, isNotNull);
    await tester.tap(count);
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.byKey(const Key('phone-crew-ma/term:pty:c1')).hitTestable(), findsOneWidget);
  });

  testWidgets('working_host_without_card_keeps_its_row', (tester) async {
    await boot(tester, state: 'working');
    // B 机's Host has no card (its presence not known here): its working row stays, marked Host.
    s.presence.remove('mb');
    s.notifyListeners();
    await tester.pump();
    expect(card('ma'), findsOneWidget);
    expect(card('mb'), findsNothing);
    expect(find.text('在干活的'), findsOneWidget);
    expect(find.textContaining('1 个在干活'), findsOneWidget);
    expect(find.textContaining('B 机'), findsWidgets);
    expect(find.byType(HostBadge), findsOneWidget);
  });

  Color frame(WidgetTester tester, String id) => ((tester
          .widget<Container>(find.descendant(of: card(id), matchRoot: true, matching: find.byWidgetPredicate((w) => w is Container && w.decoration is BoxDecoration && (w.decoration! as BoxDecoration).border is Border)).first)
          .decoration! as BoxDecoration)
      .border! as Border)
      .top
      .color;

  testWidgets('waiting_host_frame_accent', (tester) async {
    await boot(tester, state: 'blocked', kind: 'permission');
    final tk = RappTokens.of(tester.element(card('ma')));
    expect(find.byKey(const Key('host-card-bar')), findsNothing);
    expect(frame(tester, 'ma'), tk.accent);
    expect(frame(tester, 'mb'), tk.accent);
  });

  testWidgets('idle_host_frame_plain', (tester) async {
    await boot(tester);
    final tk = RappTokens.of(tester.element(card('ma')));
    expect(find.byKey(const Key('host-card-bar')), findsNothing);
    expect(frame(tester, 'ma'), tk.line);
  });

  testWidgets('same_device_names_by_id', (tester) async {
    await boot(tester);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': 'mb', 'name': '同名'},
        {'id': 'ma', 'name': '同名'},
      ],
    });
    await tester.runAsync(() => Future<void>.delayed(Duration.zero));
    expect(s.hostDevicesOn(), ['ma', 'mb']);
  });

  testWidgets('host_waiting_shows_both', (tester) async {
    await boot(tester, state: 'blocked', kind: 'permission');
    expect(card('ma'), findsOneWidget);
    expect(find.textContaining('件等你'), findsOneWidget);
    expect(find.textContaining('ok?'), findsWidgets);
  });

  testWidgets('host_card_menu', (tester) async {
    await boot(tester);
    List<Key?> rows() => [
          for (final w in tester.widgetList<InkWell>(
              find.descendant(of: find.byKey(const Key('card-menu')), matching: find.byType(InkWell))))
            w.key,
        ];
    await tester.longPress(card('ma'));
    await tester.pump(const Duration(milliseconds: 500));
    expect(find.text('设置…'), findsOneWidget);
    expect(rows().first, const Key('host-menu-settings'));
    // 下岗…, then 退出 last as on every card (SF-261215-01).
    expect([...rows()].sublist([...rows()].length - 2), const [Key('host-menu-retire'), Key('menu-quit')]);
    expect(find.text('下岗…'), findsOneWidget);
    // Closed, its 「⋯」 opens the same menu.
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    for (var i = 0; i < 10; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(find.byKey(const Key('card-menu')), findsNothing);
    await tester.tap(find.byKey(const Key('more-phone-host-ma')));
    await tester.pump(const Duration(milliseconds: 500));
    expect(rows().first, const Key('host-menu-settings'));
  });

  testWidgets('fits_phone', (tester) async {
    await boot(tester, state: 'blocked', kind: 'permission');
    expect(tester.takeException(), isNull);
  });

  testWidgets('host_card_model_mark', (tester) async {
    // The Host's model is its card's mark, from its terminal's row; the title is its name alone (model-tier spec §4).
    ModelTable.current = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
    await boot(tester);
    s.hub!.termLists['ma'] = TermList('ma', terms: [
      TermRow('term:pty:hma', 'term:pty:hma', 'claude', null, 1, 0, 1, false, false,
          hostAgent: true,
          ps: const TermPs('idle', since: 10, seq: 1),
          ai: const AiRun(prog: 'claude', model: 'claude-opus-5-5', effort: 'high')),
    ]);
    s.notifyListeners();
    await tester.pump();
    expect(find.descendant(of: card('ma'), matching: find.text('Op·H')), findsOneWidget);
    expect(find.descendant(of: card('ma'), matching: find.text('小甲')), findsOneWidget);
    expect(find.descendant(of: card('ma'), matching: find.textContaining('(')), findsNothing);
    expect(find.descendant(of: card('mb'), matching: find.byKey(const Key('model-mark'))), findsNothing);
  });

  testWidgets('host_card_model_unknown', (tester) async {
    // SF-261213-04: a Host terminal with claude in front whose row has no `ai` (started before its device read models)
    // writes ?.
    ModelTable.current = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
    await boot(tester);
    s.hub!.termLists['ma'] = termListFromJson({
      'terms': [
        {
          'id': 'term:pty:hma',
          'name': 'term:pty:hma',
          'fg': 'claude',
          'host_agent': true,
          'ps': {'state': 'idle', 'since': 10, 'seq': 1},
        },
      ],
    }, 'ma');
    s.notifyListeners();
    await tester.pump();
    final mark = find.descendant(of: card('ma'), matching: find.byKey(const Key('model-mark')));
    expect(find.descendant(of: mark, matching: find.text('?')), findsOneWidget);
  });

  testWidgets('crew_row_model_unknown', (tester) async {
    // SF-261213-04: a crew row with codex in front and no `ai` writes ? too.
    ModelTable.current = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
    final crew = termListFromJson({
      'terms': [
        {
          'id': 'term:pty:c1',
          'name': 'c1',
          'fg': 'codex',
          'by': {'dev': 'ma', 'name': 'h', 'term': 'term:pty:hma'},
          'ps': {'state': 'working', 'since': 10, 'seq': 1},
        },
      ],
    }, 'ma')
        .terms;
    await boot(tester, crew: crew);
    final row = find.byKey(const Key('phone-crew-ma/term:pty:c1'));
    expect(row, findsOneWidget);
    final mark = find.descendant(of: row, matching: find.byKey(const Key('model-mark')));
    expect(find.descendant(of: mark, matching: find.text('?')), findsOneWidget);
  });
}
