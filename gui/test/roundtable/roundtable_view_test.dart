import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_pinned_ask.dart';
import 'package:rapp/chat/chat_source.dart';
import 'package:rapp/chat/everyone_model.dart';
import 'package:rapp/chat/everyone_page.dart' show EveryoneLoad;
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/roundtable/roundtable_controller.dart';
import 'package:rapp/roundtable/roundtable_page.dart';
import 'package:rapp/roundtable/rt_spots.dart';
import 'package:rapp/roundtable/roundtable_scene.dart';
import 'package:rapp/ui/tokens.dart';

import '../canvas/fake_canvas.dart';
import 'fake_rt.dart';

final w = lookupChatL10n(const Locale('zh'));

class Rig {
  Rig(List<Map<String, Object?>> hosts, {String? Function(String device)? callOf}) : chat = FakeChat(hosts) {
    c = RoundtableController(
      callOf: callOf ?? (_) => null,
      honorRight: () => honorRight,
      spotsOf: () => spots.spots,
      source: chat,
      metrics: () async => const MetricBoard(),
      link: link,
      pane: pane,
      me: 'mac1',
      theme: () => const {},
      words: () => w,
      clock: () => DateTime.fromMillisecondsSinceEpoch(1000 * 1000),
    );
  }
  final FakeChat chat;
  final link = FakeRtLink();
  final pane = FakePane(() => Duration.zero);
  final voice = FakeVoice();
  late final RoundtableController c;
  final told = <String>[];
  final chats = <({String device, String? draft, String? why})>[];
  int taps = 0;
  bool queueFirst = false;

  /// 上位在右手, as the view's bar menu sets it.
  bool honorRight = false;

  /// Where seats were put by hand.
  final spots = MemSpots();

  /// The group chat as the view asks for it (a faint line's card, 看全部); null: as the source asks (here: nowhere).
  EveryoneLoad? everyone;
  final pairsAsked = <(String, String)?>[];

  /// What two Hosts said, as `chat_log {all, pair}` answers it.
  void said(List<Map<String, Object?>> rows, {Object? fail}) => everyone = ({pair, sent = const []}) async {
        pairsAsked.add(pair);
        if (fail != null) throw fail;
        return Everyone.fromJson({'rows': rows, 'pair': pair == null ? null : [pair.$1, pair.$2]});
      };

  /// The chat page's last answer slot, and what went the answer way (device, status number, words).
  Future<bool> Function(ChatHost host, String text)? chatAnswer;
  final answered = <(String, int?, String)>[];

  /// The chat page's last hold-to-talk and top slots.
  Widget Function(BuildContext context, void Function(String text) say)? chatHold;
  Widget? chatTop;

  /// What the view is given for hold to talk on a chat page; null: none.
  Widget Function(BuildContext context, String device, void Function(String text) say)? hold;

  /// The turn each chat page was opened at (rt-handle); null: at its end.
  final turnsAt = <int?>[];

  Widget chatPage({
    Key? key,
    required ChatSource source,
    required String device,
    ChatHost? host,
    Widget? top,
    VoidCallback? onClose,
    String? draft,
    String? draftWhy,
    Widget Function(BuildContext context, ChatHost host)? askCard,
    Future<bool> Function(ChatHost host, String text)? answer,
    bool Function()? onTerminal,
    MetricBoard? metrics,
    bool Function()? queueFirst,
    Widget Function(BuildContext context, void Function(String text) say)? hold,
    int? turnAt,
  }) {
    chats.add((device: device, draft: draft, why: draftWhy));
    turnsAt.add(turnAt);
    chatAnswer = answer;
    chatHold = hold;
    chatTop = top;
    return Material(key: Key('chat-$device'), child: Column(children: [?top, Text('chat of $device')]));
  }

  Widget app() => MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: RoundtableView(
          controller: c,
          source: chat,
          voice: () => voice,
          answer: (h, ask, text) async {
            answered.add((h.device, ask.seq, text));
            return true;
          },
          actions: (context, h) => TextButton(key: Key('ans-${h.device}'), onPressed: () => taps++, child: Text('好 ${h.ask?.seq}')),
          tell: told.add,
          chatPage: chatPage,
          queueFirst: () => queueFirst,
          hold: hold,
          honorRight: () => honorRight,
          setHonorRight: (v) => honorRight = v,
          spots: spots,
          everyone: everyone,
        ),
      );

  Future<void> pump(WidgetTester tester) async {
    await c.round();
    await tester.pumpWidget(app());
    await tester.pump();
  }
}

class MemSpots implements RtSpotStore {
  @override
  Map<String, RtSpot> spots = {};
  @override
  void put(String device, RtSpot at) => spots = {...spots, device: at};
  @override
  void clear() => spots = {};
  @override
  void restore(Map<String, RtSpot> s) => spots = {...s};
}

Map<String, Object?> waiting(String d, int seat, String name, String msg, int since, {int seq = 1}) =>
    hostJson(d, seat, name: name, status: 'needs_you', since: since, ask: {'msg': msg, 'kind': 'permission', 'seq': seq});

Map<String, Object?> turn(String device, String name, {String? text, String? from, String? answer, int at = 100}) => {
      'kind': 'turn',
      'at': at,
      'device': device,
      'name': name,
      'who': {'kind': 'term'},
      'text': ?text,
      if (from != null) 'from_host': {'name': from},
      if (answer != null) 'answer': {'text': answer, 'at': at + 5},
    };

/// A tap on the faint line from [from] to [to] at (x, y) of the page's window, as the page says it (rt-line).
CanvasDoUrl lineTap(String from, String to, {int x = 640, int y = 400}) =>
    CanvasDoUrl('rapp-do:open?node=${Uri.encodeComponent('rt/l/line:$from:$to')}&x=$x&y=$y&width=0&height=0');

void main() {
  setUp(() {});

  group('a faint line (rt-line)', () {
    const now = 1000 * 1000 ~/ 1000;
    List<Map<String, Object?>> two({int ago = 0}) => [
          hostJson('a', 0, name: '小布'),
          hostJson('b', 1, name: '老布', fromHost: {'device': 'a', 'name': '小布', 'at': now - ago}),
        ];
    Map edgeOf(Rig r) => ((r.c.shown!['edges'] as List).single as Map)['rapp'] as Map;

    testWidgets('one line not answered: 「小布 → 老布：…」, by where it was tapped', (tester) async {
      final r = Rig(two())..said([turn('b', '老布', text: '帮看一下 relay 的日志（来自 小布 #300000001/term:pty:1）', from: '小布')]);
      await r.pump(tester);
      r.pane.emit(lineTap('a', 'b', x: 500, y: 300));
      await tester.pumpAndSettle();
      final card = find.byKey(const Key('rt-line-card'));
      expect(card, findsOneWidget);
      expect(r.pairsAsked, [('a', 'b')]);
      expect(find.byKey(const Key('rt-line-row-0')), findsOneWidget);
      expect(find.byKey(const Key('rt-line-row-1')), findsNothing);
      expect(find.byKey(const Key('rt-line-name-a')), findsOneWidget);
      expect(find.byKey(const Key('rt-line-name-b')), findsOneWidget);
      expect(find.descendant(of: card, matching: find.text('→', findRichText: true)), findsNothing);
      expect(tester.widget<Text>(find.byKey(const Key('rt-line-text-0'))).data, '帮看一下 relay 的日志');
      // Under the point tapped, its middle over it.
      final box = tester.getRect(card);
      expect(box.center.dx, closeTo(500, 1));
      expect(box.top, closeTo(48 + 300 + 12, 1), reason: 'the bar above the canvas, then the gap');
      expect(edgeOf(r)['on'], isTrue, reason: 'the line is drawn plainer while its card is out');
      r.c.dispose();
    });

    testWidgets('answered: two rows, a question and an answer', (tester) async {
      final r = Rig(two())..said([turn('b', '老布', text: '日志看了吗？', from: '小布', answer: '看了，证书过期，换掉了')]);
      await r.pump(tester);
      r.pane.emit(lineTap('a', 'b'));
      await tester.pumpAndSettle();
      expect(tester.widget<Text>(find.byKey(const Key('rt-line-text-0'))).data, '日志看了吗？');
      expect(tester.widget<Text>(find.byKey(const Key('rt-line-text-1'))).data, '看了，证书过期，换掉了');
      expect(find.byKey(const Key('rt-line-row-2')), findsNothing, reason: 'two rows at most');
      r.c.dispose();
    });

    testWidgets('a tap beside it, or on the line again, puts it away', (tester) async {
      final r = Rig(two())..said([turn('b', '老布', text: '在吗', from: '小布')]);
      await r.pump(tester);
      r.pane.emit(lineTap('a', 'b'));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('rt-line-card')), findsOneWidget);
      await tester.tapAt(const Offset(20, 500));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('rt-line-card')), findsNothing);
      expect(edgeOf(r).containsKey('on'), isFalse);
      r.pane.emit(lineTap('a', 'b'));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('rt-line-card')), findsOneWidget);
      r.pane.emit(lineTap('a', 'b'));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('rt-line-card')), findsNothing);
      r.c.dispose();
    });

    testWidgets('a name opens that Host\'s chat', (tester) async {
      final r = Rig(two())..said([turn('b', '老布', text: '在吗', from: '小布')]);
      await r.pump(tester);
      r.pane.emit(lineTap('a', 'b'));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('rt-line-name-b')));
      await tester.pumpAndSettle();
      expect(r.chats.last.device, 'b');
      expect(r.turnsAt.last, isNull, reason: 'a Host: its chat at the end (rt-handle)');
      expect(find.byKey(const Key('rt-line-card')), findsNothing);
      r.c.dispose();
    });

    testWidgets('the words open the chat they are in, at that turn (rt-handle)', (tester) async {
      final r = Rig(two())..said([turn('b', '老布', text: '日志看了吗？', from: '小布', answer: '看了', at: 420)]);
      await r.pump(tester);
      r.pane.emit(lineTap('a', 'b'));
      await tester.pumpAndSettle();
      // The question (小布's) and the answer (老布's) are one turn, in 老布's chat.
      await tester.tap(find.byKey(const Key('rt-line-go-0')));
      await tester.pumpAndSettle();
      expect((r.chats.last.device, r.turnsAt.last), ('b', 420));
      expect(find.byKey(const Key('rt-line-card')), findsNothing);
      r.pane.emit(lineTap('a', 'b'));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('rt-line-go-1')));
      await tester.pumpAndSettle();
      expect((r.chats.last.device, r.turnsAt.last), ('b', 420), reason: 'opened again there, over the same chat');
      // A seat after: the end.
      r.pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fk%2Fseat%3Aa'));
      await tester.pumpAndSettle();
      expect((r.chats.last.device, r.turnsAt.last), ('a', null));
      r.c.dispose();
    });

    testWidgets('cannot be had: one line saying why, no error', (tester) async {
      final r = Rig(two())..said(const [], fail: ChatException('offline'));
      await r.pump(tester);
      r.pane.emit(lineTap('a', 'b'));
      await tester.pumpAndSettle();
      expect(tester.widget<Text>(find.byKey(const Key('rt-line-why'))).data, w.rtLineFailed(w.chatWhyOffline('dev-b')));
      expect(find.byKey(const Key('rt-line-all')), findsNothing);
      expect(tester.takeException(), isNull);
      r.c.dispose();
    });

    testWidgets('nothing said between them: says so', (tester) async {
      final r = Rig(two())..said(const []);
      await r.pump(tester);
      r.pane.emit(lineTap('a', 'b'));
      await tester.pumpAndSettle();
      expect(tester.widget<Text>(find.byKey(const Key('rt-line-why'))).data, w.rtLineNone);
      r.c.dispose();
    });

    testWidgets('nothing to ask from here: says so', (tester) async {
      final r2 = Rig(two());
      await r2.pump(tester);
      r2.pane.emit(lineTap('a', 'b'));
      await tester.pumpAndSettle();
      expect(tester.widget<Text>(find.byKey(const Key('rt-line-why'))).data, w.rtLineNowhere);
      r2.c.dispose();
    });

    testWidgets('where the canvas is a window of its own (Windows, Linux): the card beside it, with a 「×」', (tester) async {
      debugDefaultTargetPlatformOverride = TargetPlatform.windows;
      addTearDown(() => debugDefaultTargetPlatformOverride = null);
      tester.view.physicalSize = const Size(1200, 800);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final r = Rig(two())..said([turn('b', '老布', text: '在吗', from: '小布')]);
      await r.pump(tester);
      r.pane.emit(lineTap('a', 'b'));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('rt-line-card')), findsOneWidget);
      expect(find.byKey(const Key('rt-line-away')), findsNothing, reason: 'nothing lies over the canvas there');
      expect(tester.getRect(find.byKey(const Key('rt-line-card'))).left, greaterThan(1200 - 300 - 24 - 1));
      await tester.tap(find.byKey(const Key('rt-line-close')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('rt-line-card')), findsNothing);
      r.c.dispose();
      debugDefaultTargetPlatformOverride = null;
    });

    testWidgets('the line fades as its words get older, every round', (tester) async {
      final r = Rig(two());
      await r.pump(tester);
      expect(edgeOf(r)['fade'], 1, reason: 'just sent: as dark as ever');
      r.chat.hosts = two(ago: 300);
      await r.c.round();
      expect(edgeOf(r)['fade'], .5);
      r.chat.hosts = two(ago: 600);
      await r.c.round();
      expect(edgeOf(r)['fade'], 0);
      r.chat.hosts = two(ago: 601);
      await r.c.round();
      expect(r.c.shown!['edges'], isEmpty, reason: 'gone after 10 minutes');
      r.chat.hosts = two(ago: 0);
      await r.c.round();
      expect(edgeOf(r)['fade'], 1, reason: 'a new line: dark again');
      r.c.dispose();
    });
  });

  testWidgets('only_one_card_out', (tester) async {
    final r = Rig([
      waiting('a', 0, '阿树', '删掉旧备份？', 500),
      waiting('b', 1, '阿远', '发 0.15.260？', 100),
      hostJson('c', 2, name: '小红B', status: 'news'),
    ]);
    await r.pump(tester);
    expect(find.byKey(const Key('rt-card-b')), findsOneWidget, reason: 'the one waiting longest');
    expect(find.byKey(const Key('rt-card-a')), findsNothing);
    expect(find.byKey(const Key('rt-card-ask')), findsOneWidget);
    // Answered: the next comes out by itself.
    r.chat.hosts = [waiting('a', 0, '阿树', '删掉旧备份？', 500), hostJson('b', 1, name: '阿远')];
    await r.c.round();
    await tester.pump();
    expect(find.byKey(const Key('rt-card-a')), findsOneWidget);
    expect(find.byKey(const Key('rt-card-b')), findsNothing);
    await tester.pump(chatAskSettle);
    r.c.dispose();
  });

  testWidgets('card_words_come_from_app_data', (tester) async {
    final r = Rig([waiting('a', 0, '森·太一', '要发 0.15.260 吗？', 100)]);
    // The page's nodes say something else (a page that was changed): the card does not read them.
    r.link.titles['seat:a'] = '小布';
    r.link.titles['summary'] = '都没事';
    await r.pump(tester);
    final card = find.byKey(const Key('rt-card-a'));
    expect(find.descendant(of: card, matching: find.text(w.chatWaitsFor('森·太一'))), findsOneWidget);
    expect(find.descendant(of: card, matching: find.text('要发 0.15.260 吗？')), findsOneWidget, reason: 'the question itself, in large words');
    // Nobody has begun to answer: not 「你在回答：…」.
    expect(find.textContaining(w.chatAnswering('')), findsNothing);
    expect(find.textContaining('小布'), findsNothing);
    await tester.pump(chatAskSettle);
    r.c.dispose();
  });

  testWidgets('words_on_the_chat_page_of_one_who_waits_go_the_answer_way', (tester) async {
    final r = Rig([waiting('a', 0, '阿树', '删吗？', 100, seq: 7), hostJson('b', 1, name: '阿远')]);
    await r.pump(tester);
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fk%2Fseat%3Aa'));
    await tester.pumpAndSettle();
    expect(r.chats.last.device, 'a');
    final answer = r.chatAnswer!;
    expect(await answer(r.c.hostOf('a')!, '先别删，挪到 /backup'), isTrue);
    expect(r.answered, [('a', 7, '先别删，挪到 /backup')], reason: 'with the question the app has now');
    // One that no longer waits: nothing goes, the words stay in the box.
    expect(await answer(r.c.hostOf('b')!, 'x'), isFalse);
    expect(r.answered, hasLength(1));
    await tester.pump(chatAskSettle);
    r.c.dispose();
  });

  testWidgets('buttons_wait_400ms', (tester) async {
    final r = Rig([waiting('a', 0, '阿树', '删吗？', 100, seq: 3)]);
    await r.pump(tester);
    await tester.tap(find.byKey(const Key('ans-a')), warnIfMissed: false);
    expect(r.taps, 0, reason: 'a tap right as it comes out is not an answer');
    await tester.pump(const Duration(milliseconds: 399));
    await tester.tap(find.byKey(const Key('ans-a')), warnIfMissed: false);
    expect(r.taps, 0);
    await tester.pump(const Duration(milliseconds: 2));
    await tester.tap(find.byKey(const Key('ans-a')));
    expect(r.taps, 1);
    r.c.dispose();
  });

  testWidgets('a question too long for the card has only 看全文', (tester) async {
    final r = Rig([waiting('a', 0, '阿树', List.filled(60, '很长的一句话').join(), 100)]);
    await r.pump(tester);
    expect(find.byKey(const Key('ans-a')), findsNothing);
    await tester.pump(chatAskSettle);
    await tester.tap(find.byKey(const Key('rt-card-see-all')));
    await tester.pump();
    expect(r.chats.last.device, 'a');
    r.c.dispose();
  });

  testWidgets('a seat opens its chat; one on the right from the left', (tester) async {
    final r = Rig([hostJson('a', 0, name: '阿树'), hostJson('b', 1, name: '阿远'), hostJson('c', 2, name: '小红')]);
    await r.pump(tester);
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fk%2Fseat%3Ab'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('chat-b')), findsOneWidget);
    // b sits right: its chat is on the left half, and covers a and c (left), which are on its top row.
    expect(tester.getTopLeft(find.byKey(const Key('rt-chat'))).dx, 0);
    expect(find.byKey(const Key('rt-top-a')), findsOneWidget);
    expect(find.byKey(const Key('rt-top-c')), findsOneWidget);
    // Each small avatar has its name under it (no hover on a tablet).
    expect(find.descendant(of: find.byKey(const Key('rt-top-a')), matching: find.text('阿树')), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('rt-top-c')), matching: find.text('小红')), findsOneWidget);
    await tester.tap(find.byKey(const Key('rt-top-c')));
    await tester.pump();
    expect(r.chats.last.device, 'c');
    // The owner's seat opens the group chat over the table (S6).
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fk%2Fme'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('everyone-page')), findsOneWidget);
    expect(find.byKey(const Key('chat-c')), findsNothing);
    expect(r.told, isEmpty);
    r.c.dispose();
  });

  testWidgets('a seat on a device never connected to says so: no chat opens, no hold listens (rt-ring)', (tester) async {
    final r = Rig([
      hostJson('a', 0, name: '阿树'),
      {...hostJson('x', 1, name: '小布', status: 'offline'), 'device_name': 'Xiaobu', 'error': 'unknown device'},
    ]);
    await r.pump(tester);
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fk%2Fseat%3Ax'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('chat-x')), findsNothing);
    expect(r.told, [w.chatWhyNotLinked('Xiaobu')]);
    r.pane.emit(const CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fseat%3Ax&x=10&y=20&width=220&height=216'));
    await tester.pump();
    await tester.pump();
    expect(r.c.holding, isNull);
    expect(find.byKey(const Key('rt-talk')), findsNothing);
    expect(r.told, [w.chatWhyNotLinked('Xiaobu'), w.chatWhyNotLinked('Xiaobu')]);
    // Its seat says why.
    final seat = (r.c.shown!['nodes'] as List).cast<Map>().firstWhere((n) => (n['rapp'] as Map)['key'] == 'seat:x');
    expect(((seat['rapp'] as Map)['seat'] as Map)['note'], w.chatWhyNotLinked('Xiaobu'));
    r.c.dispose();
  });

  testWidgets('a seat this tablet does not reach (rt-reach): its chat opens to be read, a hold says why and does not listen', (tester) async {
    final r = Rig([
      hostJson('a', 0, name: '阿树'),
      {...hostJson('x', 1, name: '小布', status: 'offline'), 'device_name': 'Xiaobu', 'error': 'not reached'},
    ]);
    await r.pump(tester);
    final seat = (r.c.shown!['nodes'] as List).cast<Map>().firstWhere((n) => (n['rapp'] as Map)['key'] == 'seat:x');
    expect(((seat['rapp'] as Map)['seat'] as Map)['note'], w.chatNotReached);
    r.pane.emit(const CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fseat%3Ax&x=10&y=20&width=220&height=216'));
    await tester.pump();
    await tester.pump();
    expect(r.c.holding, isNull);
    expect(r.told, [w.chatNotReachedHere]);
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fk%2Fseat%3Ax'));
    await tester.pumpAndSettle();
    expect(r.chats.last.device, 'x', reason: 'no error: the chat opens');
    expect(r.told, [w.chatNotReachedHere]);
    r.c.dispose();
  });

  testWidgets('holding an avatar dims the others and says to whom; not sent opens its chat with the words', (tester) async {
    final r = Rig([hostJson('a', 0, name: '阿树'), hostJson('b', 1, name: '阿远')]);
    r.chat.answer = (_, _) => {'ok': false, 'error': 'busy'};
    await r.pump(tester);
    r.pane.emit(const CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fseat%3Aa&x=10&y=20&width=220&height=216'));
    await tester.pump();
    await tester.pump();
    expect(find.text(w.rtTalkTo('阿树')), findsOneWidget);
    expect(r.c.holding, 'a');
    r.voice.heard = '备份放哪了';
    r.pane.emit(const CanvasHoldEnded(x: 50, y: 60));
    await tester.pump();
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.byKey(const Key('rt-talk')), findsNothing);
    expect(r.c.holding, isNull);
    expect(r.chat.said, [('a', '备份放哪了')]);
    expect(r.chats.last, (device: 'a', draft: '备份放哪了', why: w.chatNotSent(w.chatWhyBusy)));
    r.c.dispose();
  });

  testWidgets('busy_default_queue: a hold on a working Host goes behind its turn; on an idle one it is said', (tester) async {
    final r = Rig([hostJson('a', 0, name: '阿树', status: 'working'), hostJson('b', 1, name: '阿远')])..queueFirst = true;
    await r.pump(tester);
    Future<void> hold(String d, String words) async {
      r.pane.emit(CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fseat%3A$d&x=10&y=20&width=220&height=216'));
      await tester.pump();
      await tester.pump();
      r.voice.heard = words;
      r.pane.emit(const CanvasHoldEnded(x: 50, y: 60));
      await tester.pump();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
    }

    await hold('a', '做完看看日志');
    await hold('b', '在吗');
    expect(r.chat.said, [('a', '做完看看日志'), ('b', '在吗')]);
    expect(r.chat.queued, [true, false]);
    r.c.dispose();
  });

  testWidgets('the summary goes to the next one', (tester) async {
    final r = Rig([hostJson('a', 0, name: '阿树', status: 'news', last: {'at': 5, 'text': 'x', 'who': 'host'}), waiting('b', 1, '阿远', '好吗？', 9)]);
    await r.pump(tester);
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fk%2Fsummary'));
    await tester.pumpAndSettle();
    expect(r.chats.last.device, 'b');
    await tester.tap(find.byKey(const Key('rt-summary')));
    await tester.pump();
    expect(r.chats.last.device, 'a');
    await tester.pump(chatAskSettle);
    r.c.dispose();
  });

  testWidgets('a narrow window is a list', (tester) async {
    tester.view.physicalSize = const Size(600, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final r = Rig([hostJson('a', 0, name: '阿树'), waiting('b', 1, '阿远', '好吗？', 9)]);
    await r.pump(tester);
    expect(find.byKey(const Key('rt-narrow')), findsOneWidget);
    expect(find.byKey(const Key('fake-pane')), findsNothing);
    await tester.tap(find.byKey(const Key('rt-row-a')));
    await tester.pump();
    expect(r.chats.last.device, 'a');
    r.c.dispose();
  });

  testWidgets('the group chat: a faint line shows what those two said; holding your seat talks to the lead', (tester) async {
    final r = Rig([hostJson('a', 0, name: '阿树', lead: true), hostJson('b', 1, name: '阿远')]);
    await r.pump(tester);
    r.said([turn('a', '阿树', text: '看一下', from: '阿远')]);
    await r.pump(tester);
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fl%2Fline%3Ab%3Aa'));
    await tester.pumpAndSettle();
    // The line's card first (rt-line); 看全部 there opens the group chat with only those two.
    await tester.tap(find.byKey(const Key('rt-line-all')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('rt-line-card')), findsNothing);
    expect(find.byKey(const Key('everyone-page')), findsOneWidget);
    expect(r.pairsAsked.last, ('b', 'a'));
    // Only those two: no input there.
    expect(find.byKey(const Key('everyone-input')), findsNothing);
    await tester.tap(find.byKey(const Key('everyone-close')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('everyone-page')), findsNothing);
    // Holding the owner's seat: an unnamed line, to whoever takes those up.
    r.pane.emit(const CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fme&x=10&y=20&width=220&height=216'));
    await tester.pump();
    await tester.pump();
    expect(find.text(w.rtTalkTo('阿树')), findsOneWidget);
    expect(r.c.holding, 'a');
    r.c.dispose();
  });
  testWidgets('busy_default_queue: a hold on the owner seat only says, even to a working lead', (tester) async {
    final r = Rig([hostJson('a', 0, name: '阿树', status: 'working', lead: true)])..queueFirst = true;
    await r.pump(tester);
    Future<void> hold(String node, String words) async {
      r.pane.emit(CanvasDoUrl('rapp-do:hold?node=$node&x=10&y=20&width=220&height=216'));
      await tester.pump();
      await tester.pump();
      r.voice.heard = words;
      r.pane.emit(const CanvasHoldEnded(x: 50, y: 60));
      await tester.pump();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
    }

    await hold('rt%2Fk%2Fme', '大家看一下');
    await hold('rt%2Fk%2Fseat%3Aa', '做完看看日志');
    expect(r.chat.said, [('a', '大家看一下'), ('a', '做完看看日志')]);
    expect(r.chat.queued, [false, true]);
    r.c.dispose();
  });

  // rt-voice-lost 12-27: a line said by holding the owner's seat that did not go waits in the group chat's input, with why.
  testWidgets("a hold on the owner's seat that did not go opens the group chat with the words in its input and why", (tester) async {
    final r = Rig([hostJson('a', 0, name: '阿树', lead: true), hostJson('b', 1, name: '阿远')]);
    r.chat.answer = (_, _) => {'ok': false, 'error': 'offline'};
    await r.pump(tester);
    r.said([turn('a', '阿树', text: '看一下')]);
    await r.pump(tester);
    r.pane.emit(const CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fme&x=10&y=20&width=220&height=216'));
    await tester.pump();
    await tester.pump();
    r.voice.show('我说话你们听得见吗');
    r.pane.emit(const CanvasHoldEnded(x: 50, y: 60));
    await tester.pumpAndSettle();
    expect(r.chat.said, [('a', '我说话你们听得见吗')]);
    expect(find.byKey(const Key('everyone-page')), findsOneWidget);
    expect(tester.widget<TextField>(find.byKey(const Key('everyone-input'))).controller!.text, '我说话你们听得见吗');
    expect(tester.widget<Text>(find.byKey(const Key('everyone-route'))).data, startsWith(w.chatNotSent('').split('·').first.trim()));
    // Cut off by the system mid-hold: the words heard wait there too.
    await tester.tap(find.byKey(const Key('everyone-close')));
    await tester.pumpAndSettle();
    r.pane.emit(const CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fme&x=10&y=20&width=220&height=216'));
    await tester.pump();
    await tester.pump();
    r.voice.show('第二句');
    r.pane.emit(const CanvasHoldEnded(cancelled: true));
    await tester.pumpAndSettle();
    expect(tester.widget<TextField>(find.byKey(const Key('everyone-input'))).controller!.text, '第二句');
    expect(tester.widget<Text>(find.byKey(const Key('everyone-route'))).data, w.rtTalkInterrupted);
    r.c.dispose();
  });

  /// The rapp.seat the page was last given for [key]'s node.
  Map<String, Object?> seatOf(Rig r, String key) {
    final n = (r.c.shown!['nodes'] as List).cast<Map>().firstWhere((n) => (n['rapp'] as Map?)?['key'] == key);
    return Map<String, Object?>.from((n['rapp'] as Map)['seat'] as Map);
  }

  testWidgets('the card leans out of its seat towards the middle, and the page is told where (it draws the line)', (tester) async {
    final r = Rig([waiting('a', 0, '森·太一', '发 0.15.240？', 100), hostJson('b', 1, name: '小红B')]);
    await r.pump(tester);
    await tester.pump();
    final canvas = tester.getRect(find.byKey(const Key('rt-canvas')));
    final card = find.byKey(const Key('rt-card-a'));
    final box = tester.getRect(card);
    final spot = rtCardSpot(r.c.shown, 'a', canvas.size, box.size)!;
    expect(box.topLeft - canvas.topLeft, spot);
    // Seat a sits on the left: the card is to the right of it, its top level with the seat's.
    final seat = rtOnScreen(r.c.shown, rtSeatKey('a'), canvas.size)!;
    expect(spot.dx, seat.right + rtCardGap);
    expect(spot.dy, seat.top);
    // Out of its seat: who it is, no device and no avatar of its own (the seat has them).
    expect(find.descendant(of: card, matching: find.text(w.chatWaitsFor('森·太一'))), findsOneWidget);
    expect(find.byKey(const Key('rt-card-device')), findsNothing);
    // The page has where it is, as the card came out (its height as drawn).
    expect(seatOf(r, rtSeatKey('a'))['card'],
        {'x': spot.dx.round(), 'y': spot.dy.round(), 'width': box.width.round(), 'height': box.height.round()});
    expect(seatOf(r, rtSeatKey('b')).containsKey('card'), isFalse);
    // A chat over the table: no card, and the page is told. (The small avatar of the one waiting blinks: no settling.)
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fk%2Fseat%3Ab'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    await tester.pump();
    expect(card, findsNothing);
    expect(seatOf(r, rtSeatKey('a')).containsKey('card'), isFalse);
    r.c.dispose();
  });

  testWidgets('a card for a seat on the right leans out to its left', (tester) async {
    final r = Rig([hostJson('a', 0, name: '阿树'), waiting('b', 1, '阿远', '删吗？', 100)]);
    await r.pump(tester);
    await tester.pump();
    final canvas = tester.getRect(find.byKey(const Key('rt-canvas')));
    final box = tester.getRect(find.byKey(const Key('rt-card-b')));
    final seat = rtOnScreen(r.c.shown, rtSeatKey('b'), canvas.size)!;
    expect(box.right - canvas.left, moreOrLessEquals(seat.left - rtCardGap));
    await tester.pump(chatAskSettle);
    r.c.dispose();
  });

  testWidgets("the card is one frame: no frame of the chat page's pinned question inside it; the question in large words", (tester) async {
    final r = Rig([waiting('a', 0, '森·太一', '发 0.15.240？', 100)]);
    await r.pump(tester);
    expect(find.byKey(const Key('chat-pinned-ask')), findsNothing);
    final q = tester.widget<Text>(find.byKey(const Key('rt-card-ask')));
    final body = Theme.of(tester.element(find.byKey(const Key('rt-card-ask')))).textTheme.bodyMedium!.fontSize!;
    expect(q.style!.fontSize, greaterThan(body));
    await tester.pump(chatAskSettle);
    r.c.dispose();
  });

  testWidgets('the top bar says how many are here and how many are offline', (tester) async {
    final r = Rig([hostJson('a', 0, name: '阿树'), hostJson('b', 1, name: '阿远', status: 'offline'), hostJson('c', 2, name: '小红')]);
    await r.pump(tester);
    expect(find.text(w.rtSummaryJoin(w.rtHere(2), w.rtAway(1))), findsOneWidget);
    r.chat.hosts = [hostJson('a', 0, name: '阿树')];
    await r.c.round();
    await tester.pump();
    expect(find.text(w.rtHere(1)), findsOneWidget, reason: 'no offline half when none is');
    r.c.dispose();
  });

  testWidgets('a narrow window with a chat open has the summary once, in the bar', (tester) async {
    tester.view.physicalSize = const Size(600, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final r = Rig([hostJson('a', 0, name: '阿树', status: 'news', last: {'at': 5, 'text': 'x', 'who': 'host'})]);
    await r.pump(tester);
    await tester.tap(find.byKey(const Key('rt-row-a')));
    await tester.pump();
    expect(r.chats.last.device, 'a');
    expect(r.chatTop, isNull);
    expect(find.byKey(const Key('rt-summary')), findsOneWidget);
    r.c.dispose();
  });

  testWidgets('a chat page over the table has hold to talk where the view is given it', (tester) async {
    final r = Rig([hostJson('a', 0, name: '阿树')]);
    final said = <String>[];
    r.hold = (context, device, say) {
      say('to $device');
      return Text('hold $device');
    };
    await r.pump(tester);
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fk%2Fseat%3Aa'));
    await tester.pumpAndSettle();
    final hold = r.chatHold!;
    final made = hold(tester.element(find.byKey(const Key('chat-a'))), said.add) as Text;
    expect(made.data, 'hold a');
    expect(said, ['to a'], reason: 'the words go the way the chat page says');
    r.c.dispose();
    // None given: none.
    final r2 = Rig([hostJson('a', 0, name: '阿树')]);
    await r2.pump(tester);
    r2.pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fk%2Fseat%3Aa'));
    await tester.pumpAndSettle();
    expect(r2.chatHold, isNull);
    r2.c.dispose();
  });

  testWidgets('the hold layer stands over the held seat; that avatar has rings of sound, the others are dimmed', (tester) async {
    final r = Rig([hostJson('a', 0, name: '阿树'), hostJson('b', 1, name: '阿远', lead: true)]);
    await r.pump(tester);
    r.pane.emit(const CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fseat%3Aa&x=40&y=300&width=220&height=216'));
    await tester.pump();
    await tester.pump();
    final canvas = tester.getRect(find.byKey(const Key('rt-canvas')));
    final layer = tester.getRect(find.byKey(const Key('rt-talk')));
    expect(layer.left - canvas.left, 40);
    expect(layer.bottom - canvas.top, 300 - rtCardGap, reason: 'just over the seat');
    expect(seatOf(r, rtSeatKey('a'))['talk'], isTrue);
    expect(seatOf(r, rtSeatKey('a')).containsKey('dim'), isFalse);
    expect(seatOf(r, rtSeatKey('b'))['dim'], isTrue);
    expect(seatOf(r, rtMeKey)['dim'], isTrue);
    r.pane.emit(const CanvasHoldEnded(cancelled: true));
    await tester.pump();
    await tester.pump();
    expect(seatOf(r, rtSeatKey('a')).containsKey('talk'), isFalse);
    // Near the top: under the seat.
    r.pane.emit(const CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fseat%3Aa&x=40&y=20&width=220&height=216'));
    await tester.pump();
    await tester.pump();
    expect(tester.getRect(find.byKey(const Key('rt-talk'))).top - canvas.top, 20 + 216 + rtCardGap);
    r.pane.emit(const CanvasHoldEnded(cancelled: true));
    await tester.pump();
    await tester.pump();
    // The owner's own seat: that one has the rings; the one who takes it up is dimmed with the rest.
    r.pane.emit(const CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fme&x=300&y=300&width=220&height=216'));
    await tester.pump();
    await tester.pump();
    expect(seatOf(r, rtMeKey)['talk'], isTrue);
    expect(seatOf(r, rtSeatKey('b'))['dim'], isTrue);
    expect(seatOf(r, rtSeatKey('b')).containsKey('talk'), isFalse);
    r.pane.emit(const CanvasHoldEnded(cancelled: true));
    await tester.pump();
    await tester.pump();
    r.c.dispose();
  });

  testWidgets("a long press off a Host's avatar is its seat's menu: 设为上位, and the owner's seat takes its call", (tester) async {
    final calls = {'a': '东家', 'b': '峻哥'};
    final r = Rig([hostJson('a', 0, name: '阿树', honor: true), hostJson('b', 1, name: '阿远')], callOf: (d) => calls[d]);
    await r.pump(tester);
    expect(seatOf(r, rtMeKey)['name'], '东家');
    r.pane.emit(const CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fseat%3Ab&x=600&y=200&width=220&height=216&menu=1'));
    await tester.pumpAndSettle();
    expect(r.voice.starts, 0, reason: 'not to talk');
    expect(r.c.holding, isNull);
    expect(tester.widget<CheckedPopupMenuItem<String>>(find.byKey(const Key('chat-seat-honor-b'))).checked, isFalse);
    // The press ends under the menu: nothing is said.
    r.pane.emit(const CanvasHoldEnded(x: 700, y: 300));
    await tester.pump();
    await tester.tap(find.byKey(const Key('chat-seat-honor-b')));
    await tester.pumpAndSettle();
    expect(r.chat.honored, ['b']);
    expect(r.chat.said, isEmpty);
    expect(r.c.board!.honor, 'b');
    expect(seatOf(r, rtMeKey)['name'], '峻哥', reason: "the call of the one in the seat of honour now");
    // The one in the seat of honour: ticked; nothing to do.
    r.pane.emit(const CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fseat%3Ab&x=600&y=200&width=220&height=216&menu=1'));
    await tester.pumpAndSettle();
    expect(tester.widget<CheckedPopupMenuItem<String>>(find.byKey(const Key('chat-seat-honor-b'))).checked, isTrue);
    await tester.tap(find.byKey(const Key('chat-seat-honor-b')));
    await tester.pumpAndSettle();
    expect(r.chat.honored, ['b']);
    // Refused: says why.
    r.chat.honorFails = 'offline';
    r.pane.emit(const CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fseat%3Aa&x=10&y=200&width=220&height=216&menu=1'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('chat-seat-honor-a')));
    await tester.pumpAndSettle();
    expect(r.told.last, w.chatHonorNot(w.chatWhyOffline('dev-a')));
    // The owner's own seat has no menu.
    r.pane.emit(const CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fme&x=10&y=200&width=220&height=216&menu=1'));
    await tester.pumpAndSettle();
    expect(find.byType(CheckedPopupMenuItem<String>), findsNothing);
    r.c.dispose();
  });

  testWidgets("a narrow window's row: a long press is the seat's menu too", (tester) async {
    tester.view.physicalSize = const Size(600, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final r = Rig([hostJson('a', 0, name: '阿树', honor: true), hostJson('b', 1, name: '阿远')]);
    await r.pump(tester);
    await tester.longPress(find.byKey(const Key('rt-row-b')));
    await tester.pumpAndSettle();
    expect(r.chats, isEmpty, reason: 'a long press does not open its chat');
    await tester.tap(find.byKey(const Key('chat-seat-honor-b')));
    await tester.pumpAndSettle();
    expect(r.chat.honored, ['b']);
    r.c.dispose();
  });

  testWidgets("the bar's settings: 上位在右手 mirrors the ring, the nearest seat on the owner's right", (tester) async {
    final r = Rig([hostJson('a', 0, name: '阿树'), hostJson('b', 1, name: '阿远')]);
    await r.pump(tester);
    expect(r.c.onRight(rtSeatKey('a')), isFalse, reason: 'on the left by default');
    final x0 = ((r.c.shown!['nodes'] as List).cast<Map>().firstWhere((n) => n['id'] == 'rt/k/seat:a'))['x'] as num;
    await tester.tap(find.byKey(const Key('rt-settings')));
    await tester.pumpAndSettle();
    expect(tester.widget<CheckedPopupMenuItem<bool>>(find.byKey(const Key('rt-honor-left'))).checked, isTrue);
    expect(find.text(w.rtHonorSide(w.rtRightHand)), findsOneWidget);
    await tester.tap(find.byKey(const Key('rt-honor-right')));
    await tester.pumpAndSettle();
    expect(r.honorRight, isTrue);
    expect(r.c.onRight(rtSeatKey('a')), isTrue);
    expect(r.c.onRight(rtSeatKey('b')), isFalse);
    final x1 = ((r.c.shown!['nodes'] as List).cast<Map>().firstWhere((n) => n['id'] == 'rt/k/seat:a'))['x'] as num;
    expect(x1, 1480 - x0 - 220, reason: 'mirrored about the table');
    // A seat on the right now opens its chat from the left.
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fk%2Fseat%3Aa'));
    await tester.pumpAndSettle();
    expect(tester.getTopLeft(find.byKey(const Key('rt-chat'))).dx, 0);
    r.c.dispose();
  });

  Map nodeOf(Rig r, String d) => (r.c.shown!['nodes'] as List).cast<Map>().firstWhere((n) => n['id'] == 'rt/k/seat:$d');
  String placeOf(String d, int x, int y) => 'rapp-do:place?node=rt%2Fk%2Fseat%3A$d&x=$x&y=$y&width=220&height=216';

  testWidgets('a seat let go is kept there (in the left-hand units), off the others, and drawn there', (tester) async {
    final r = Rig([hostJson('a', 0, name: '阿树'), hostJson('b', 1, name: '阿远')]);
    await r.pump(tester);
    expect(find.byKey(const Key('rt-tidy')), findsNothing, reason: 'nothing put by hand yet');
    r.pane.emit(CanvasDoUrl(placeOf('a', 500, 40)));
    await tester.pumpAndSettle();
    expect(r.spots.spots, {'a': (x: 500, y: 40)});
    expect([nodeOf(r, 'a')['x'], nodeOf(r, 'a')['y']], [500, 40]);
    expect(find.byKey(const Key('rt-tidy')), findsOneWidget);
    // On b: off it.
    r.pane.emit(CanvasDoUrl(placeOf('a', 1000, 300)));
    await tester.pumpAndSettle();
    final a = r.spots.spots['a']!;
    expect(a.x + 220 + rtSpotGap <= 1000 || a.x >= 1000 + 220 + rtSpotGap || a.y + 216 + rtSpotGap <= 300 || a.y >= 300 + 216 + rtSpotGap, isTrue);
    // The right hand: shown mirrored, kept as on the left.
    r.honorRight = true;
    r.pane.emit(CanvasDoUrl(placeOf('b', 500, 40)));
    await tester.pumpAndSettle();
    expect(r.spots.spots['b'], (x: 1480 - 500 - 220, y: 40));
    expect(nodeOf(r, 'b')['x'], 500);
    // The owner's seat is never kept anywhere.
    r.pane.emit(const CanvasDoUrl('rapp-do:place?node=rt%2Fk%2Fme&x=10&y=10&width=220&height=216'));
    await tester.pumpAndSettle();
    expect(r.spots.spots.keys, unorderedEquals(['a', 'b']));
    r.c.dispose();
  });

  testWidgets('排整齐: the seat order as they sit now, the spots gone; 撤销 for a few seconds brings both back', (tester) async {
    final r = Rig([hostJson('a', 0, name: '阿树'), hostJson('b', 1, name: '阿远')]);
    await r.pump(tester);
    // a over on b's side, b on a's.
    r.pane.emit(CanvasDoUrl(placeOf('a', 1000, 560)));
    r.pane.emit(CanvasDoUrl(placeOf('b', 300, 560)));
    await tester.pumpAndSettle();
    final put = r.spots.spots;
    await tester.tap(find.byKey(const Key('rt-tidy')));
    await tester.pumpAndSettle();
    expect(r.chat.orders.last, ['b', 'a']);
    expect(r.spots.spots, isEmpty);
    expect(r.c.board!.hosts.firstWhere((h) => h.device == 'b').seat, 0);
    expect(find.byKey(const Key('rt-tidy')), findsNothing);
    await tester.tap(find.byKey(const Key('rt-undo')));
    await tester.pumpAndSettle();
    expect(r.chat.orders.last, ['a', 'b']);
    expect(r.spots.spots, put);
    expect(find.byKey(const Key('rt-undo')), findsNothing);
    // Not taken up in time: gone.
    await tester.tap(find.byKey(const Key('rt-tidy')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('rt-undo')), findsOneWidget);
    await tester.pump(rtUndoFor);
    await tester.pump();
    expect(find.byKey(const Key('rt-undo')), findsNothing);
    // Refused: says why, keeps the spots.
    r.pane.emit(CanvasDoUrl(placeOf('a', 300, 560)));
    r.pane.emit(CanvasDoUrl(placeOf('b', 1000, 560)));
    await tester.pumpAndSettle();
    r.chat.seatFails = 'offline';
    await tester.tap(find.byKey(const Key('rt-tidy')));
    await tester.pumpAndSettle();
    expect(r.told.last, startsWith(w.rtTidyNot('').substring(0, 2)));
    expect(r.spots.spots, isNotEmpty);
    r.c.dispose();
  });

  testWidgets('dragged from behind into the full first ring: the two change seats, neither kept where it was dragged', (tester) async {
    final r = Rig([for (var i = 0; i < 7; i++) hostJson('h$i', i, name: 'H$i')]);
    await r.pump(tester);
    // h6 sits behind; let go by h1's place (x 1000, y 300).
    r.pane.emit(CanvasDoUrl(placeOf('h6', 990, 310)));
    await tester.pumpAndSettle();
    expect(r.chat.orders.last, ['h0', 'h6', 'h2', 'h3', 'h4', 'h5', 'h1']);
    expect(r.spots.spots, isEmpty);
    expect(r.c.board!.hosts.firstWhere((h) => h.device == 'h6').seat, 1);
    // Refused: says why; kept where it was let go instead.
    r.chat.seatFails = 'offline';
    r.pane.emit(CanvasDoUrl(placeOf('h1', 300, 310)));
    await tester.pumpAndSettle();
    expect(r.told.last, contains(w.rtSwapNot('').substring(0, 3)));
    expect(r.spots.spots.keys, ['h1']);
    r.c.dispose();
  });
}
