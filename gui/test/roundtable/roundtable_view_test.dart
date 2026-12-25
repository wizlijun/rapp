import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_pinned_ask.dart';
import 'package:rapp/chat/chat_source.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/roundtable/roundtable_controller.dart';
import 'package:rapp/roundtable/roundtable_page.dart';
import 'package:rapp/ui/tokens.dart';

import '../canvas/fake_canvas.dart';
import 'fake_rt.dart';

final w = lookupChatL10n(const Locale('zh'));

class Rig {
  Rig(List<Map<String, Object?>> hosts) : chat = FakeChat(hosts) {
    c = RoundtableController(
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

  /// The chat page's last answer slot, and what went the answer way (device, status number, words).
  Future<bool> Function(ChatHost host, String text)? chatAnswer;
  final answered = <(String, int?, String)>[];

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
  }) {
    chats.add((device: device, draft: draft, why: draftWhy));
    chatAnswer = answer;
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
        ),
      );

  Future<void> pump(WidgetTester tester) async {
    await c.round();
    await tester.pumpWidget(app());
    await tester.pump();
  }
}

Map<String, Object?> waiting(String d, int seat, String name, String msg, int since, {int seq = 1}) =>
    hostJson(d, seat, name: name, status: 'needs_you', since: since, ask: {'msg': msg, 'kind': 'permission', 'seq': seq});

void main() {
  setUp(() {});

  testWidgets('only_one_card_out', (tester) async {
    final r = Rig([
      waiting('a', 0, '阿树', '删掉旧备份？', 500),
      waiting('b', 1, '阿远', '发 0.15.260？', 100),
      hostJson('c', 2, name: '小红B', status: 'news'),
    ]);
    await r.pump(tester);
    expect(find.byKey(const Key('rt-card-b')), findsOneWidget, reason: 'the one waiting longest');
    expect(find.byKey(const Key('rt-card-a')), findsNothing);
    expect(find.byKey(const Key('chat-answering')), findsOneWidget);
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
    expect(find.descendant(of: card, matching: find.text(w.rtWaitsForYou('森·太一'))), findsOneWidget);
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
    r.pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fl%2Fline%3Ab%3Aa'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('everyone-page')), findsOneWidget);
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
}
