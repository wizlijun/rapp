import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_source.dart';
import 'package:rapp/embed/voice_button.dart' show voiceBlank;
import 'package:rapp/embed/voice_tidy.dart' show TidyPhase;
import 'package:rapp/hub_client.dart';
import 'package:rapp/llm_api.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/assistant_page.dart';
import 'package:rapp/phone/assistant_store.dart';
import 'package:rapp/phone/chat_list_page.dart' show phoneChatSource;
import 'package:rapp/phone/home_screen.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/phone_voice.dart';
import 'package:rapp/phone/sheet.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/unlock.dart';

import '../embed/voice_button_test.dart' show FakeVoice;
import '../fakes.dart';

const _long = '这是一段比较长的中性测试文字';

/// The chats as the home page's hold to talk asks them: one Host, 森·太一 on mac2, taking up unnamed lines.
class _Group implements ChatSource {
  _Group({this.lead = 'mac2'}) {
    homeGroupSource = (_) => this;
    addTearDown(() => homeGroupSource = phoneChatSource);
  }
  String? lead;
  String status = 'idle';
  Map<String, Object?> answer = {'ok': true, 'result': 'sent', 'when': 'now', 'sent_at': 100};
  final said = <(String?, String)>[];

  @override
  Future<ChatBoard> ls() async => ChatBoard.fromJson({
        'hosts': [
          {'device': 'mac2', 'device_name': 'mac2', 'name': '森·太一', 'status': status, 'seat': 0, 'ask': status == 'needs_you' ? {'msg': '用哪个？', 'seq': 1} : null},
        ],
        'lead': lead,
      });
  @override
  Future<ChatSend> say(String? device, String text, {bool queue = false, String? trace}) async {
    said.add((device, text));
    return ChatSend.fromJson(text, answer);
  }

  @override
  Future<ChatLog> log(String device, {int limit = 20, List<ChatSend> sent = const []}) async => ChatLog(device: device);
  @override
  Future<void> seen(String device) async {}
  @override
  Future<void> stop(String device) async {}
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

void main() {
  late Directory tmp;
  late FakeTransport tr;
  late FakeVoice voice;
  late MainState s;
  late PhoneNav nav;
  late List<Map<String, Object?>> sent;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('assistant_test');
    sent = [];
    tr = FakeTransport();
  });
  tearDown(() async {
    nav.dispose();
    s.dispose();
    // On Windows NTFS, async AssistantStore._save() file writes/renames may finish a few ms
    // after the test body ends; retry deletion briefly until handles close.
    for (var i = 0; i < 20; i++) {
      if (!tmp.existsSync()) break;
      try {
        tmp.deleteSync(recursive: true);
        break;
      } on FileSystemException {
        if (i == 19) rethrow;
        await Future<void>.delayed(const Duration(milliseconds: 25));
      }
    }
  });

  /// Advances both real async file I/O (in `AssistantStore._save`) and the fake-async microtasks
  /// that chain `open` -> `writeString` -> `flush` -> `close` -> `rename` so no NTFS handle stays
  /// open when `tearDown` deletes [tmp].
  Future<void> flush(WidgetTester tester) async {
    for (var i = 0; i < 8; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
      await tester.pump();
    }
  }

  Future<void> boot(WidgetTester tester) async {
    await tester.runAsync(() => Future<void>.delayed(Duration.zero));
    voice = FakeVoice();
    s = MainState(
        hub: HubClient(tr),
        data: DataDir(tmp.path),
        prefs: UiPrefs(),
        port: FakeSessionPort(),
        voice: voice,
        unlockStore: UnlockStore(supported: false, memory: false),
        termPort: FakeTermSessionPort());
    addTearDown(() async {
      await flush(tester);
      await tester.pumpWidget(const SizedBox());
    });
    nav = PhoneNav(s, send: (t, {seq, text, enter = false, keys = const []}) async {
      sent.add({'text': text});
    });
  }

  Widget host(Widget child) => MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(resizeToAvoidBottomInset: false, body: child),
      );

  final button = find.byKey(const Key('assistant-voice'));

  Future<void> say(WidgetTester tester, String words) async {
    voice.stopResult = words;
    final g = await tester.startGesture(tester.getCenter(button));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 240));
    await g.up();
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
  }

  test('store keeps notes on disk only', () async {
    final st = AssistantStore(tmp.path);
    await st.add('第一条');
    await st.add('第二条', project: 'p1');
    await st.add('   ');
    expect(st.notes.map((n) => n.text), ['第二条', '第一条']);
    final back = AssistantStore(tmp.path);
    expect(back.notes.map((n) => n.text), ['第二条', '第一条']);
    expect(back.notes.first.project, 'p1');
    expect(back.notes.last.project, isNull);
    expect(File('${tmp.path}/assistant.json').existsSync(), isTrue);
    expect(File('${tmp.path}/assistant.json.tmp').existsSync(), isFalse);
    await back.remove(back.notes.first.id);
    expect(AssistantStore(tmp.path).notes.map((n) => n.text), ['第一条']);
    // a damaged file is an empty list
    File('${tmp.path}/assistant.json').writeAsStringSync('{');
    expect(AssistantStore(tmp.path).notes, isEmpty);
    nav = PhoneNav(MainState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort()));
    s = nav.state;
  });

  test('a note with a bad project field keeps every note', () {
    File('${tmp.path}/assistant.json').writeAsStringSync(jsonEncode({
      'notes': [
        {'id': 'a', 'text': '一', 'at': 3, 'project': 'p1'},
        {'id': 'b', 'text': '二', 'at': 2, 'project': 7},
        {'id': 'c', 'text': '三', 'at': 1},
      ]
    }));
    final st = AssistantStore(tmp.path);
    expect(st.notes.map((n) => n.text), ['一', '二', '三']);
    expect(st.notes.map((n) => n.project), ['p1', null, null]);
    nav = PhoneNav(MainState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort()));
    s = nav.state;
  });

  testWidgets('home voice goes to whoever takes up unnamed lines, never a note on the phone', (tester) async {
    await boot(tester);
    final g = _Group();
    await tester.pumpWidget(host(HomeScreen(state: s, nav: nav)));
    expect(tester.getSize(button).height, greaterThanOrEqualTo(64));
    expect(find.text('按住说话，在大群里说'), findsOneWidget);
    await say(tester, '记一下这个');
    await flush(tester);
    expect(g.said, [('mac2', '记一下这个')], reason: 'chat_say to the lead, as an unnamed line in the group');
    expect(nav.assistant.notes, isEmpty);
    expect(find.text('说给了 森·太一 · 送进去了'), findsOneWidget);
    await tester.pump(const Duration(seconds: 7));
    expect(find.byKey(const Key('home-group-said')), findsNothing);
    // nothing heard says nothing
    await say(tester, '');
    expect(g.said.length, 1);
    expect(find.text(voiceBlank), findsOneWidget);
    await tester.pump(const Duration(seconds: 3));
  });

  testWidgets('nobody to take it, or it did not go: the group chat with the words in its input, and why', (tester) async {
    await boot(tester);
    final g = _Group(lead: null);
    await tester.pumpWidget(host(HomeScreen(state: s, nav: nav)));
    await say(tester, '帮我看看');
    await flush(tester);
    expect(g.said, isEmpty);
    expect(nav.now, PhoneView.chat);
    expect(nav.everyoneDraft, (text: '帮我看看', why: '还没有接话的人。用 @ 点一位'));
    expect(nav.assistant.notes, isEmpty, reason: 'never kept on the phone without a word');
    // It did not go.
    nav.home();
    nav.everyoneDraft = null;
    g
      ..lead = 'mac2'
      ..answer = {'ok': false, 'error': 'working', 'no_queue': true};
    await tester.pumpWidget(host(HomeScreen(key: const Key('again'), state: s, nav: nav)));
    await say(tester, '再看看');
    await flush(tester);
    expect(nav.everyoneDraft, (text: '再看看', why: '没送到 · 它在忙，现在收不下'));
    // It waits for the owner: answered there, where the question shows.
    nav.home();
    nav.everyoneDraft = null;
    g.status = 'needs_you';
    await tester.pumpWidget(host(HomeScreen(key: const Key('waits'), state: s, nav: nav)));
    await say(tester, '用 main');
    await flush(tester);
    expect(g.said.length, 1);
    expect(nav.everyoneDraft, (text: '用 main', why: null));
  });

  testWidgets('a long hold does not go to the tidy', (tester) async {
    await boot(tester);
    final g = _Group();
    s.setLlm(const LlmEndpoint(url: 'localhost:1', key: 'k'));
    await tester.pumpWidget(host(HomeScreen(state: s, nav: nav)));
    expect(s.voiceNoTidy, contains('assistant'));
    expect(s.tidyOf('assistant').would(_long), isFalse);
    await say(tester, _long);
    await flush(tester);
    expect(s.tidyOf('assistant').phase, TidyPhase.idle);
    expect(g.said, [('mac2', _long)]);
    // the flag follows the widget, and goes with it
    await tester.pumpWidget(host(const SizedBox()));
    expect(s.voiceNoTidy, isEmpty);
    expect(s.voiceSends, isEmpty);
  });

  testWidgets('the key without tidy:false still tidies, and a takeover keeps the flag', (tester) async {
    await boot(tester);
    s.setLlm(const LlmEndpoint(url: 'localhost:1', key: 'k'));
    Widget v(Object k, {bool tidy = true}) => PhoneVoice(
        state: s, key2: k, tidy: tidy, send: (t, o) => null, edit: (_) {}, builder: (c, h) => phoneVoiceButton(h, 'x'));
    await tester.pumpWidget(host(Column(children: [v('a'), v('assistant', tidy: false)])));
    expect(s.tidyOf('a').would(_long), isTrue);
    expect(s.tidyOf('assistant').would(_long), isFalse);
  });

  testWidgets('the notes opened from the 聊天 list go back there; from the home, back home', (tester) async {
    await boot(tester);
    nav.open(PhoneView.chat);
    nav.open(PhoneView.assistant, from: PhoneView.chat);
    nav.back();
    expect(nav.now, PhoneView.chat);
    nav.back();
    expect(nav.now, PhoneView.home);
    nav.open(PhoneView.assistant);
    nav.back();
    expect(nav.now, PhoneView.home);
  });

  testWidgets('the page is read only: the notes kept before, copied with a long press; nothing added, nothing deleted', (tester) async {
    await boot(tester);
    String? clip;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async {
      if (c.method == 'Clipboard.setData') clip = (c.arguments as Map)['text'] as String?;
      return null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    await tester.runAsync(() async {
      await nav.assistant.add('甲', project: 'proj');
      await nav.assistant.add('乙');
    });
    await tester.pumpWidget(host(AssistantPage(store: nav.assistant, nav: nav)));
    expect(find.text('以后的话在大群里：首页按住说话，就是在大群里说。这里留着以前记在手机上的。'), findsOneWidget);
    expect(find.text('甲'), findsOneWidget);
    expect(find.text('乙'), findsOneWidget);
    expect(find.textContaining('proj'), findsOneWidget);
    expect(find.byType(TextField), findsNothing);
    expect(find.text('存下'), findsNothing);
    expect(find.byKey(Key('note-del-${nav.assistant.notes.first.id}')), findsNothing);
    await tester.longPress(find.text('甲'));
    await tester.pump();
    expect(clip, '甲');
    expect(find.text('已复制'), findsOneWidget);
    await tester.pump(const Duration(seconds: 3));
    expect(find.text('已复制'), findsNothing);
    expect(nav.assistant.notes.length, 2);
  });

  testWidgets('sheet lists 聊天 first (it was 助理), 12 apart', (tester) async {
    await boot(tester);
    tester.view.physicalSize = const Size(390, 844);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(host(Builder(builder: (c) => TextButton(onPressed: () => showPhoneSheet(c, nav), child: const Text('go')))));
    await tester.tap(find.text('go'));
    await tester.pumpAndSettle();
    final ys = [for (final w in ['聊天', '资源', '设备', '设置']) tester.getTopLeft(find.text(w)).dy];
    expect(ys, [...ys]..sort());
    final row = find.ancestor(of: find.text('聊天'), matching: find.byType(InkWell)).first;
    expect(tester.getSize(row).height, greaterThanOrEqualTo(56));
    final r2 = find.ancestor(of: find.text('资源'), matching: find.byType(InkWell)).first;
    expect(tester.getTopLeft(r2).dy - tester.getBottomLeft(row).dy, 12);
    await tester.tap(find.text('聊天'));
    await tester.pumpAndSettle();
    expect(nav.now, PhoneView.chat);
  });

  testWidgets('no send button on the page', (tester) async {
    await boot(tester);
    await tester.runAsync(() => nav.assistant.add('甲'));
    await tester.pumpWidget(host(AssistantPage(store: nav.assistant, nav: nav)));
    expect(find.textContaining('发给'), findsNothing);
    expect(find.textContaining('终端'), findsNothing);
    expect(find.textContaining('发送'), findsNothing);
    expect(find.textContaining('安全'), findsNothing);
    expect(sent, isEmpty);
  });
}
