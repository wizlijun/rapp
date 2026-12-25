import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_source.dart';
import 'package:rapp/chat/everyone_model.dart';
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
  Future<ChatBoard> ls() async => ChatBoard.fromJson({'hosts': hosts});
  @override
  Future<ChatLog> log(String device, {int limit = 20, List<ChatSend> sent = const []}) async => ChatLog(device: device);
  @override
  Future<void> seen(String device) async {}
  @override
  Future<ChatSend> say(String? device, String text, {bool queue = false}) async => ChatSend.notSent(text, 'x');
  @override
  Future<void> stop(String device) async {}
  @override
  Future<void> unsay(String device, int heldId) async {}
  @override
  Future<void> seat(List<String> order) async => seats.add(order);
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
}
