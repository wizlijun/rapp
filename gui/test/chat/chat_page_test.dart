import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/chat_drafts.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_page.dart';
import 'package:rapp/chat/chat_project_names.dart';
import 'package:rapp/chat/chat_pinned_ask.dart';
import 'package:rapp/chat/chat_source.dart';
import 'package:rapp/chat/chat_words.dart';
import 'package:rapp/ui/tokens.dart';

class FakeSource implements ChatSource {
  FakeSource({required this.host, List<Map<String, Object?>>? rows, this.staleAt}) : rows = rows ?? [];
  Map<String, Object?> host;
  List<Map<String, Object?>> rows;
  int? staleAt;
  final said = <String>[];
  final queued = <bool>[];
  Map<String, Object?> Function(String text) answer = (_) => {'ok': true, 'result': 'sent', 'when': 'now', 'sent_at': 100};
  int stops = 0, seens = 0;
  List<Map<String, Object?>> held = [];
  final unsays = <int>[];
  bool unsayFails = false;

  /// [paged]: only the last `limit` turns come, `more` when there were others (as the service gives them); what was asked.
  bool paged = false;
  final limits = <int>[];

  @override
  Future<ChatBoard> ls() async => ChatBoard.fromJson({'hosts': [host]});
  @override
  Future<ChatLog> log(String device, {int limit = 20, List<ChatSend> sent = const []}) async {
    limits.add(limit);
    final some = paged && rows.length > limit ? rows.sublist(rows.length - limit) : rows;
    return ChatLog.fromJson(
        device, {'device': device, 'name': host['name'], 'rows': some, 'more': some.length < rows.length, 'stale_at': staleAt, 'held': held});
  }
  @override
  Future<void> seen(String device) async => seens++;
  @override
  Future<ChatSend> say(String? device, String text, {bool queue = false, String? trace}) async {
    said.add(text);
    queued.add(queue);
    return ChatSend.fromJson(text, answer(text), queue: queue);
  }

  @override
  Future<void> stop(String device) async => stops++;
  @override
  Future<void> unsay(String device, int heldId) async {
    if (unsayFails) throw ChatException('not queued');
    unsays.add(heldId);
    held = [for (final h in held) h['id'] == heldId ? {...h, 'state': 'void', 'why': 'cancelled', 'ended': 200} : h];
  }
  @override
  Future<void> seat(List<String> order) async {}
  @override
  Future<int> first() async => 6;

  @override
  Future<void> setFirst(int n) async {}

  @override
  Future<void> honor(String device) async {}
}

Map<String, Object?> host(String status, {Map<String, Object?>? ask}) =>
    {'device': 'mac2', 'device_name': 'mac2', 'name': '森·太一', 'status': status, 'seat': 0, 'ask': ask, 'term': 'term:pty:1'};

Map<String, Object?> turn(int at, String text, String answer) =>
    {'kind': 'turn', 'at': at, 'who': {'kind': 'me'}, 'text': text, 'answer': {'at': at + 1, 'text': answer}};

Widget app(Widget child) => MaterialApp(theme: themeDataFor(RappTheme.matrix), home: Scaffold(body: child));

Future<void> open(WidgetTester tester, FakeSource s,
    {Key? key,
    Widget Function(BuildContext, ChatHost)? askCard,
    bool Function()? onTerminal,
    Future<bool> Function(ChatHost, String)? answer,
    int? turnAt,
    bool still = false,
    Duration refresh = const Duration(hours: 1)}) async {
  final page =
      ChatPage(key: key, source: s, device: 'mac2', askCard: askCard, onTerminal: onTerminal, answer: answer, refresh: refresh, turnAt: turnAt);
  await tester.pumpWidget(
      app(still ? Builder(builder: (c) => MediaQuery(data: MediaQuery.of(c).copyWith(disableAnimations: true), child: page)) : page));
  await tester.pump();
  await tester.pump();
}

/// The chat list's scroll position.
ScrollPosition listAt(WidgetTester tester) =>
    tester.state<ScrollableState>(find.descendant(of: find.byKey(const Key('chat-list')), matching: find.byType(Scrollable)).first).position;

/// Whether the turn at [at] is lit (a tap on one line opened the chat at it, rt-handle).
bool lit(WidgetTester tester, int at) {
  final f = find.byKey(Key('chat-turn-$at'));
  if (f.evaluate().isEmpty) return false;
  final d = tester.widget<AnimatedContainer>(f).decoration;
  return d is BoxDecoration && d.color != null && d.color!.a > 0;
}

Future<void> close(WidgetTester tester) async {
  await tester.pumpWidget(const SizedBox());
  await tester.pump(const Duration(seconds: 5));
}

InkWell inkOf(WidgetTester tester, String key) => tester.widget<InkWell>(find.byKey(Key(key)));

void main() {
  group('where it opens (rt-handle, 东家 12-26)', () {
    // 30 turns of three lines each: more than the window holds, so where it opens shows.
    List<Map<String, Object?>> many(int n) => [for (var i = 0; i < n; i++) turn(1000 + i * 10, '第 $i 句', '回答 $i\n第二行\n第三行')];

    testWidgets('opened at a line: it is brought a little below the middle, lit for a moment', (tester) async {
      final s = FakeSource(host: host('idle'), rows: many(30));
      await open(tester, s, turnAt: 1000 + 15 * 10);
      await tester.pump();
      await tester.pump();
      final list = tester.getRect(find.byKey(const Key('chat-list')));
      final row = tester.getRect(find.byKey(const Key('chat-said-1150')));
      expect(row.center.dy, greaterThan(list.top + list.height * .45), reason: 'a little below the middle');
      expect(row.bottom, lessThan(list.bottom), reason: 'all of its first line in sight');
      expect(listAt(tester).pixels, lessThan(listAt(tester).maxScrollExtent), reason: 'not the end');
      expect(lit(tester, 1150), isTrue);
      expect(lit(tester, 1160), isFalse);
      await tester.pump(chatTurnLit + const Duration(milliseconds: 100));
      expect(lit(tester, 1150), isFalse, reason: 'for a moment only');
      expect(s.limits, [20], reason: 'it was among the turns that came');
      await close(tester);
    });

    testWidgets('older than what came: one page more, then there', (tester) async {
      final s = FakeSource(host: host('idle'), rows: many(30))..paged = true;
      await open(tester, s, turnAt: 1000 + 3 * 10);
      await tester.pump();
      await tester.pump();
      await tester.pump();
      expect(s.limits, [20, 40]);
      expect(find.byKey(const Key('chat-said-1030')), findsOneWidget);
      final list = tester.getRect(find.byKey(const Key('chat-list')));
      final row = tester.getRect(find.byKey(const Key('chat-said-1030')));
      expect(row.top, greaterThanOrEqualTo(list.top));
      expect(row.bottom, lessThanOrEqualTo(list.bottom));
      expect(lit(tester, 1030), isTrue);
      await close(tester);
    });

    testWidgets('kept at the page it grew to when asked again', (tester) async {
      final s = FakeSource(host: host('idle'), rows: many(30))..paged = true;
      await open(tester, s, turnAt: 1030, refresh: const Duration(seconds: 5));
      await tester.pump();
      await tester.pump();
      await tester.pump(const Duration(seconds: 5));
      expect(s.limits.take(3), [20, 40, 40]);
      expect(find.byKey(const Key('chat-said-1030')), findsOneWidget);
      await close(tester);
    });

    testWidgets('nowhere to be found: the end, no error', (tester) async {
      final s = FakeSource(host: host('idle'), rows: many(30))..paged = true;
      await open(tester, s, turnAt: 5);
      await tester.pump();
      await tester.pump();
      await tester.pump();
      expect(s.limits, [20, 40], reason: 'one page more, no more');
      expect(listAt(tester).pixels, listAt(tester).maxScrollExtent);
      expect(find.byKey(const Key('chat-error')), findsNothing);
      expect([for (var i = 0; i < 30; i++) lit(tester, 1000 + i * 10)], everyElement(isFalse));
      await close(tester);
    });

    testWidgets('not there and nothing older: the end at once', (tester) async {
      final s = FakeSource(host: host('idle'), rows: many(12))..paged = true;
      await open(tester, s, turnAt: 5);
      await tester.pump();
      expect(s.limits, [20]);
      expect(listAt(tester).pixels, listAt(tester).maxScrollExtent);
      await close(tester);
    });

    testWidgets('opened at a Host (a seat, a row, a name): the end, the latest line, an answer not seen or not', (tester) async {
      final s = FakeSource(host: {...host('idle'), 'seen_at': 1000}, rows: many(30));
      await open(tester, s);
      await tester.pump();
      expect(listAt(tester).maxScrollExtent, greaterThan(0));
      expect(listAt(tester).pixels, listAt(tester).maxScrollExtent);
      final list = tester.getRect(find.byKey(const Key('chat-list')));
      expect(tester.getRect(find.byKey(const Key('chat-answer-1290'))).bottom, lessThanOrEqualTo(list.bottom));
      await close(tester);
    });

    testWidgets('减少动画 (and Paper): brought there, never lit', (tester) async {
      final s = FakeSource(host: host('idle'), rows: many(30));
      await open(tester, s, turnAt: 1150, still: true);
      await tester.pump();
      await tester.pump();
      final list = tester.getRect(find.byKey(const Key('chat-list')));
      final row = tester.getRect(find.byKey(const Key('chat-said-1150')));
      expect(row.center.dy, greaterThan(list.top + list.height * .45));
      expect(row.bottom, lessThan(list.bottom));
      expect(lit(tester, 1150), isFalse);
      await close(tester);
    });
  });

  testWidgets('pinned_ask_stays_while_scrolling', (tester) async {
    final s = FakeSource(
        host: host('needs_you', ask: {'msg': '发 0.15.240？', 'kind': 'permission', 'seq': 7}),
        rows: [for (var i = 0; i < 40; i++) turn(i * 10, '第 $i 句', '回答 $i')]);
    await open(tester, s, askCard: (_, h) => TextButton(key: const Key('ans'), onPressed: () {}, child: Text('好 ${h.ask!.seq}')));
    expect(find.text('◆ 森·太一 等你'), findsOneWidget);
    expect(find.text('发 0.15.240？'), findsOneWidget);
    expect(find.byKey(const Key('chat-input')), findsNothing, reason: 'no way to answer with words: the card only');
    final at = tester.getTopLeft(find.byKey(const Key('chat-pinned-ask')));
    await tester.drag(find.byKey(const Key('chat-list')), const Offset(0, 600));
    await tester.pump();
    await tester.drag(find.byKey(const Key('chat-list')), const Offset(0, -300));
    await tester.pump();
    expect(tester.getTopLeft(find.byKey(const Key('chat-pinned-ask'))), at);
    expect(find.text('好 7'), findsOneWidget);
    await close(tester);
  });

  testWidgets('while it waits, words typed answer it: never said, back in the box when they did not go', (tester) async {
    final answers = <(int?, String)>[];
    var ok = false;
    final s = FakeSource(host: host('needs_you', ask: {'msg': '用哪个分支？', 'kind': 'question', 'seq': 9}));
    await open(tester, s, answer: (h, text) async {
      answers.add((h.ask?.seq, text));
      return ok;
    });
    expect(find.byKey(const Key('chat-pinned-ask')), findsOneWidget);
    expect(find.text('说一句，或写要怎么改…'), findsOneWidget);
    expect(find.text('你在回答：用哪个分支？'), findsOneWidget, reason: 'over the input (sketch 11)');
    expect(find.byKey(const Key('chat-stop')).hitTestable(), findsOneWidget);
    expect(tester.widget<InkWell>(find.byKey(const Key('chat-stop'))).onTap, isNull);
    await tester.enterText(find.byKey(const Key('chat-input')), '用 main');
    await tester.pump();
    await tester.tap(find.byKey(const Key('chat-say')));
    await tester.pump();
    await tester.pump();
    expect(answers, [(9, '用 main')]);
    expect(s.said, isEmpty, reason: 'an answer is never a 说');
    expect(tester.widget<TextField>(find.byKey(const Key('chat-input'))).controller!.text, '用 main');
    expect(find.byKey(const Key('chat-answer-not')), findsOneWidget);
    ok = true;
    await tester.tap(find.byKey(const Key('chat-say')));
    await tester.pump();
    await tester.pump();
    expect(tester.widget<TextField>(find.byKey(const Key('chat-input'))).controller!.text, '');
    await close(tester);
  });

  testWidgets('a line held for the end of the turn says so and can be taken back', (tester) async {
    // Claude Code at work: 排到后面 is kept by its device until the turn is done (spec §9).
    final s = FakeSource(host: host('working'), rows: [turn(10, '先跑门禁', '在跑')]);
    s.answer = (_) => {'ok': true, 'result': 'held', 'when': 'held', 'held_id': 3, 'sent_at': 100};
    await open(tester, s);
    await tester.enterText(find.byKey(const Key('chat-input')), '跑完看一下日志');
    await tester.pump();
    s.held = [{'id': 3, 'text': '跑完看一下日志', 'at': 100, 'state': 'waiting'}];
    await tester.tap(find.byKey(const Key('chat-say')));
    await tester.pump();
    await tester.pump();
    expect(find.text('跑完看一下日志'), findsOneWidget, reason: 'once, not as a send and a held line both');
    expect(find.text('排着，这一轮完了送'), findsOneWidget);
    await tester.tap(find.byKey(const Key('chat-unsay')));
    await tester.pump();
    await tester.pump();
    expect(s.unsays, [3]);
    expect(tester.widget<TextField>(find.byKey(const Key('chat-input'))).controller!.text, '跑完看一下日志', reason: 'its words back in the box');
    expect(find.text('撤回了，没送'), findsOneWidget);
    expect(find.byKey(const Key('chat-unsay')), findsNothing);
    await close(tester);
  });

  testWidgets('a held line that went nowhere says why, and one that went in is the turn', (tester) async {
    final s = FakeSource(host: host('idle'), rows: [turn(10, '先跑门禁', '好了')]);
    s.held = [
      {'id': 2, 'text': '重启前排的', 'at': 50, 'ended': 60, 'state': 'void', 'why': 'restarted'},
      {'id': 1, 'text': '先跑门禁', 'at': 5, 'ended': 9, 'state': 'sent', 'why': 'sent'},
      {'id': 0, 'text': '更早的', 'at': 1, 'ended': 2, 'state': 'void', 'why': 'host changed'},
    ];
    await open(tester, s);
    expect(find.text('没送 · 设备重启了，排着的这句作废了'), findsOneWidget);
    expect(find.text('先跑门禁'), findsOneWidget, reason: 'the turn only');
    expect(find.text('更早的'), findsNothing, reason: 'turns came after it');
    expect(find.byKey(const Key('chat-unsay')), findsNothing);
    await close(tester);
  });

  testWidgets('taking back a line that went in meanwhile says so', (tester) async {
    final s = FakeSource(host: host('working'))..unsayFails = true;
    s.held = [{'id': 4, 'text': '一会儿看', 'at': 100, 'state': 'waiting'}];
    await open(tester, s);
    await tester.tap(find.byKey(const Key('chat-unsay')));
    await tester.pump();
    await tester.pump();
    expect(find.byKey(const Key('chat-unsay-not')), findsOneWidget);
    expect(find.text('没撤成 · 它可能已经送进去了'), findsOneWidget);
    await close(tester);
  });

  testWidgets('a card out of a seat shows the question alone', (tester) async {
    await tester.pumpWidget(app(const ChatPinnedAsk(ask: ChatAsk(msg: '发吗？'), child: SizedBox())));
    expect(find.text('发吗？'), findsOneWidget);
    expect(find.textContaining('你在回答'), findsNothing);
  });

  testWidgets('buttons_wait_400ms', (tester) async {
    var taps = 0;
    Widget card(BuildContext _, ChatHost _) => TextButton(key: const Key('ans'), onPressed: () => taps++, child: const Text('好'));
    final s = FakeSource(host: host('needs_you', ask: {'msg': '删吗？', 'seq': 3}));
    await open(tester, s, askCard: card);
    await tester.tap(find.byKey(const Key('ans')), warnIfMissed: false);
    expect(taps, 0, reason: 'just came up: a tap meant for what was there before');
    await tester.pump(chatAskSettle);
    await tester.tap(find.byKey(const Key('ans')));
    expect(taps, 1);
    // Another question waits again.
    s.host = host('needs_you', ask: {'msg': '再删一个？', 'seq': 4});
    await open(tester, s, key: const Key('again'), askCard: card);
    await tester.tap(find.byKey(const Key('ans')), warnIfMissed: false);
    expect(taps, 1);
    await close(tester);
  });

  testWidgets('busy_default_queue: a tap on a working Host goes behind its turn, and says so', (tester) async {
    var queueFirst = true;
    final s = FakeSource(host: host('working'));
    await tester.pumpWidget(app(ChatPage(source: s, device: 'mac2', refresh: const Duration(hours: 1), queueFirst: () => queueFirst)));
    await tester.pump();
    await tester.pump();
    expect(find.descendant(of: find.byKey(const Key('chat-say')), matching: find.text('排到后面')), findsOneWidget);
    await tester.enterText(find.byKey(const Key('chat-input')), '这一轮完了看看日志');
    await tester.pump();
    expect(inkOf(tester, 'chat-say').onLongPress, isNotNull, reason: 'a long press still offers both');
    await tester.tap(find.byKey(const Key('chat-say')));
    await tester.pump();
    await tester.pump();
    expect(s.said, ['这一轮完了看看日志']);
    expect(s.queued, [true]);
    // Free: 说 is 说, whatever the setting.
    s.host = host('idle');
    await tester.pumpWidget(app(ChatPage(
        key: const Key('idle'), source: s, device: 'mac2', refresh: const Duration(hours: 1), queueFirst: () => queueFirst)));
    await tester.pump();
    await tester.pump();
    expect(find.descendant(of: find.byKey(const Key('chat-say')), matching: find.text('说')), findsOneWidget);
    await tester.enterText(find.byKey(const Key('chat-input')), '在吗');
    await tester.pump();
    await tester.tap(find.byKey(const Key('chat-say')));
    await tester.pump();
    await tester.pump();
    expect(s.queued, [true, false]);
    // The setting off (the default): a working Host is told at once.
    queueFirst = false;
    s.host = host('working');
    await tester.pumpWidget(app(ChatPage(
        key: const Key('off'), source: s, device: 'mac2', refresh: const Duration(hours: 1), queueFirst: () => queueFirst)));
    await tester.pump();
    await tester.pump();
    expect(find.descendant(of: find.byKey(const Key('chat-say')), matching: find.text('说')), findsOneWidget);
    await tester.enterText(find.byKey(const Key('chat-input')), '先停一下手');
    await tester.pump();
    await tester.tap(find.byKey(const Key('chat-say')));
    await tester.pump();
    await tester.pump();
    expect(s.queued, [true, false, false]);
    await close(tester);
  });

  testWidgets('stop_only_lit_while_working', (tester) async {
    final s = FakeSource(host: host('idle'));
    await open(tester, s);
    expect(inkOf(tester, 'chat-stop').onTap, isNull);
    await tester.enterText(find.byKey(const Key('chat-input')), '先别动');
    await tester.pump();
    expect(inkOf(tester, 'chat-say').onLongPress, isNull, reason: 'free: 说 and 排到后面 are the same');
    s.host = host('working');
    await open(tester, s, key: const Key('w'));
    await tester.tap(find.byKey(const Key('chat-stop')));
    await tester.pump();
    expect(s.stops, 1);
    await tester.enterText(find.byKey(const Key('chat-input')), '先别动');
    await tester.pump();
    expect(inkOf(tester, 'chat-say').onLongPress, isNotNull, reason: 'at work: 现在说 / 排到后面');
    await close(tester);
  });

  group('words kept while the app lives (phone-offline spec)', () {
    String input(WidgetTester tester) => tester.widget<TextField>(find.byKey(const Key('chat-input'))).controller!.text;
    Future<void> show(WidgetTester tester, FakeSource s, ChatDrafts drafts, String device, {String? draft}) async {
      await tester.pumpWidget(app(ChatPage(
          key: ValueKey(device), source: s, device: device, drafts: drafts, draft: draft, refresh: const Duration(hours: 1))));
      await tester.pump();
      await tester.pump();
    }

    testWidgets('a line that did not go is in the input again when the chat opens again; not in another one', (tester) async {
      final drafts = ChatDrafts();
      final s = FakeSource(host: host('working'))..answer = (_) => {'ok': false, 'result': 'failed', 'error': 'working', 'no_queue': true};
      await show(tester, s, drafts, 'mac2');
      await tester.enterText(find.byKey(const Key('chat-input')), '看一下日志');
      await tester.pump();
      await tester.tap(find.byKey(const Key('chat-say')));
      await tester.pump();
      await tester.pump();
      expect(input(tester), '看一下日志');
      await close(tester);
      await show(tester, s, drafts, 'mac2');
      expect(input(tester), '看一下日志');
      expect(s.said.length, 1, reason: 'kept, never said again by itself');
      await close(tester);
      await show(tester, s, drafts, 'mac3');
      expect(input(tester), '');
      await close(tester);
    });

    testWidgets('what is typed and not said is kept too; once it goes, nothing is', (tester) async {
      final drafts = ChatDrafts();
      final s = FakeSource(host: host('idle'));
      await show(tester, s, drafts, 'mac2');
      await tester.enterText(find.byKey(const Key('chat-input')), '还没写完');
      await tester.pump();
      await close(tester);
      await show(tester, s, drafts, 'mac2');
      expect(input(tester), '还没写完');
      await tester.tap(find.byKey(const Key('chat-say')));
      await tester.pump();
      await tester.pump();
      expect(s.said, ['还没写完']);
      await close(tester);
      await show(tester, s, drafts, 'mac2');
      expect(input(tester), '');
      await close(tester);
    });

    testWidgets('words handed in (a hold over the round table that did not go) come in front of what was kept', (tester) async {
      final drafts = ChatDrafts()..put(ChatDrafts.chat('mac2'), '之前写的');
      final s = FakeSource(host: host('idle'));
      await show(tester, s, drafts, 'mac2', draft: '刚才说的');
      expect(input(tester), '刚才说的\n之前写的');
      await close(tester);
    });
  });

  testWidgets('failed_line_goes_back_to_the_box', (tester) async {
    final s = FakeSource(host: host('working'))..answer = (_) => {'ok': false, 'result': 'failed', 'error': 'working', 'no_queue': true};
    await open(tester, s);
    await tester.enterText(find.byKey(const Key('chat-input')), '看一下日志');
    await tester.pump();
    await tester.tap(find.byKey(const Key('chat-say')));
    await tester.pump();
    await tester.pump();
    expect(s.said, ['看一下日志']);
    expect(tester.widget<TextField>(find.byKey(const Key('chat-input'))).controller!.text, '看一下日志');
    expect(find.text('没送到 · 它在忙，现在收不下'), findsOneWidget);
    expect(find.byKey(const Key('chat-wait-free')), findsOneWidget);
    // Never sent again by itself.
    await tester.pump(const Duration(seconds: 10));
    expect(s.said.length, 1);
    // 等它空了再送: tries here until it goes.
    await tester.tap(find.byKey(const Key('chat-wait-free')));
    await tester.pump();
    expect(find.byKey(const Key('chat-waiting')), findsOneWidget);
    await tester.pump(chatWaitGap);
    await tester.pump();
    expect(s.said.length, 2);
    s.answer = (_) => {'ok': true, 'result': 'sent', 'when': 'now', 'sent_at': 100};
    await tester.pump(chatWaitGap);
    await tester.pump();
    expect(s.said.length, 3);
    expect(find.byKey(const Key('chat-waiting')), findsNothing);
    expect(find.text('送进去了'), findsOneWidget);
    await close(tester);
  });

  testWidgets('a line said and then read is one line', (tester) async {
    final s = FakeSource(host: host('idle'), rows: [turn(10, '早', '早')]);
    await open(tester, s, refresh: const Duration(seconds: 2));
    expect(s.seens, 1, reason: 'opened: 有话说 goes');
    await tester.enterText(find.byKey(const Key('chat-input')), '发版吧');
    await tester.pump();
    await tester.tap(find.byKey(const Key('chat-say')));
    await tester.pump();
    await tester.pump();
    expect(find.text('送进去了'), findsOneWidget);
    s.rows = [...s.rows, {...turn(101, '发版吧', '好的'), 'read': true}];
    await tester.pump(const Duration(seconds: 2));
    await tester.pump();
    expect(find.text('发版吧'), findsOneWidget);
    expect(find.text('它读到了'), findsOneWidget);
    await close(tester);
  });

  testWidgets('offline_page_has_no_reply_bar', (tester) async {
    final s = FakeSource(host: host('offline'), rows: [turn(10, '早', '早')], staleAt: 9);
    await open(tester, s);
    expect(find.text('离线 · 上次看到的'), findsOneWidget);
    expect(find.byKey(const Key('chat-input')), findsNothing);
    expect(find.byKey(const Key('chat-reply-bar')), findsNothing);
    expect(s.seens, 0, reason: 'what was seen offline is not what it says now');
    await close(tester);
  });

  testWidgets('terminal not found says so, with try again', (tester) async {
    var found = false;
    final s = FakeSource(host: host('idle'));
    await open(tester, s, onTerminal: () => found);
    await tester.tap(find.byKey(const Key('chat-terminal')));
    await tester.pump();
    expect(find.text('找不到 森·太一 的终端。'), findsOneWidget);
    found = true;
    await tester.tap(find.text('再试一次'));
    await tester.pump();
    expect(find.byKey(const Key('chat-not-found')), findsNothing);
    await close(tester);
  });

  testWidgets('a long answer shows 6 lines and 看全文', (tester) async {
    final long = [for (var i = 1; i <= 9; i++) '第$i行'].join('\n');
    final s = FakeSource(host: host('idle'), rows: [turn(10, '说说', long)]);
    await open(tester, s);
    expect(tester.widget<Text>(find.byKey(const Key('chat-answer-10'))).data!.split('\n').length, 6);
    await tester.tap(find.byKey(const Key('chat-show-all-10')));
    await tester.pump();
    expect(tester.widget<Text>(find.byKey(const Key('chat-answer-10'))).data, long);
    await close(tester);
  });

  testWidgets('closeAtEnd: × at the right end, right of 进终端, and no ← (sketch 06)', (tester) async {
    var closed = 0;
    final s = FakeSource(host: host('idle'));
    await tester.pumpWidget(app(ChatPage(
        source: s, device: 'mac2', refresh: const Duration(hours: 1), onClose: () => closed++, onTerminal: () => true, closeAtEnd: true,
        top: const SizedBox(key: Key('covered-row'), height: 30))));
    await tester.pump();
    await tester.pump();
    expect(find.byIcon(Icons.arrow_back), findsNothing);
    expect(find.byIcon(Icons.close), findsOneWidget);
    expect(tester.getRect(find.byKey(const Key('chat-close'))).left, greaterThan(tester.getRect(find.byKey(const Key('chat-terminal'))).right - 1));
    expect(tester.widget<IconButton>(find.byKey(const Key('chat-close'))).tooltip, '收起聊天记录，回到圆桌');
    expect(tester.getRect(find.byKey(const Key('covered-row'))).bottom, lessThanOrEqualTo(tester.getRect(find.byKey(const Key('chat-title'))).top),
        reason: 'the row of covered Hosts is over the top bar (sketch 06)');
    await tester.tap(find.byKey(const Key('chat-close')));
    expect(closed, 1);
    // The phone: ← on the left, as before.
    await tester.pumpWidget(app(ChatPage(key: const Key('p'), source: s, device: 'mac2', refresh: const Duration(hours: 1), onClose: () {})));
    await tester.pump();
    expect(find.byIcon(Icons.arrow_back), findsOneWidget);
    expect(find.byIcon(Icons.close), findsNothing);
    await close(tester);
  });

  testWidgets('top bar: its avatar, the device and each role as a small tag', (tester) async {
    // The project by its id (a uuid): without the app's project list no name, and the id is never shown.
    const uuid = '03a2e4b0-1111-2222-3333-444455556666';
    final s = FakeSource(host: {
      ...host('needs_you', ask: {'msg': '发吗？', 'seq': 1}),
      'roles': [
        {'role': 'pm', 'project': uuid},
        {'role': 'gardener'},
      ],
    });
    await open(tester, s);
    expect(find.byKey(const Key('chat-top-avatar')), findsOneWidget);
    expect(find.byKey(const Key('chat-mark-needs-you')), findsOneWidget);
    expect(find.byKey(const Key('chat-role-PM')), findsOneWidget);
    expect(find.textContaining('03a2e4b0'), findsNothing);
    expect(find.byKey(const Key('chat-role-畅想家')), findsOneWidget);
    await tester.pumpWidget(app(ChatProjectNames(
        nameOf: (p) => p == uuid ? 'rapp' : null,
        child: ChatPage(key: const Key('named'), source: s, device: 'mac2', refresh: const Duration(hours: 1)))));
    await tester.pump();
    await tester.pump();
    expect(find.byKey(const Key('chat-role-PM · rapp')), findsOneWidget);
    // A long device name: the tags go to the next line, not under 「进终端」.
    s.host = {...s.host, 'device_name': 'bruce-mac-studio-in-the-back-room'};
    await tester.binding.setSurfaceSize(const Size(390, 844));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    await open(tester, s, key: const Key('long'), onTerminal: () => true);
    final term = tester.getRect(find.byKey(const Key('chat-terminal')));
    for (final k in ['chat-role-PM', 'chat-role-畅想家']) {
      expect(tester.getRect(find.byKey(Key(k))).right, lessThanOrEqualTo(term.left), reason: k);
    }
    await close(tester);
  });

  testWidgets('terminal not found and offline: ▲, an accent frame, a faint accent fill (sketch 07)', (tester) async {
    final s = FakeSource(host: host('idle'));
    await open(tester, s, onTerminal: () => false);
    await tester.tap(find.byKey(const Key('chat-terminal')));
    await tester.pump();
    final t = RappTokens.of(tester.element(find.byType(ChatPage)));
    BoxDecoration deco(String key) => tester.widget<Container>(find.byKey(Key(key))).decoration! as BoxDecoration;
    expect(find.descendant(of: find.byKey(const Key('chat-not-found')), matching: find.byKey(const Key('chat-banner-mark'))), findsOneWidget);
    expect((deco('chat-not-found').border! as Border).top.color, t.attention);
    expect(deco('chat-not-found').color, t.fade(t.attention, .13));
    final off = FakeSource(host: host('offline'), rows: [turn(10, '早', '早')], staleAt: 9);
    await open(tester, off, key: const Key('off'));
    expect(find.descendant(of: find.byKey(const Key('chat-offline')), matching: find.byKey(const Key('chat-banner-mark'))), findsOneWidget);
    expect((deco('chat-offline').border! as Border).top.color, t.attention);
    await close(tester);
  });

  testWidgets('each line has its time: 你 · 10:12, and after one from elsewhere', (tester) async {
    final at = DateTime.now().copyWith(hour: 10, minute: 12, second: 0).millisecondsSinceEpoch ~/ 1000;
    final s = FakeSource(host: host('idle'), rows: [
      turn(at, '合并能进吗', '能'),
      {'kind': 'turn', 'at': at + 60 * 19, 'who': {'kind': 'term', 'label': '小布'}, 'text': '看一下日志', 'answer': {'at': at + 60 * 20, 'text': '看了'}},
    ]);
    await open(tester, s);
    expect(find.text('你 · 10:12'), findsOneWidget);
    expect(find.textContaining('10:31'), findsOneWidget);
    expect(find.textContaining('（来自 小布） 看一下日志'), findsOneWidget);
    expect(chatClock(at - 86400, now: DateTime.fromMillisecondsSinceEpoch(at * 1000)), matches(RegExp(r'^\d\d-\d\d 10:12$')));
    await close(tester);
  });

  testWidgets('停 has its ■; 说 as wide while it goes behind the turn (03-chat-working-queue-first)', (tester) async {
    final s = FakeSource(host: host('working'));
    await tester.binding.setSurfaceSize(const Size(390, 844));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    await tester.pumpWidget(app(ChatPage(source: s, device: 'mac2', refresh: const Duration(hours: 1), queueFirst: () => true)));
    await tester.pump();
    await tester.pump();
    expect(find.descendant(of: find.byKey(const Key('chat-stop')), matching: find.byKey(const Key('chat-stop-mark'))), findsOneWidget);
    final queued = tester.getSize(find.byKey(const Key('chat-say')));
    final box = tester.getSize(find.byKey(const Key('chat-input')));
    expect(find.byKey(const Key('chat-say-under')), findsOneWidget);
    await tester.pumpWidget(app(ChatPage(key: const Key('now'), source: s, device: 'mac2', refresh: const Duration(hours: 1))));
    await tester.pump();
    await tester.pump();
    expect(tester.getSize(find.byKey(const Key('chat-say'))), queued);
    expect(tester.getSize(find.byKey(const Key('chat-input'))), box, reason: 'the input is not pushed to two lines');
    await close(tester);
  });

  testWidgets('a long press on 说: the two items over the button, never on it or on 停', (tester) async {
    final s = FakeSource(host: host('working'));
    await tester.binding.setSurfaceSize(const Size(390, 844));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    await open(tester, s);
    await tester.enterText(find.byKey(const Key('chat-input')), '看一下');
    await tester.pump();
    await tester.longPress(find.byKey(const Key('chat-say')));
    await tester.pumpAndSettle();
    final say = tester.getRect(find.byKey(const Key('chat-say'))), stop = tester.getRect(find.byKey(const Key('chat-stop')));
    for (final k in ['chat-say-now', 'chat-say-queue']) {
      final r = tester.getRect(find.byKey(Key(k)));
      expect(r.bottom, lessThanOrEqualTo(say.top), reason: k);
      expect(r.overlaps(stop), isFalse);
    }
    await tester.tap(find.byKey(const Key('chat-say-queue')));
    await tester.pumpAndSettle();
    expect(s.queued, [true]);
    await close(tester);
  });

  testWidgets('没送到 shows and the list follows: the last line is not hidden', (tester) async {
    final s = FakeSource(host: host('working'), rows: [for (var i = 0; i < 30; i++) turn(i * 10, '第 $i 句', '回答 $i')])
      ..answer = (_) => {'ok': false, 'result': 'failed', 'error': 'working', 'no_queue': true};
    await tester.binding.setSurfaceSize(const Size(390, 844));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    await open(tester, s);
    await tester.pump();
    await tester.enterText(find.byKey(const Key('chat-input')), '看一下日志\n还有这个\n和那个');
    await tester.pump();
    await tester.tap(find.byKey(const Key('chat-say')));
    await tester.pump();
    await tester.pump();
    await tester.pump();
    expect(find.byKey(const Key('chat-failed')), findsOneWidget);
    final list = tester.getRect(find.byKey(const Key('chat-list')));
    final last = tester.getRect(find.text('回答 29'));
    expect(last.bottom, lessThanOrEqualTo(list.bottom), reason: 'the last line in full over the bar');
    await close(tester);
  });

  testWidgets('a seat this phone does not reach (rt-reach): the seat and why, the input and hold to talk shown unusable, no error', (tester) async {
    final s = _NotReached(host: {...host('offline'), 'error': 'not reached', 'last': {'at': 1, 'text': '上次的话', 'who': 'host'}});
    await tester.pumpWidget(app(ChatPage(
      source: s,
      device: 'mac2',
      refresh: const Duration(hours: 1),
      hold: (context, say) => TextButton(key: const Key('hold'), onPressed: () => say('x'), child: const Text('按住说')),
    )));
    await tester.pump();
    await tester.pump();
    expect(find.text('本机没连上它，这里不能和它说话'), findsOneWidget);
    expect(find.byKey(const Key('chat-offline')), findsNothing, reason: 'not 「离线」');
    expect(find.byKey(const Key('chat-error')), findsNothing, reason: 'the log could not be read: no error over it');
    expect(find.text('森·太一'), findsWidgets, reason: 'its seat is shown');
    final input = tester.widget<TextField>(find.byKey(const Key('chat-input')));
    expect(input.enabled, isFalse);
    expect(input.decoration?.hintText, '本机没连上它');
    expect(inkOf(tester, 'chat-say').onTap, isNull);
    expect(inkOf(tester, 'chat-stop').onTap, isNull);
    expect(find.byKey(const Key('chat-hold-off')), findsOneWidget);
    await tester.tap(find.byKey(const Key('hold')), warnIfMissed: false);
    await tester.pump();
    expect(s.said, isEmpty);
    await close(tester);
  });
}

/// A source whose log cannot be read: a seat this phone does not reach, unknown to the one that answers too.
class _NotReached extends FakeSource {
  _NotReached({required super.host});
  @override
  Future<ChatLog> log(String device, {int limit = 20, List<ChatSend> sent = const []}) async => throw ChatException('not reached');
}
