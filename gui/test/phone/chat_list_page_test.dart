import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_project_names.dart';
import 'package:rapp/chat/chat_source.dart';
import 'package:rapp/chat/everyone_model.dart';
import 'package:rapp/chat/everyone_page.dart' show EveryoneLoad;
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/chat_list_page.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/ui/host_avatar.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';

class FakeSource implements ChatSource {
  FakeSource(this.hosts);
  List<Map<String, Object?>> hosts;
  final seats = <List<String>>[];

  @override
  Future<ChatBoard> ls() async =>
      ChatBoard.fromJson({'hosts': hosts, 'honor': hosts.where((h) => h['honor'] == true).firstOrNull?['device']});
  @override
  Future<ChatLog> log(String device, {int limit = 20, List<ChatSend> sent = const []}) async => ChatLog(device: device);
  @override
  Future<void> seen(String device) async {}
  @override
  Future<ChatSend> say(String? device, String text, {bool queue = false, String? trace}) async => ChatSend.notSent(text, 'x');
  @override
  Future<void> stop(String device) async {}
  @override
  Future<void> unsay(String device, int heldId) async {}
  @override
  Future<void> seat(List<String> order) async => seats.add(order);
  final honored = <String>[];
  @override
  Future<int> first() async => 6;

  @override
  Future<void> setFirst(int n) async {}

  @override
  Future<void> honor(String device) async {
    honored.add(device);
    hosts = [for (final h in hosts) {...h, 'honor': h['device'] == device}];
  }
}

Map<String, Object?> h(String d, int seat, {String status = 'idle', int? since}) =>
    {'device': d, 'device_name': 'dev-$d', 'name': 'Host$d', 'status': status, 'seat': seat, 'since': since, 'last': {'at': 1, 'text': '最近一句 $d', 'who': 'host'}};

void main() {
  late Directory tmp;
  late MainState s;
  late PhoneNav nav;
  setUp(() {
    tmp = Directory.systemTemp.createTempSync('chat_list');
    s = MainState(hub: null, data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort());
    nav = PhoneNav(s);
  });
  tearDown(() {
    nav.dispose();
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Future<void> show(WidgetTester tester, FakeSource src) async {
    await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(body: ChatListPage(state: s, nav: nav, source: src, refresh: const Duration(hours: 1)))));
    await tester.pump();
    await tester.pump();
  }

  List<String> order(WidgetTester tester) {
    final rows = find.byWidgetPredicate((w) => w.key is ValueKey<String> && (w.key as ValueKey<String>).value.startsWith('chat-row-'));
    final list = [for (final e in rows.evaluate()) ((e.widget.key as ValueKey<String>).value.substring(9), tester.getTopLeft(find.byWidget(e.widget)).dy)];
    list.sort((a, b) => a.$2.compareTo(b.$2));
    return [for (final (d, _) in list) d];
  }

  testWidgets('needs_you_rows_float_others_keep_seats', (tester) async {
    final src = FakeSource([h('a', 0), h('b', 1, status: 'working'), h('c', 2, status: 'needs_you', since: 30), h('d', 3, status: 'needs_you', since: 10)]);
    await show(tester, src);
    expect(order(tester), ['d', 'c', 'a', 'b']);
    expect(find.text('最近一句 a'), findsOneWidget);
    // A state that changes does not move the others.
    src.hosts = [h('a', 0, status: 'offline'), h('b', 1, status: 'news'), h('c', 2), h('d', 3)];
    await show(tester, src);
    await tester.pumpWidget(const SizedBox());
    await show(tester, src);
    expect(order(tester), ['a', 'b', 'c', 'd']);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('drag_writes_seat_order', (tester) async {
    final src = FakeSource([h('a', 0), h('b', 1), h('c', 2)]);
    await show(tester, src);
    final from = tester.getCenter(find.byKey(const Key('chat-open-a')));
    final g = await tester.startGesture(from);
    await tester.pump(const Duration(seconds: 1));
    await g.moveBy(const Offset(0, 300), timeStamp: const Duration(milliseconds: 100));
    await tester.pump();
    await g.up();
    await tester.pumpAndSettle();
    expect(src.seats, [
      ['b', 'c', 'a']
    ]);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a long press let go where it began is the seat menu: 设为上位, ticked on the one that has it', (tester) async {
    final src = FakeSource([h('a', 0), h('b', 1)]);
    await show(tester, src);
    final w = lookupChatL10n(const Locale('zh'));
    Future<void> press(String d) async {
      final g = await tester.startGesture(tester.getCenter(find.byKey(Key('chat-open-$d'))));
      await tester.pump(const Duration(seconds: 1));
      await g.up();
      await tester.pumpAndSettle();
    }

    await press('b');
    expect(src.seats, isEmpty, reason: 'no drag');
    expect(find.text(w.chatSetHonor), findsOneWidget);
    await tester.tap(find.byKey(const Key('chat-seat-honor-b')));
    await tester.pumpAndSettle();
    expect(src.honored, ['b']);
    // Fetched again: the one in the seat of honour is ticked, and picking it again asks nothing.
    await press('b');
    expect(tester.widget<CheckedPopupMenuItem<String>>(find.byKey(const Key('chat-seat-honor-b'))).checked, isTrue);
    await tester.tap(find.byKey(const Key('chat-seat-honor-b')));
    await tester.pumpAndSettle();
    expect(src.honored, ['b']);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets("a row: the Host's roles as tags after its name, projects by their names, never their ids", (tester) async {
    final src = FakeSource([
      {...h('a', 0), 'roles': [{'role': 'pm', 'project': 'uuid-1'}, {'role': 'pm', 'project': 'uuid-2'}, {'role': 'gardener'}]},
      h('b', 1),
    ]);
    await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: ChatProjectNames(
          nameOf: (p) => {'uuid-1': 'rApp', 'uuid-2': 'wiz'}[p],
          child: Scaffold(body: ChatListPage(state: s, nav: nav, source: src, refresh: const Duration(hours: 1))),
        )));
    await tester.pump();
    await tester.pump();
    expect(find.byKey(const Key('chat-role-tag-a-PM · rApp · wiz')), findsOneWidget);
    expect(find.byKey(const Key('chat-role-tag-a-畅想家')), findsOneWidget);
    expect(find.textContaining('uuid-'), findsNothing);
    expect(find.byWidgetPredicate((w) => w.key is Key && '${w.key}'.contains('chat-role-tag-b')), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  test('a move keeps the seats of those that wait', () {
    final hosts = [for (final x in [h('a', 0), h('b', 1, status: 'needs_you'), h('c', 2)]) ChatHost.fromJson(x)!];
    // Shown b, a, c: a dragged below c.
    expect(chatSeatsAfterMove(hosts, 'a', null), ['b', 'c', 'a']);
    // c dragged above a (the row after it on show).
    expect(chatSeatsAfterMove(hosts, 'c', 'a'), ['c', 'a', 'b']);
  });

  testWidgets('the group chat is the top row and opens its page', (tester) async {
    final src = FakeSource([h('a', 0), h('b', 1, status: 'offline')]);
    var asked = 0;
    await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(
            body: ChatListPage(
          state: s,
          nav: nav,
          source: src,
          everyone: ({pair, sent = const []}) async {
            asked++;
            return Everyone.fromJson({'hosts': [{'device': 'a', 'name': 'Hosta'}], 'lead': 'a', 'rows': []});
          },
          refresh: const Duration(hours: 1),
        ))));
    await tester.pump();
    await tester.pump();
    final row = find.byKey(const Key('everyone-row'));
    expect(row, findsOneWidget);
    expect(tester.getTopLeft(row).dy, lessThan(tester.getTopLeft(find.byKey(const ValueKey('chat-row-a'))).dy));
    await tester.tap(row);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('everyone-page')), findsOneWidget);
    expect(asked, 1);
    expect(find.byKey(const Key('chat-stop')), findsNothing);
    await tester.tap(find.byKey(const Key('everyone-close')));
    await tester.pumpAndSettle();
  });

  testWidgets('each row has the Host\'s avatar (its maze without a picture), not its first letter', (tester) async {
    await show(tester, FakeSource([h('a', 0), h('b', 1, status: 'needs_you', since: 5)]));
    for (final d in ['a', 'b']) {
      final av = tester.widget<HostAvatar>(find.descendant(of: find.byKey(Key('chat-mark-$d')), matching: find.byType(HostAvatar)));
      expect(av.id, d);
      expect(av.name, 'Host$d');
    }
    expect(find.descendant(of: find.byKey(const Key('chat-mark-a')), matching: find.text('H')), findsNothing);
    // As big whatever the ring says.
    expect(tester.getSize(find.descendant(of: find.byKey(const Key('chat-mark-a')), matching: find.byType(HostAvatar))),
        tester.getSize(find.descendant(of: find.byKey(const Key('chat-mark-b')), matching: find.byType(HostAvatar))));
    await tester.pumpWidget(const SizedBox());
  });

  Future<void> showWith(WidgetTester tester, FakeSource src, {Future<MetricBoard> Function()? metrics, EveryoneLoad? everyone}) async {
    await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(
            body: ChatListPage(
                key: UniqueKey(), state: s, nav: nav, source: src, metrics: metrics, everyone: everyone, refresh: const Duration(hours: 1)))));
    await tester.pump();
    await tester.pump();
  }

  testWidgets('a line another Host sent says from whom (sketch 09); the Host\'s own answer does not', (tester) async {
    await show(tester, FakeSource([
      h('a', 0),
      {...h('b', 1), 'last': {'at': 100, 'text': '这个点子帮我记一下'}, 'from_host': {'device': 'a', 'label': 'x', 'num': '3', 'at': 100}},
      {...h('c', 2), 'last': {'at': 200, 'text': '记好了', 'who': 'host'}, 'from_host': {'device': 'a', 'label': 'x', 'at': 100}},
      {...h('d', 3), 'last': {'at': 100, 'text': '看一下'}, 'from_host': {'device': 'zz', 'label': '小弟甲', 'at': 100}},
    ]));
    String line(String d) => tester.widget<Text>(find.byKey(Key('chat-line-$d'))).textSpan!.toPlainText();
    expect(line('b'), '来自 Hosta 这个点子帮我记一下', reason: 'its Host\'s name, from the list');
    expect(line('c'), '记好了');
    expect(line('d'), '来自 小弟甲 看一下', reason: 'not on the list: what the line calls the terminal');
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('answers not seen: a small secondary number at the end, no news (东家 12-25)', (tester) async {
    await show(tester, FakeSource([{...h('a', 0), 'unseen': 3}]));
    final t = RappTokens.of(tester.element(find.byType(ChatListPage)));
    final n = tester.widget<Text>(find.byKey(const Key('chat-unseen-a')));
    expect((n.data, n.style?.color), ('3', t.muted));
    expect(tester.widget<Text>(find.byKey(const Key('chat-line-a'))).style?.color, t.muted);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('有话说: its line in the body colour, the others secondary (spec §5.3)', (tester) async {
    await show(tester, FakeSource([h('a', 0, status: 'news'), h('b', 1)]));
    final t = RappTokens.of(tester.element(find.byType(ChatListPage)));
    Color? ink(String d) => tester.widget<Text>(find.byKey(Key('chat-line-$d'))).style?.color;
    expect(ink('a'), t.text);
    expect(ink('b'), t.muted);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('bars: two short ones under each avatar, the owner\'s two in the title bar; 还没接入 without data', (tester) async {
    await showWith(tester, FakeSource([h('a', 0), h('b', 1)]));
    expect(find.byKey(const Key('chat-owner-metrics')), findsOneWidget);
    expect(find.byKey(const Key('metric-me-note')), findsOneWidget);
    expect(tester.widget<Text>(find.byKey(const Key('metric-me-note'))).data, '还没接入');
    expect(find.byKey(const Key('metric-a-note')), findsOneWidget, reason: 'nothing to ask: never linked');
    var asks = 0;
    MetricBoard board() => MetricBoard.fromJson({
          'metrics': [
            {'who': 'a', 'name': 'load', 'abbr': 'LD', 'value': 20, 'at': 1, 'ttl': 60},
            {'who': 'a', 'name': 'quota', 'abbr': 'TK', 'value': 45, 'at': 1, 'ttl': 60, 'level': 'danger'},
            {'who': 'me', 'name': 'hp', 'abbr': 'HP', 'value': 78, 'at': 1, 'ttl': 60},
            {'who': 'me', 'name': 'at', 'abbr': 'AT', 'value': 40, 'at': 1, 'ttl': 60},
          ],
          'pick': {'me': ['hp', 'at']},
        });
    await showWith(tester, FakeSource([h('a', 0), h('b', 1)]), metrics: () async {
      asks++;
      return board();
    });
    await tester.pump();
    expect(asks, greaterThan(0));
    expect(find.byKey(const Key('metric-me-note')), findsNothing, reason: 'both have data');
    expect(find.descendant(of: find.byKey(const Key('chat-owner-metrics')), matching: find.text('HP')), findsOneWidget, reason: 'the owner\'s with abbreviations');
    expect(find.byKey(const Key('metric-a-note')), findsNothing);
    expect(find.descendant(of: find.byKey(const Key('chat-metrics-a')), matching: find.text('LD')), findsNothing, reason: 'rows: no abbreviation');
    expect(find.byKey(const Key('metric-b-note')), findsOneWidget, reason: 'b has none');
    // Under the avatar, as wide as it.
    expect(tester.getSize(find.byKey(const Key('chat-metrics-a'))).width, tester.getSize(find.byKey(const Key('chat-mark-a'))).width);
    expect(tester.getTopLeft(find.byKey(const Key('chat-metrics-a'))).dy, greaterThan(tester.getBottomLeft(find.byKey(const Key('chat-mark-a'))).dy));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('words from the home page that did not go: the group chat opens with them in its input, and why', (tester) async {
    nav.everyoneDraft = (text: '帮我看看', why: '还没有接话的人。用 @ 点一位');
    await showWith(tester, FakeSource([h('a', 0)]),
        everyone: ({pair, sent = const []}) async => Everyone.fromJson({'hosts': [{'device': 'a', 'name': 'Hosta'}], 'rows': []}));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('everyone-page')), findsOneWidget);
    expect(tester.widget<TextField>(find.byKey(const Key('everyone-input'))).controller!.text, '帮我看看');
    expect(find.text('还没有接话的人。用 @ 点一位'), findsOneWidget);
    expect(nav.everyoneDraft, isNull, reason: 'taken once');
    await tester.tap(find.byKey(const Key('everyone-close')));
    await tester.pumpAndSettle();
  });

  testWidgets('a Host this phone does not reach (rt-reach): its row grey and says so, never 「离线」; a real offline one still does', (tester) async {
    final src = FakeSource([
      h('a', 0),
      {...h('b', 1, status: 'offline'), 'error': 'not reached'},
      h('c', 2, status: 'offline'),
    ]);
    await show(tester, src);
    expect(order(tester), ['a', 'b', 'c'], reason: 'every seat');
    expect(find.text('本机没连上它 · 最近一句 b'), findsOneWidget);
    expect(find.text('离线 · 最近一句 c'), findsOneWidget);
    expect(find.textContaining('离线 · 最近一句 b'), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });
}
