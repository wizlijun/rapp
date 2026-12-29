import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/chat_drafts.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_words.dart';
import 'package:rapp/chat/everyone_model.dart';
import 'package:rapp/chat/everyone_page.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/ui/tokens.dart';

final w = lookupChatL10n(const Locale('zh'));

/// 小布 takes unnamed lines; 森·太一 waits for the owner; 森 works.
Map<String, Object?> group({String notes = 'ok', (String, String)? pair}) => {
      'ok': true,
      'all': true,
      'lead': 'm4',
      'notes': notes,
      'pair': ?(pair == null ? null : [pair.$1, pair.$2]),
      'hosts': [
        {'device': 'm4', 'device_name': 'm4', 'name': '小布', 'status': 'idle', 'lead': true},
        {'device': 'mac2', 'device_name': 'mac2', 'name': '森·太一', 'status': 'needs_you', 'ask': {'msg': '发 0.15.240？', 'kind': 'permission', 'seq': 7}},
        {'device': 'mini', 'device_name': 'mini', 'name': '森', 'status': 'working'},
      ],
      'offline': [{'device': 'air', 'device_name': 'air', 'name': '老布'}],
      'rows': [
        {'kind': 'turn', 'at': 100, 'device': 'm4', 'name': '小布', 'who': {'kind': 'me'}, 'text': '周报什么时候好？', 'answer': {'at': 110, 'text': '我去问森。'}},
        {'kind': 'turn', 'at': 120, 'device': 'mini', 'name': '森', 'who': {'kind': 'term', 'label': 'm4 小布'}, 'from_host': {'device': 'm4', 'name': '小布'}, 'text': '东家问周报', 'answer': {'at': 130, 'text': '四点前。'}},
        {'kind': 'note', 'id': 'air-1', 'at': 140, 'device': 'air', 'name': '老布', 'text': '登录那件事也写上'},
      ],
    };

class Rig {
  Map<String, Object?> reply = group();
  final asked = <({(String, String)? pair, List<Map<String, Object?>> sent})>[];
  final said = <(String, String)>[];
  final answered = <(String, String)>[];
  bool answerOk = true;
  Map<String, Object?> sayReply = {'ok': true, 'result': 'sent', 'when': 'now', 'sent_at': 200};

  /// Where the input's words wait while the app lives; null: none.
  ChatDrafts? drafts;

  /// What hold to talk was given to do with its words.
  void Function(String text)? held;

  Future<Everyone> load({(String, String)? pair, List<Map<String, Object?>> sent = const []}) async {
    asked.add((pair: pair, sent: sent));
    return Everyone.fromJson(reply);
  }

  Widget app({(String, String)? pair}) => MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(
          body: EveryonePage(
            load: load,
            pair: pair,
            refresh: const Duration(hours: 1),
            drafts: drafts,
            say: (device, text) async {
              said.add((device, text));
              return ChatSend.fromJson(text, sayReply);
            },
            answer: (device, text) async {
              answered.add((device, text));
              return answerOk;
            },
            hold: (context, say) {
              held = say;
              return const SizedBox(width: 10, height: 10);
            },
            askCard: (context, device) => TextButton(key: Key('ans-$device'), onPressed: () {}, child: const Text('好')),
          ),
        ),
      );

  Future<void> pump(WidgetTester tester, {(String, String)? pair}) async {
    await tester.pumpWidget(app(pair: pair));
    await tester.pump();
    await tester.pump();
  }
}

Future<void> type(WidgetTester tester, String text) async {
  await tester.enterText(find.byKey(const Key('everyone-input')), text);
  await tester.pump();
}

String? routeLine(WidgetTester tester) {
  final f = find.byKey(const Key('everyone-route'));
  return f.evaluate().isEmpty ? null : tester.widget<Text>(f).data;
}

void main() {
  testWidgets('no_stop_button', (tester) async {
    final r = Rig();
    await r.pump(tester);
    // 森 works, and still the bar has 「说」 only: no 「停」, no 「排到后面」 (spec §7.3).
    expect(find.byKey(const Key('everyone-say')), findsOneWidget);
    expect(find.byKey(const Key('chat-stop')), findsNothing);
    expect(find.text(w.chatStop), findsNothing);
    await type(tester, '@森 停一下');
    await tester.longPress(find.byKey(const Key('everyone-say')));
    await tester.pumpAndSettle();
    expect(find.text(w.chatQueue), findsNothing);
  });

  testWidgets('shows who said each line, the suggestions and who waits', (tester) async {
    final r = Rig();
    await r.pump(tester);
    expect(find.text(w.everyoneTitle), findsOneWidget);
    expect(find.text(w.everyoneOnDuty(3)), findsOneWidget);
    expect(find.text(w.everyoneOffline('老布', 'air')), findsOneWidget);
    expect(find.text(w.everyoneSaidTo(w.rtYou, '小布')), findsOneWidget);
    expect(find.text(w.everyoneSaidTo('小布', '森')), findsOneWidget);
    // The one it was said to answered the owner: in charge.
    expect(find.byKey(const Key('everyone-in-charge-m4-100')), findsOneWidget);
    expect(find.byKey(const Key('everyone-in-charge-mini-120')), findsNothing);
    expect(find.byKey(const Key('everyone-note-tag-air-1')), findsOneWidget);
    expect(find.text('登录那件事也写上'), findsOneWidget);
    // What waits, pinned over the input, with who waits and its buttons.
    expect(find.byKey(const Key('everyone-waits-mac2')), findsOneWidget);
    expect(find.text('◆ ${w.chatWaitsFor('森·太一')}'), findsOneWidget);
    expect(find.byKey(const Key('ans-mac2')), findsOneWidget);
    await tester.pump(const Duration(milliseconds: 500));
  });

  testWidgets('a line named with @ goes to that Host only, as typed', (tester) async {
    final r = Rig();
    await r.pump(tester);
    await type(tester, '@森 看一下 relay 的日志');
    expect(routeLine(tester), isNull);
    await tester.tap(find.byKey(const Key('everyone-say')));
    await tester.pump();
    expect(r.said, [('mini', '@森 看一下 relay 的日志')]);
    expect(r.answered, isEmpty);
    // The next ask tells the service which line went where, to find it among the turns.
    await tester.pump();
    expect(r.asked.last.sent, [{'device': 'mini', 'text': '@森 看一下 relay 的日志', 'sent_at': 200}]);
    await tester.pump(const Duration(milliseconds: 500));
  });

  testWidgets('a line with no name goes to the lead, and says so', (tester) async {
    final r = Rig();
    await r.pump(tester);
    await type(tester, '周报呢？');
    expect(routeLine(tester), w.everyoneTakesIt('小布'));
    await tester.tap(find.byKey(const Key('everyone-say')));
    await tester.pump();
    expect(r.said, [('m4', '周报呢？')]);
    expect(find.textContaining(w.everyoneTakesIt('小布')), findsOneWidget);
    await tester.pump(const Duration(milliseconds: 500));
  });

  testWidgets('naming one that waits answers what it asks', (tester) async {
    final r = Rig();
    await r.pump(tester);
    await type(tester, '@森·太一 先别发');
    expect(routeLine(tester), w.everyoneAnswering('森·太一', '发 0.15.240？'));
    await tester.tap(find.byKey(const Key('everyone-say')));
    await tester.pump();
    expect(r.answered, [('mac2', '先别发')]);
    expect(r.said, isEmpty, reason: 'never 说 to one that waits');
    // Did not go: the words are back, and why.
    r.answerOk = false;
    await type(tester, '@森·太一 先别发');
    await tester.tap(find.byKey(const Key('everyone-say')));
    await tester.pump();
    expect(routeLine(tester), w.chatAnswerNot);
    expect(tester.widget<TextField>(find.byKey(const Key('everyone-input'))).controller!.text, '@森·太一 先别发');
    await tester.pump(const Duration(milliseconds: 500));
  });

  testWidgets('a name that is no Host goes to nobody; a line that did not go comes back', (tester) async {
    final r = Rig();
    await r.pump(tester);
    await type(tester, '@小红B 周报呢');
    expect(routeLine(tester), w.everyoneUnknownName('小红B'));
    await tester.tap(find.byKey(const Key('everyone-say')));
    await tester.pump();
    expect(r.said, isEmpty);
    r.sayReply = {'ok': false, 'error': 'busy'};
    await type(tester, '周报呢');
    await tester.tap(find.byKey(const Key('everyone-say')));
    await tester.pump();
    expect(r.said, [('m4', '周报呢')]);
    expect(tester.widget<TextField>(find.byKey(const Key('everyone-input'))).controller!.text, '周报呢');
    expect(routeLine(tester), w.chatNotSent(chatWhyWord(w, 'busy', device: 'm4')));
    await tester.pump(const Duration(milliseconds: 500));
  });

  testWidgets('a tap on a name puts it in the input', (tester) async {
    final r = Rig();
    await r.pump(tester);
    await type(tester, '@森 看看');
    await tester.tap(find.text('小布').first);
    await tester.pump();
    expect(tester.widget<TextField>(find.byKey(const Key('everyone-input'))).controller!.text, '@小布 看看');
    await tester.pump(const Duration(milliseconds: 500));
  });

  testWidgets('no center: no suggestions, the chat all the same; a pair has no input', (tester) async {
    final r = Rig()..reply = group(notes: 'no_center');
    await r.pump(tester);
    expect(find.text(w.everyoneNoNotes), findsOneWidget);
    expect(find.byKey(const Key('everyone-input')), findsOneWidget);
    await tester.pump(const Duration(milliseconds: 500));

    final p = Rig()..reply = group(pair: ('m4', 'mini'));
    await tester.pumpWidget(const SizedBox());
    await p.pump(tester, pair: ('m4', 'mini'));
    expect(p.asked.first.pair, ('m4', 'mini'));
    expect(find.text(w.everyonePair('小布', '森')), findsOneWidget);
    expect(find.byKey(const Key('everyone-input')), findsNothing);
    await tester.pump(const Duration(milliseconds: 500));
  });

  testWidgets('words said by holding leave what is typed alone, and wait in the input when they cannot go', (tester) async {
    final r = Rig();
    await r.pump(tester);
    await type(tester, '草稿');
    r.held!('周报呢');
    await tester.pump();
    expect(r.said, [('m4', '周报呢')]);
    expect(tester.widget<TextField>(find.byKey(const Key('everyone-input'))).controller!.text, '草稿');
    r.held!('@小红B 周报呢');
    await tester.pump();
    expect(r.said.length, 1);
    expect(tester.widget<TextField>(find.byKey(const Key('everyone-input'))).controller!.text, '@小红B 周报呢\n草稿');
    await tester.pump(const Duration(milliseconds: 500));
  });

  testWidgets('a line that did not go waits in memory: the group chat opened again has it; once it goes, nothing (phone-offline spec)', (tester) async {
    final r = Rig()
      ..drafts = ChatDrafts()
      ..sayReply = {'ok': false, 'result': 'failed', 'error': 'offline'};
    String input() => tester.widget<TextField>(find.byKey(const Key('everyone-input'))).controller!.text;
    await r.pump(tester);
    await type(tester, '@森 看一下日志');
    await tester.tap(find.byKey(const Key('everyone-say')));
    await tester.pump();
    await tester.pump();
    expect(r.said, [('mini', '@森 看一下日志')]);
    expect(input(), '@森 看一下日志');
    await tester.pumpWidget(const SizedBox());
    await r.pump(tester);
    expect(input(), '@森 看一下日志');
    expect(r.said.length, 1, reason: 'never said again by itself');
    r.sayReply = {'ok': true, 'result': 'sent', 'when': 'now', 'sent_at': 200};
    await tester.tap(find.byKey(const Key('everyone-say')));
    await tester.pump();
    await tester.pump();
    await tester.pumpWidget(const SizedBox());
    await r.pump(tester);
    expect(input(), '');
  });

  testWidgets('a line that went keeps 它读到了 once it is among the turns', (tester) async {
    final r = Rig();
    await r.pump(tester);
    await type(tester, '周报呢');
    await tester.tap(find.byKey(const Key('everyone-say')));
    await tester.pump();
    r.reply = {
      ...group(),
      'rows': [
        ...(group()['rows'] as List),
        {'kind': 'turn', 'at': 201, 'device': 'm4', 'name': '小布', 'who': {'kind': 'me'}, 'text': '周报呢', 'read': true},
      ],
    };
    await tester.pump(const Duration(hours: 1));
    await tester.pump();
    expect(find.text(w.chatRead), findsOneWidget);
    // Not asked for any more, and still read.
    r.reply = {
      ...group(),
      'rows': [
        ...(group()['rows'] as List),
        {'kind': 'turn', 'at': 201, 'device': 'm4', 'name': '小布', 'who': {'kind': 'me'}, 'text': '周报呢'},
      ],
    };
    await tester.pump(const Duration(hours: 1));
    await tester.pump();
    expect(r.asked.last.sent, isEmpty);
    expect(find.text(w.chatRead), findsOneWidget);
    await tester.pump(const Duration(milliseconds: 500));
  });
}
