import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/char_table/char_chat.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_source.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/l10n/phone/phone_l10n.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/hold_button.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/reply_model.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/unlock.dart';

import '../fakes.dart';

/// Every way the chat sends to the Host's device: what is said (say, stop) — the only one that may carry words.
class _Source implements ChatSource {
  _Source(this.host);
  Map<String, Object?> host;
  final said = <({String text, bool queue})>[];
  int stops = 0;

  @override
  Future<ChatBoard> ls() async => ChatBoard.fromJson({'hosts': [host]});
  @override
  Future<ChatLog> log(String device, {int limit = 20, List<ChatSend> sent = const []}) async =>
      ChatLog.fromJson(device, {'device': device, 'name': host['name'], 'rows': const []});
  @override
  Future<void> seen(String device) async {}
  @override
  Future<ChatSend> say(String? device, String text, {bool queue = false, String? trace}) async {
    said.add((text: text, queue: queue));
    return ChatSend.fromJson(text, {'ok': true, 'result': queue ? 'queued' : 'sent', 'when': 'now', 'sent_at': 100}, queue: queue);
  }

  @override
  Future<void> stop(String device) async => stops++;
  @override
  Future<void> unsay(String device, int heldId) async {}
  @override
  Future<void> seat(List<String> order) async {}
  @override
  Future<int> first() async => 6;
  @override
  Future<void> setFirst(int n) async {}
  @override
  Future<void> honor(String device) async {}
}

const _term = 'term:pty:1';

Map<String, Object?> _host(String status, {Map<String, Object?>? ask}) =>
    {'device': 'm1', 'device_name': 'mini', 'name': '森·太一', 'status': status, 'seat': 0, 'ask': ask, 'term': _term};

Map<String, Object?> _row(Map<String, Object?> ps, {Map<String, Object?>? card, String fg = 'claude'}) => {
      'id': _term, 'name': 'host', 'command': 'zsh', 'activity': 1, 'unread': false, 'reply': true, 'fg': fg,
      'ps': ps, 'card': ?card,
    };

Map<String, Object?> _approve(String msg) => {'state': 'blocked', 'seq': 4, 'kind': 'permission', 'msg': msg, 'app': 'claude-code', 'since': 10};

void main() {
  late Directory tmp;
  late FakeTransport tr;
  late MainState s;
  late PhoneNav nav;
  late List<Map<String, Object?>> sent;
  final cw = lookupChatL10n(const Locale('zh'));
  final pw = lookupPhoneL10n(const Locale('zh'));

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('char_chat_test');
    sent = [];
    tr = FakeTransport();
    tr.emit({'event': 'hosts', 'hosts': [{'id': 'm1', 'name': 'mini'}]});
  });
  tearDown(() {
    nav.dispose();
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Future<void> flush(WidgetTester tester) => tester.runAsync(() => Future<void>.delayed(Duration.zero));

  void terms(List<Map<String, Object?>> rows) => tr.emit({'event': 'terms', 'id': 'm1', 'path': 'lan', 'hosts': [], 'terms': rows});

  /// rApp with the Host's device in reach: its terminal rows [rows], and it answers without a view. Every key or word
  /// that goes to a terminal lands in [sent].
  Future<void> boot(WidgetTester tester, List<Map<String, Object?>> rows) async {
    await flush(tester);
    s = MainState(
        hub: HubClient(tr),
        data: DataDir(tmp.path),
        prefs: UiPrefs(),
        port: FakeSessionPort(),
        unlockStore: UnlockStore(supported: false, memory: false),
        termPort: FakeTermSessionPort());
    s.probes['m1'] = DeviceProbe(Lamp.active, '在线', apps: const AppList('m1', 'lan', [], capabilities: {'reply': true}));
    nav = PhoneNav(s, send: (t, {seq, text, enter = false, keys = const []}) async {
      sent.add({'seq': seq, 'text': text, 'enter': enter, 'keys': keys});
    });
    terms(rows);
    await flush(tester);
  }

  Widget app(Widget child) => MaterialApp(theme: themeDataFor(RappTheme.matrix), home: Scaffold(body: child));

  Future<void> open(WidgetTester tester, _Source src) async {
    await tester.pumpWidget(app(charChatPage(
        source: src, device: 'm1', host: ChatHost.fromJson(src.host), askCard: charAskCard(s, nav), onClose: () {}, closeAtEnd: true)));
    await tester.pump();
    await tester.pump();
    // What it waits on takes no tap in its first moment.
    await tester.pump(const Duration(seconds: 2));
  }

  Future<void> close(WidgetTester tester) async {
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 10));
  }

  testWidgets('the card has no voice button: a review card offers only its yes', (tester) async {
    await boot(tester, const []);
    final item = HomeItem(
        kind: HomeKind.waiting,
        id: 'term\nm1\n$_term',
        lamp: Lamp.waiting,
        what: '在等确认',
        program: 'claude',
        device: 'mini',
        line: 'x',
        since: 1,
        button: HomeButton.goLook,
        sessionKey: 'm1/1',
        seq: 4,
        points: const ['改甲', '改乙']);
    const reply = CardReply(ReplyKind.review, target: ReplyTarget('m1', _term), seq: 4, planOk: ['1'], planRevise: ['3']);
    await tester.pumpWidget(app(CharAskReply(item: item, reply: reply, replies: nav.replies)));
    expect(find.byKey(const Key('phone-voice')), findsNothing);
    expect(find.text(pw.replyRevise), findsNothing);
    expect(find.widgetWithText(PhoneHoldButton, pw.replyApprove), findsOneWidget);
    await tester.tap(find.text(pw.replyApprove));
    await tester.pump();
    expect(sent, isEmpty, reason: 'no terminal row: the press is refused here, nothing goes');
    await close(tester);
  });

  testWidgets('a rapp card says the generic yes, and its no carries no sentence', (tester) async {
    await boot(tester, [
      _row({'state': 'blocked', 'seq': 4, 'kind': 'permission', 'msg': 'Host 要用 mini 上的 Claude', 'app': 'rapp',
            'ask': {'kind': 'command', 'text': '你好', 'whole': true}},
          card: {'by': 'host', 'host': true, 'plain': true, 'allow': '允许使用'}),
    ]);
    final src = _Source(_host('needs_you', ask: {'msg': 'Host 要用 mini 上的 Claude', 'kind': 'permission', 'seq': 4}));
    await open(tester, src);
    expect(find.widgetWithText(PhoneHoldButton, cw.chatAskYes), findsOneWidget);
    expect(find.widgetWithText(PhoneHoldButton, cw.chatAskNo), findsOneWidget);
    expect(find.text('允许使用'), findsNothing);
    expect(find.byKey(const Key('rapp-said')), findsNothing);
    expect(find.byType(TextField), findsNothing);
    await tester.tap(find.text(cw.chatAskNo));
    await tester.pump();
    expect(sent, [
      {'seq': 4, 'text': null, 'enter': false, 'keys': ['Rapp-Deny']}
    ]);
    await close(tester);
  });

  testWidgets('a command not read whole offers only 不要, said as refuse-only', (tester) async {
    await boot(tester, [
      _row({'state': 'blocked', 'seq': 4, 'kind': 'permission', 'app': 'codex', 'ask': {'kind': 'command', 'text': 'cargo test\n--all'}}, fg: 'codex'),
    ]);
    await open(tester, _Source(_host('needs_you', ask: {'msg': 'cargo test', 'kind': 'permission', 'seq': 4})));
    expect(find.widgetWithText(PhoneHoldButton, cw.chatAskNo), findsOneWidget);
    expect(find.text(cw.chatAskYes), findsNothing);
    expect(find.byType(PhoneHoldButton), findsOneWidget);
    expect(find.byKey(const Key('char-chat-refuse-only')), findsOneWidget);
    expect(find.text(cw.charTableRefuseOnly), findsOneWidget);
    await close(tester);
  });

  testWidgets('while it waits there is no input box, only the buttons', (tester) async {
    await boot(tester, [_row(_approve('approve Bash: cargo test'))]);
    await open(tester, _Source(_host('needs_you', ask: {'msg': 'approve Bash: cargo test', 'kind': 'permission', 'seq': 4})));
    expect(find.byKey(const Key('chat-pinned-ask')), findsOneWidget);
    expect(find.byType(TextField), findsNothing);
    expect(find.byKey(const Key('chat-reply-bar')), findsNothing);
    expect(find.byKey(const Key('chat-terminal')), findsNothing, reason: 'no way into the terminal here');
    expect(find.widgetWithText(PhoneHoldButton, cw.chatAskYes), findsOneWidget);
    await close(tester);
  });

  testWidgets('typed words go only through say', (tester) async {
    await boot(tester, [_row({'state': 'working', 'seq': 3, 'app': 'claude-code', 'since': 10})]);
    final src = _Source(_host('working'));
    await open(tester, src);
    // Enter adds a line: nothing goes.
    await tester.enterText(find.byKey(const Key('chat-input')), '看一下日志');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(src.said, isEmpty);
    expect(sent, isEmpty);
    // 「说」.
    await tester.tap(find.byKey(const Key('chat-say')));
    await tester.pump();
    await tester.pump();
    expect(src.said, [(text: '看一下日志', queue: false)]);
    // A long press on 「说」: 排到后面.
    await tester.enterText(find.byKey(const Key('chat-input')), '做完再看这个');
    await tester.pump();
    await tester.longPress(find.byKey(const Key('chat-say')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('chat-say-queue')));
    await tester.pumpAndSettle();
    expect(src.said.last, (text: '做完再看这个', queue: true));
    // Now it waits: the input goes, the yes sends its keys and no words.
    await tester.enterText(find.byKey(const Key('chat-input')), '别落到框里');
    src.host = _host('needs_you', ask: {'msg': 'approve Bash: cargo test', 'kind': 'permission', 'seq': 4});
    terms([_row(_approve('approve Bash: cargo test'))]);
    await flush(tester);
    await tester.pump(const Duration(seconds: 15));
    await tester.pump();
    await tester.pump(const Duration(seconds: 2));
    expect(find.byType(TextField), findsNothing);
    await tester.tap(find.text(cw.chatAskYes));
    await tester.pump();
    await tester.pump();
    expect(sent, [
      {'seq': 4, 'text': null, 'enter': false, 'keys': ['1']}
    ]);
    expect(src.said.map((x) => x.text), ['看一下日志', '做完再看这个'], reason: 'nothing but say carried words');
    expect(src.stops, 0);
    await close(tester);
  });

  testWidgets('a question without options shows the line and no input', (tester) async {
    await boot(tester, [
      _row({'state': 'blocked', 'seq': 4, 'kind': 'question', 'msg': '你想怎么改？', 'app': 'claude-code', 'since': 10})
    ]);
    await open(tester, _Source(_host('needs_you', ask: {'msg': '你想怎么改？', 'kind': 'question', 'seq': 4})));
    expect(find.byKey(const Key('char-chat-answer-elsewhere')), findsOneWidget);
    expect(find.text(cw.charTableAnswerElsewhere), findsOneWidget);
    expect(find.byType(TextField), findsNothing);
    expect(find.byType(PhoneHoldButton), findsNothing);
    await close(tester);
  });

  testWidgets('auth shows the sign-in line and no buttons', (tester) async {
    await boot(tester, [
      _row({'state': 'blocked', 'seq': 4, 'kind': 'auth', 'msg': 'login', 'app': 'claude-code', 'since': 10})
    ]);
    await open(tester, _Source(_host('needs_you', ask: {'msg': 'login', 'kind': 'auth', 'seq': 4})));
    expect(find.byKey(const Key('char-chat-sign-in-there')), findsOneWidget);
    expect(find.text(cw.charTableSignInThere), findsOneWidget);
    expect(find.byKey(const Key('char-chat-answer-elsewhere')), findsNothing);
    expect(find.byType(PhoneHoldButton), findsNothing);
    expect(find.byType(TextField), findsNothing);
    await close(tester);
  });

  testWidgets('a host this phone does not reach has no card', (tester) async {
    await boot(tester, const []);
    await open(tester, _Source(_host('needs_you', ask: {'msg': 'approve Bash: cargo test', 'kind': 'permission', 'seq': 4})));
    expect(find.byKey(const Key('chat-pinned-ask')), findsOneWidget);
    expect(find.byType(PhoneHoldButton), findsNothing);
    expect(find.byKey(const Key('char-chat-answer-elsewhere')), findsNothing);
    expect(find.byKey(const Key('char-chat-sign-in-there')), findsNothing);
    expect(find.byType(TextField), findsNothing);
    await close(tester);
  });
}
