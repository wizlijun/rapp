import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/attach_strip.dart';
import 'package:rapp/embed/direct_keys.dart' show DirectKeys;
import 'package:rapp/keyboard_attached.dart' show keyboardAttached;
import 'package:rapp/embed/geometry.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/embed/composer_model.dart' show VoiceAi, VoiceOrigin;
import 'package:rapp/embed/voice_button.dart' show voiceBlank, voiceBusy, voiceWithAttachments;
import 'package:rapp/embed/voice_input.dart' show VoicePhase;
import 'package:rapp/embed/voice_tidy_card.dart';
import 'package:rapp/embed/voice_ring.dart' show VoicePick;
import 'package:rapp/phone/phone_voice.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/ios_channel.dart';
import 'package:rapp/llm_api.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_screen.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/reading_view.dart';
import 'package:rapp/phone/reply_bar.dart';
import 'package:rapp/phone/reply_card.dart';
import 'package:rapp/phone/session_view.dart';
import 'package:rapp/phone/widgets.dart' show PhoneButton, phoneTap;
import 'package:rapp/platform_caps.dart';
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/term/attach_source.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/term/term_painter.dart';
import 'package:rapp/term/term_session_port.dart' show putWord;
import 'package:rapp/term/term_stage.dart';
import 'package:rapp/term/term_wire.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/unlock.dart';
import 'package:rapp/view/viewer_page.dart';

import '../embed/voice_button_test.dart' show FakeVoice;
import '../fakes.dart';
import '../term/open_file_test.dart' show FakeFiles;
import '../term/term_port_attach_test.dart' show FakePut, FakeSource;

const _long = '这是一段比较长的中性测试文字';

class _Files extends FakeFiles {
  List<TermFile> listed = const [];
  final puts = <FakePut>[];
  @override
  FilePut put(String device, String term, String file, {void Function(int sent, int size)? onProgress, bool again = false}) {
    puts.add(FakePut(device, term, file, again, onProgress));
    return puts.last;
  }

  @override
  Future<FileList?> list(String device, String term) async => FileList(listed, opens: true);
}

/// A phone's: photos, the camera and files.
class _Source extends FakeSource {
  @override
  List<AttachKind> get kinds => AttachKind.values;
}

/// Its answers come when the test gives them.
class _Llm extends LlmApi {
  final calls = <LlmCall>[];
  @override
  LlmCall run(LlmEndpoint e, String app, String input,
      {Map<String, String>? vars,
      void Function(String text)? onText,
      Duration firstByte = const Duration(seconds: 10),
      bool think = false}) {
    calls.add(LlmCall.manual());
    return calls.last;
  }
}

class _Sync extends FakeStateSync {
  _Sync(super.localDir);
}

void main() {
  late Directory tmp;
  late FakeTransport t;
  late MainState s;
  late PhoneNav nav;
  late FakeSessionPort port;
  late FakeTermSessionPort term;
  late FakeVoice voice;
  late _Sync sync;
  late List<Map<String, Object?>> sent;
  late _Files files;
  late _Source source;
  late _Llm llm;
  var failSend = false;
  // Set: a send waits on it, so a test can land a push before the answer.
  Completer<void>? hang;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('session_reading_test');
  });
  tearDown(() {
    nav.dispose();
    s.dispose();
    term.dispose();
    tmp.deleteSync(recursive: true);
  });

  RemoteWindow win(int id, {int? texture}) => RemoteWindow(
        id: id,
        parent: 0,
        kind: WindowKind.normal,
        title: 'w$id',
        rect: const Rect.fromLTWH(0, 0, 400, 328),
        titleBar: 28,
        resizable: true,
        focused: true,
        texture: texture,
        visible: const Rect.fromLTWH(0, 0, 1, 1),
      );

  Future<void> boot(WidgetTester tester,
      {String app = 'term:pty:a', bool withVoice = true,
      bool card = false,
      bool attach = false,
      bool reply = true,
      DateTime Function()? clock,
      Size size = const Size(390, 844)}) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    t = FakeTransport();
    final hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': 'm1', 'name': 'mini'},
      ],
    });
    await tester.runAsync(flush);
    port = FakeSessionPort();
    source = _Source();
    term = attach ? FakeTermSessionPort(source: source, pasted: () => '${tmp.path}/pasted') : FakeTermSessionPort();
    voice = FakeVoice();
    sync = _Sync(tmp.path)..status = StateStatus.connected;
    sent = [];
    files = _Files();
    failSend = false;
    hang = null;
    s = MainState(
        hub: hub,
        data: DataDir(tmp.path),
        prefs: UiPrefs()..termFit = true,
        port: port,
        termPort: term,
        files: files,
        llmApi: llm = _Llm(),
        voice: withVoice ? voice : null,
        stateSync: sync,
        unlockStore: UnlockStore(supported: false, memory: false),
        clock: clock);
    s.probes['m1'] = DeviceProbe(Lamp.active, '在线', apps: AppList('m1', 'lan', const [], capabilities: {'reply': true, 'res': attach}));
    nav = PhoneNav(s, send: (target, {seq, text, enter = false, keys = const []}) async {
      sent.add({'seq': seq, 'text': text, 'enter': enter, 'keys': keys});
      if (hang != null) await hang!.future;
      if (failSend) throw Exception('x');
    });
    t.onSend = (m) {
      if (m['cmd'] == 'open') {
        t.emit({'event': 'opened', 'sid': m['app'] == 'com.x' ? 2 : 1, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'req': m['req'], 'port': 5001, 'token': 'tk'});
      }
    };
    t.emit({
      'event': 'terms', 'id': 'm1', 'path': 'lan', 'hosts': [],
      'terms': [
        {
          'id': 'term:pty:a', 'name': 'a', 'command': 'zsh', 'activity': 1, 'unread': false, 'reply': reply,
          'fg': 'claude',
          if (card) 'ps': {'state': 'blocked', 'seq': 4, 'kind': 'permission', 'msg': 'approve plan', 'app': 'claude-code', 'since': 10},
        }
      ],
    });
    if (card) {
      sync.rows = [
        {'t': 'emit', 'level': 'info', 'id': 'm1', 'key': 'plan:term:pty:a', 'session': 'term:pty:a', 'text': '- 甲\n- 乙', 'at': 12, 'eid': 'e1'},
      ];
    }
    await tester.runAsync(flush);
    await tester.runAsync(() async {
      s.openOrSwitch('m1', app, app);
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    nav.enter('m1/$app');
    await tester.pumpWidget(MaterialApp(theme: themeDataFor(RappTheme.matrix), home: PhoneSessionView(state: s, nav: nav)));
    if (app.startsWith('term:')) {
      final panes = [
        TermPane(id: '%3', win: '@1', window: '@1', title: '', command: 'zsh', cols: 80, rows: 24, dead: false, active: true),
      ];
      term.paneLists[1] = panes;
      term.play(const ReadyEvent(1, 'zsh'));
      term.play(WindowsEvent(1, [win(3)]));
      term.play(const TrafficEvent(1, 0, 1));
    } else {
      port.emit(const ReadyEvent(1, 'Safari'));
      port.emit(WindowsEvent(1, [win(5, texture: 42)]));
    }
    await tester.runAsync(() async {
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    if (card) sync.push();
    await tester.pump();
    await tester.pump();
  }

  /// The waiting plan question again, as number [seq].
  Future<void> pushQuestion(WidgetTester tester, int seq) async {
    await tester.runAsync(() async {
      t.emit({
        'event': 'terms', 'id': 'm1', 'path': 'lan', 'hosts': [],
        'terms': [
          {
            'id': 'term:pty:a', 'name': 'a', 'command': 'zsh', 'activity': 1, 'unread': false, 'reply': true,
            'fg': 'claude',
            'ps': {'state': 'blocked', 'seq': seq, 'kind': 'permission', 'msg': 'approve plan', 'app': 'claude-code', 'since': 10},
          }
        ],
      });
      await flush();
    });
    await tester.pump();
  }

  List<Map<String, Object?>> views() => [for (final c in term.calls) if (c.$1 == 'view') c.$2];
  final raw = find.text('看原样');
  final back = find.text('看阅读视图');

  testWidgets('term opens in reading view', (tester) async {
    await boot(tester);
    expect(find.byType(PhoneReadingView), findsOneWidget);
    expect(raw, findsOneWidget);
    // The stage is mounted, but not shown.
    expect(find.byType(TermStage), findsNothing);
    expect(find.byType(TermStage, skipOffstage: false), findsOneWidget);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('reading view switches to 看原样 when the panel folds into 直打', (tester) async {
    await boot(tester);
    expect(find.byType(TermStage), findsNothing);
    final rs = s.currentRemote!;
    rs.composer.open = true;
    await tester.pump();
    rs.composer.fold(softKeyboard: true);
    await tester.pump();
    await tester.pump();
    expect(rs.composer.direct, isTrue);
    expect(back, findsOneWidget, reason: 'the toggle now offers going back');
    expect(find.byType(TermStage), findsOneWidget, reason: 'the stage is on show');
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('a replaced session folding into 直打 still switches to 看原样', (tester) async {
    await boot(tester);
    final old = s.currentRemote!;
    // The session is replaced (a reconnect): the old composer is dead to the view.
    s.currentRemote!.composer.open = false;
    await tester.runAsync(() async {
      s.openOrSwitch('m1', 'term:pty:b', 'term:pty:b');
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    await tester.pump();
    final rs = s.currentRemote;
    expect(rs, isNotNull);
    expect(identical(rs, old), isFalse, reason: 'a new session');
    rs!.composer.open = true;
    await tester.pump();
    rs.composer.fold(softKeyboard: true);
    await tester.pump();
    await tester.pump();
    expect(rs.composer.direct, isTrue);
    expect(back, findsOneWidget);
    expect(find.byType(TermStage), findsOneWidget);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('看原样 toggles to the stage', (tester) async {
    await boot(tester);
    expect(views(), isNotEmpty);
    final stageState = tester.state(find.byType(TermStage, skipOffstage: false));
    final nViews = views().length;
    await tester.tap(raw);
    await tester.pump();
    expect(find.byType(TermStage), findsOneWidget);
    expect(find.byType(PhoneReadingView), findsNothing);
    expect(back, findsOneWidget);
    expect(identical(tester.state(find.byType(TermStage)), stageState), isTrue);
    await tester.tap(back);
    await tester.pump();
    expect(find.byType(PhoneReadingView), findsOneWidget);
    await tester.tap(raw);
    await tester.pump();
    await tester.tap(back);
    await tester.pump();
    // The same State all along: nothing was remounted, so no fresh view went out.
    expect(identical(tester.state(find.byType(TermStage, skipOffstage: false)), stageState), isTrue);
    expect(views().length, nViews);
    expect(views().every((v) => v['fit'] == false), isTrue);
    expect(term.calls.where((c) => c.$1 == 'resize'), isEmpty);
    expect(t.sent.where((m) => m['cmd'] == 'resize'), isEmpty);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('one tidy card for the session, not two', (tester) async {
    await boot(tester);
    s.tidyOf(s.currentRemote!.sid).begin('嗯那个我们明天开会', VoicePick.send);
    await tester.pump();
    expect(find.byType(VoiceTidyCard, skipOffstage: false), findsOneWidget);
    await tester.pump(const Duration(seconds: 4));
  });

  testWidgets('a key taken over by a new PhoneVoice survives the old one disposing', (tester) async {
    await boot(tester);
    Widget pv(Key k, String tag) => PhoneVoice(
          key: k,
          state: s,
          key2: 'K',
          send: (text, v) {
            sent.add({'text': tag});
            return null;
          },
          edit: (_) {},
          builder: (context, hold) => const SizedBox(),
        );
    await tester.pumpWidget(MaterialApp(home: pv(const Key('a'), 'a')));
    final a = s.voiceSends['K'];
    await tester.pumpWidget(MaterialApp(home: pv(const Key('b'), 'b')));
    expect(s.voiceSends['K'], isNotNull);
    expect(identical(s.voiceSends['K'], a), isFalse);
    s.voiceSends['K']!('x', const VoiceOrigin());
    expect(sent.last, {'text': 'b'});
    await tester.pumpWidget(const MaterialApp(home: SizedBox()));
    expect(s.voiceSends.containsKey('K'), isFalse);
  });

  testWidgets('看原样 with a zoomed terminal shows 还原, reading does not', (tester) async {
    await boot(tester);
    final rs = s.currentRemote!;
    const stage = Size(390, 700);
    rs.zoomOf(3).zoomTo(2, const Offset(200, 300), fitRect(const Size(100, 100), stage), stage);
    await tester.pump();
    expect(find.byKey(const Key('zoom-reset')), findsNothing);
    await tester.tap(raw);
    await tester.pump();
    final reset = find.byKey(const Key('zoom-reset'));
    expect(reset, findsOneWidget);
    expect(tester.getSize(reset).shortestSide, greaterThanOrEqualTo(56));
    await tester.tap(reset);
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    expect(rs.currentZoomed, isFalse);
    expect(reset, findsNothing);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('pinned card at the bottom', (tester) async {
    await boot(tester, card: true);
    expect(find.byType(ReplyActions), findsOneWidget);
    final card = tester.getRect(find.byType(ReplyActions));
    final bar = tester.getRect(find.byType(PhoneReplyBar));
    expect(card.bottom, lessThanOrEqualTo(bar.top));
    await tester.pump(const Duration(seconds: 4));
  });

  Future<void> hold(WidgetTester tester, Finder f, String words, {Offset Function(Rect r)? at}) async {
    voice.stopResult = words;
    final g = await tester.startGesture(at?.call(tester.getRect(f)) ?? tester.getCenter(f));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 240));
    await g.up();
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
  }

  testWidgets('reply bar hold routes to replies.say', (tester) async {
    await boot(tester);
    final sid = s.currentRemote!.sid;
    expect(s.voiceSends.containsKey(sid), isTrue);
    expect(find.text('按住说话，回一句'), findsOneWidget);
    final before = term.calls.length;
    await hold(tester, find.byKey(const Key('phone-voice')), '好的，继续');
    expect(sent, [
      {'seq': null, 'text': '好的，继续', 'enter': true, 'keys': <String>[]}
    ]);
    // No view, paste, keys or resize went to the terminal; the outcome line says it went.
    expect(term.calls.skip(before).where((c) => c.$1 != 'composer'), isEmpty);
    await tester.pump(const Duration(seconds: 4));
    // Leaving the page takes the key away.
    await tester.pumpWidget(const MaterialApp(home: SizedBox()));
    expect(s.voiceSends.containsKey(sid), isFalse);
  });

  testWidgets('a failed say shows its word and 进去看 above the bar', (tester) async {
    await boot(tester);
    failSend = true;
    await hold(tester, find.byKey(const Key('phone-voice')), '好的');
    expect(find.text('没成功，进去看看'), findsOneWidget);
    await tester.tap(find.text('进去看'));
    await tester.pump();
    expect(find.byType(TermStage), findsOneWidget);
    await tester.pump(const Duration(seconds: 4));
  });

  // 8b (2026-12-04): typing is a small ⌨ in the top-right corner (a 56 target), not the 64 square beside the bar.
  testWidgets('the corner ⌨ opens the composer', (tester) async {
    await boot(tester);
    final sq = find.byKey(const Key('composer-open'));
    expect(tester.getSize(sq), const Size(56, 56));
    final r = tester.getRect(sq);
    expect(r.right, 390);
    expect(r.top, 0);
    expect(tester.getRect(find.byKey(const Key('phone-voice'))).width, greaterThan(300), reason: '按住说话 has the row');
    expect(find.bySemanticsLabel('打字输入'), findsOneWidget);
    // ⌨ twice: the system keyboard first (直打), the text area within 5 s (SF-261213-26).
    await tester.tap(sq);
    await tester.pump();
    await tester.tap(sq);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(s.currentRemote!.composer.open, isTrue);
    expect(find.byKey(const Key('composer-field')), findsOneWidget);
    await tester.pump(const Duration(seconds: 1));
  });

  // SF-261213-26: ⌨ by how often it is pressed. First the system keyboard alone (直打); again within 5 s, the text
  // area; again after 5 s, everything away. The 5 s count from 直打 beginning, by the state's clock.
  group('⌨ three ways', () {
    final type = find.byKey(const Key('composer-open'));
    final catcher = find.byType(DirectKeys);
    late DateTime now;

    Future<void> start(WidgetTester tester) async {
      now = DateTime(2026, 12, 13, 10);
      await boot(tester, clock: () => now);
      expect(find.bySemanticsLabel('打字输入'), findsOneWidget);
    }

    Future<void> press(WidgetTester tester) async {
      await tester.tap(type);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
    }

    testWidgets('the first press is the system keyboard alone, typing to the remote', (tester) async {
      await start(tester);
      await press(tester);
      final c = s.currentRemote!.composer;
      expect(c.direct, isTrue);
      expect(c.open, isFalse);
      expect(catcher, findsOneWidget, reason: 'the catcher holds the soft keyboard');
      expect(find.byKey(const Key('composer-field')), findsNothing, reason: 'no text area');
      expect(find.byKey(const Key('dock-quick')), findsNothing, reason: 'none of our keys');
      expect(find.bySemanticsLabel('输入板'), findsOneWidget, reason: 'the next press opens the text area');
      expect(find.byType(TermStage), findsOneWidget, reason: 'the terminal it types into is on show');
      await tester.pump(const Duration(seconds: 6));
    });

    testWidgets('again within 5 s: the text area', (tester) async {
      await start(tester);
      await press(tester);
      now = now.add(const Duration(milliseconds: 4900));
      await tester.pump(const Duration(milliseconds: 4900));
      expect(find.bySemanticsLabel('输入板'), findsOneWidget);
      await press(tester);
      final c = s.currentRemote!.composer;
      expect(c.open, isTrue);
      expect(c.direct, isFalse);
      expect(catcher, findsNothing);
      expect(find.byKey(const Key('composer-field')), findsOneWidget);
      expect(find.bySemanticsLabel('收起'), findsOneWidget);
      await tester.pump(const Duration(seconds: 6));
    });

    testWidgets('again after 5 s: everything away, the view as it was', (tester) async {
      await start(tester);
      expect(find.byType(PhoneReadingView), findsOneWidget);
      await press(tester);
      now = now.add(const Duration(seconds: 5));
      await tester.pump(const Duration(seconds: 5));
      expect(find.bySemanticsLabel('收键盘'), findsOneWidget, reason: 'the words change when the 5 s end');
      await press(tester);
      final c = s.currentRemote!.composer;
      expect(c.direct, isFalse);
      expect(c.open, isFalse);
      expect(catcher, findsNothing);
      expect(find.byKey(const Key('composer-field')), findsNothing);
      expect(find.bySemanticsLabel('打字输入'), findsOneWidget);
      expect(find.byType(PhoneReadingView), findsOneWidget, reason: 'back to the reading view 直打 left');
      // And it starts over: the next press is the system keyboard again.
      await press(tester);
      expect(c.direct, isTrue);
      expect(c.open, isFalse);
      await tester.pump(const Duration(seconds: 6));
    });

    testWidgets('the clock at the press decides, not the words on show', (tester) async {
      await start(tester);
      await press(tester);
      now = now.add(const Duration(seconds: 7)); // the frame with the new words has not come yet
      await press(tester);
      expect(s.currentRemote!.composer.direct, isFalse);
      expect(s.currentRemote!.composer.open, isFalse);
      await tester.pump(const Duration(seconds: 6));
    });

    testWidgets('with the text area open: 收起', (tester) async {
      await start(tester);
      await press(tester);
      await press(tester);
      final c = s.currentRemote!.composer;
      expect(c.open, isTrue);
      await press(tester);
      expect(c.open, isFalse);
      expect(c.direct, isFalse, reason: 'no soft keyboard up here: 收起 puts all away, as before');
      expect(find.bySemanticsLabel('打字输入'), findsOneWidget);
      await tester.pump(const Duration(seconds: 6));
    });

    testWidgets('with the soft keyboard up, 收起 keeps it typing (直打) and the 5 s start over', (tester) async {
      await start(tester);
      await press(tester);
      await press(tester);
      final c = s.currentRemote!.composer;
      tester.view.viewInsets = const FakeViewPadding(bottom: 300);
      await tester.pump();
      now = now.add(const Duration(seconds: 30));
      await press(tester);
      expect(c.direct, isTrue);
      expect(find.bySemanticsLabel('输入板'), findsOneWidget);
      await press(tester);
      expect(c.open, isTrue);
      await tester.pump(const Duration(seconds: 6));
    });

    testWidgets('a hardware keyboard has no 直打: the text area at once', (tester) async {
      await start(tester);
      keyboardAttached.value = true;
      addTearDown(() => keyboardAttached.value = false);
      await press(tester);
      final c = s.currentRemote!.composer;
      expect(c.open, isTrue);
      expect(c.direct, isFalse);
      expect(find.byKey(const Key('composer-field')), findsOneWidget);
      await tester.pump(const Duration(seconds: 6));
    });
  });

  testWidgets('edge swipe returns only in reading view', (tester) async {
    await boot(tester);
    await tester.dragFrom(const Offset(5, 400), const Offset(120, 0));
    await tester.pump();
    expect(nav.now, PhoneView.home);
  });

  testWidgets('edge swipe does nothing in the raw view or short of 80', (tester) async {
    await boot(tester);
    await tester.dragFrom(const Offset(5, 400), const Offset(60, 0));
    await tester.pump();
    expect(nav.now, PhoneView.session);
    await tester.tap(raw);
    await tester.pump();
    await tester.dragFrom(const Offset(5, 400), const Offset(120, 0));
    await tester.pump();
    expect(nav.now, PhoneView.session);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('picture has no 看原样 and no edge swipe', (tester) async {
    await boot(tester, app: 'Safari');
    expect(raw, findsNothing);
    expect(find.byKey(const Key('edge-back')), findsNothing);
    await tester.dragFrom(const Offset(5, 400), const Offset(120, 0));
    await tester.pump();
    expect(nav.now, PhoneView.session);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets("an app session's hint stands over its bar, which does not move", (tester) async {
    await boot(tester, app: 'Safari');
    final bar = find.byKey(const Key('phone-voice'));
    final was = tester.getRect(bar);
    await hold(tester, bar, ' ');
    await tester.pump(const Duration(milliseconds: 400));
    final hint = find.text(voiceBlank);
    expect(hint, findsOneWidget);
    expect(tester.getRect(bar), was);
    expect(tester.getRect(hint).bottom, lessThanOrEqualTo(was.top));
    await tester.pump(const Duration(seconds: 4));
    expect(hint, findsNothing);
  });

  testWidgets('no recognizer: no voice bar, the corner ⌨ still types', (tester) async {
    await boot(tester, withVoice: false);
    expect(find.byKey(const Key('phone-voice')), findsNothing);
    expect(find.text('按住说话，回一句'), findsNothing);
    expect(find.byKey(const Key('composer-open')), findsOneWidget);
    expect(s.voiceSends, isEmpty);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('the reply bar refuses while the session waits; the card keeps its buttons', (tester) async {
    await boot(tester, card: true);
    expect(find.text('同意'), findsOneWidget);
    final before = t.sent.length;
    await hold(tester, find.text('按住说话，回一句'), '好的');
    expect(sent, isEmpty);
    expect(t.sent.skip(before).where((m) => m['cmd'] == 'reply_term'), isEmpty);
    expect(find.text('先点上面卡片的按钮'), findsOneWidget);
    expect(find.text('同意'), findsOneWidget);
    // A new question takes the word away.
    await pushQuestion(tester, 5);
    expect(find.text('先点上面卡片的按钮'), findsNothing);
    await tester.pump(const Duration(seconds: 4));
  });

  testWidgets('a 要改 hold across a new question sends nothing', (tester) async {
    await boot(tester, card: true);
    voice.stopResult = '改一下';
    final g = await tester.startGesture(tester.getCenter(find.text('要改')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 240));
    await pushQuestion(tester, 5);
    // The card of the new question is there, and the hold went with the old one.
    expect(find.text('要改'), findsOneWidget);
    await g.up();
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 600));
    expect(sent, isEmpty);
    await tester.pump(const Duration(seconds: 4));
  });

  testWidgets('a failure word on the pinned card is the home card\'s too, and a new question takes it from both', (tester) async {
    await boot(tester, card: true);
    failSend = true;
    await tester.tap(find.text('同意'));
    await tester.pump();
    expect(sent, hasLength(1));
    expect(find.text('没成功，进去看看'), findsOneWidget);
    expect(find.text('同意'), findsNothing);
    Widget home() => MaterialApp(theme: themeDataFor(RappTheme.matrix), home: Scaffold(resizeToAvoidBottomInset: false, body: HomeScreen(state: s, nav: nav)));
    Widget inSession() => MaterialApp(theme: themeDataFor(RappTheme.matrix), home: PhoneSessionView(state: s, nav: nav));
    await tester.pumpWidget(home());
    await tester.pump();
    expect(find.text('没成功，进去看看'), findsOneWidget);
    expect(find.text('同意'), findsNothing);
    await pushQuestion(tester, 5);
    await tester.pump(const Duration(seconds: 1));
    expect(find.text('没成功，进去看看'), findsNothing);
    expect(find.text('同意'), findsOneWidget);
    await tester.pumpWidget(inSession());
    await tester.pump();
    expect(find.text('没成功，进去看看'), findsNothing);
    expect(find.text('同意'), findsOneWidget);
    await tester.pump(const Duration(seconds: 4));
  });

  testWidgets('the reply bar keeps its session\'s secure-field check for the tidy', (tester) async {
    await boot(tester);
    s.setLlm(const LlmEndpoint(url: 'localhost:1', key: 'k'));
    final rs = s.currentRemote!;
    expect(s.voiceSends.containsKey(rs.sid), isTrue);
    expect(s.tidyOf(rs.sid).would(_long), isTrue);
    rs.secureFocus = true;
    expect(s.tidyOf(rs.sid).would(_long), isFalse);
    // A key with no session behind it (a card) tidies as before.
    s.voiceSends['card'] = (text, o) => null;
    expect(s.tidyOf('card').would(_long), isTrue);
    s.voiceSends.remove('card');
    rs.secureFocus = false;
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('a refusal for the old question that comes after the new one says so for 3 s, then shows the new card', (tester) async {
    await boot(tester, card: true);
    final h = hang = Completer<void>();
    await tester.tap(find.text('同意'));
    await tester.pump();
    expect(sent, hasLength(1));
    expect(find.text('同意'), findsNothing);
    await pushQuestion(tester, 5);
    h.completeError(HubException('changed'));
    await tester.pump();
    await tester.pump();
    expect(find.text('它已经不在等这一问了'), findsOneWidget);
    expect(find.text('同意'), findsNothing);
    await tester.pump(const Duration(seconds: 3));
    await tester.pump();
    expect(find.text('它已经不在等这一问了'), findsNothing);
    expect(find.text('同意'), findsOneWidget);
    await tester.pump(const Duration(seconds: 4));
    expect(find.text('同意'), findsOneWidget);
  });

  group('a tap on words of the reading view', () {
    late List<(String, Object?)> calls;
    final savedCaps = caps, savedChannel = mobileChannel;
    const docs = TermFile(addr: 'rapp://m1/t/w/docs/a.md', path: '/w/docs/a.md', size: 10, seen: ['docs/a.md']);
    const big = TermFile(addr: 'rapp://m1/t/w/docs/b.pdf', path: '/w/docs/b.pdf', seen: ['docs/b.pdf']);
    final note = find.byKey(const Key('term-file-note'));

    setUp(() {
      const channel = MethodChannel('rapp/ios');
      final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
      calls = [];
      m.setMockMethodCallHandler(channel, (c) async {
        calls.add((c.method, (c.arguments as Map?)?.values.first));
        return true;
      });
      addTearDown(() => m.setMockMethodCallHandler(channel, null));
      caps = PlatformCaps.forOs('ios');
      mobileChannel = IosChannel();
    });
    tearDown(() {
      caps = savedCaps;
      mobileChannel = savedChannel;
    });

    /// [above]: empty rows over the words.
    Future<void> start(WidgetTester tester, {int above = 0}) async {
      await boot(tester);
      files.listed = const [docs, big];
      final rows = [
        for (var i = 0; i < above; i++) '',
        ...['⏺ 写好了 docs/a.md，', '', '  还有 docs/b.pdf，', '', '  和 https://example.com/x 。'], //
      ];
      term.model(s.currentRemote!.sid)!
        ..expect('%3')
        ..apply(TermScreen(
          pane: '%3', rev: 1, cols: 80, rows: rows.length, cx: 0, cy: 0, cursor: false, alt: false, full: true, more: false,
          lines: [for (final (i, r) in rows.indexed) (i, r)], hist: null, limit: null, wrapped: const {},
        ));
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 500)));
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
      expect(find.byType(PhoneReadingView), findsOneWidget);
    }

    Future<void> tap(WidgetTester tester, String words) async {
      await tester.tapOnText(find.textRange.ofSubstring(words));
      await tester.runAsync(flush);
      await tester.pump();
    }

    testWidgets('opens the url', (tester) async {
      await start(tester);
      await tap(tester, 'https://example.com/x');
      expect(calls, [('openUrl', 'https://example.com/x')]);
      await tester.pump(const Duration(seconds: 1));
    });

    testWidgets('gets the file and shows it', (tester) async {
      await start(tester);
      await tap(tester, 'docs/a.md');
      expect(files.asked, [('m1', docs.addr)]);
      expect(note, findsNothing);
      await tester.pump(const Duration(seconds: 1));
      expect(note, findsOneWidget);
      expect(find.textContaining('正在取 a.md'), findsOneWidget);
      final bar = tester.getRect(find.byKey(const Key('phone-voice')));
      expect(tester.getRect(note).bottom, lessThanOrEqualTo(bar.top), reason: 'above what covers the bottom');
      files.gets.single.got(const GotFile('/here/a.md'));
      await tester.runAsync(flush);
      await tester.pump();
      expect(note, findsNothing);
      await tester.pump(const Duration(seconds: 1));
      final page = tester.widget<ViewerPage>(find.byType(ViewerPage)).file;
      expect((page.path, page.source, page.device), ('/here/a.md', '/w/docs/a.md', 'm1'));
      expect(calls, isEmpty);
    });

    testWidgets('a tap on the note cancels', (tester) async {
      await start(tester);
      await tap(tester, 'docs/a.md');
      await tester.pump(const Duration(seconds: 1));
      await tester.tap(note);
      await tester.runAsync(flush);
      await tester.pump();
      expect(files.gets.single.stopped, isTrue);
      expect(note, findsNothing);
      expect(calls, isEmpty);
      await tester.pump(const Duration(seconds: 1));
    });

    for (final raw in [false, true]) {
      testWidgets('opens a big one on its device, and goes into the app there${raw ? ', from 看原样 too' : ''}', (tester) async {
        // 看原样 draws small rows from the top, where 返回 lies over the first ones.
        await start(tester, above: raw ? 12 : 0);
        if (raw) {
          await tester.tap(find.byKey(const Key('raw-toggle')));
          await tester.pump();
          final grid = find.byKey(const Key('term-grid'));
          final p = tester.widget<CustomPaint>(grid).painter! as TermPainter;
          final link = p.links.singleWhere((l) => l.y == 14);
          await tester.tapAt(tester.getTopLeft(grid) + Offset((link.x0 + 1.5) * p.metrics.cellW, 14.5 * p.metrics.cellH));
          // A second tap would select instead.
          await tester.pump(const Duration(milliseconds: 310));
          await tester.runAsync(flush);
          await tester.pump();
          expect(files.asked, [('m1', big.addr)]);
        } else {
          await tap(tester, 'docs/b.pdf');
        }
        files.gets.single.big(6 * 1024 * 1024);
        await tester.runAsync(flush);
        await tester.pump(const Duration(milliseconds: 400));
        await tester.tap(find.text('在远端打开'));
        await tester.runAsync(flush);
        await tester.pump(const Duration(milliseconds: 400));
        expect(find.text('正在那台设备上打开…（点这里不等了）'), findsOneWidget);
        // The pill stays small; what takes the tap reaches above it.
        final target = find.byKey(const Key('term-file-note-tap')).hitTestable();
        expect(tester.getSize(target).height, greaterThanOrEqualTo(phoneTap));
        expect(tester.getSize(note.hitTestable()).height, lessThan(phoneTap));
        files.theres.single.$2.complete((app: 'com.x', name: 'X'));
        await tester.runAsync(() async {
          for (var i = 0; i < 4; i++) {
            await flush();
          }
        });
        await tester.pump();
        expect((nav.now, nav.entered, s.currentKey), (PhoneView.session, 'm1/com.x', 'm1/com.x'));
        expect(files.gets, hasLength(1));
        expect(calls, isEmpty);
        await tester.pump(const Duration(seconds: 1));
      });
    }

    testWidgets('a tap above the pill, in its tap target, stops too', (tester) async {
      await start(tester);
      await tap(tester, 'docs/a.md');
      await tester.pump(const Duration(seconds: 1));
      await tester.tapAt(tester.getTopLeft(find.byKey(const Key('term-file-note-tap')).hitTestable()) + const Offset(20, 3));
      await tester.runAsync(flush);
      await tester.pump();
      expect(files.gets.single.stopped, isTrue);
      await tester.pump(const Duration(seconds: 1));
    });

    testWidgets('gone home when the device answers: they stay there', (tester) async {
      await start(tester);
      await tap(tester, 'docs/b.pdf');
      files.gets.single.big(6 * 1024 * 1024);
      await tester.runAsync(flush);
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tap(find.text('在远端打开'));
      await tester.runAsync(flush);
      await tester.pump(const Duration(milliseconds: 400));
      nav.home();
      await tester.pump();
      files.theres.single.$2.complete((app: 'com.x', name: 'X'));
      await tester.runAsync(flush);
      await tester.pump();
      expect((nav.now, s.entryFor('m1/com.x')), (PhoneView.home, null));
      expect(find.text('已在 mini 上用 X 打开'), findsOneWidget);
      await tester.pump(const Duration(seconds: 5));
    });

    testWidgets('gone home when the file comes: it does not open, they are told', (tester) async {
      await start(tester);
      await tap(tester, 'docs/a.md');
      nav.home();
      // The shell has another page in the view's place then.
      await tester.pumpWidget(MaterialApp(theme: themeDataFor(RappTheme.matrix), home: const Scaffold()));
      files.gets.single.got(const GotFile('/here/a.md'));
      await tester.runAsync(flush);
      await tester.pump();
      await tester.pump();
      expect(find.byType(ViewerPage), findsNothing);
      expect(find.text('a.md 取到了，再点一次就打开'), findsOneWidget);
      await tester.pump(const Duration(seconds: 5));
    });

    testWidgets('asks before a big one', (tester) async {
      await start(tester);
      await tap(tester, 'docs/b.pdf');
      files.gets.single.big(6 * 1024 * 1024);
      await tester.runAsync(flush);
      await tester.pump(const Duration(milliseconds: 400));
      expect(find.text('b.pdf 有 6.0 MB'), findsOneWidget);
      await tester.tap(find.byKey(const Key('open-file-ok')));
      await tester.runAsync(flush);
      await tester.pump(const Duration(milliseconds: 400));
      expect(files.asked, [('m1', big.addr), ('m1', big.addr)]);
      files.gets.last.got(const GotFile('/here/b.pdf'));
      await tester.runAsync(flush);
      await tester.pump();
      expect(calls, [('openFile', '/here/b.pdf')]);
      await tester.pump(const Duration(seconds: 1));
    });
  });

  // ---- Phone fit-and-voice 8c, 8d (2026-12-04): the newest line stays above what covers the bottom ----

  /// [rows] rows of [cols] on the terminal's screen, the cursor on the last.
  void screen(int cols, int rows) {
    final m = term.model(s.currentRemote!.sid)!..expect('%3');
    m.apply(TermScreen(
      pane: '%3', rev: 1, cols: cols, rows: rows, cx: 0, cy: rows - 1, cursor: true, alt: false, full: true, more: false,
      lines: [for (var i = 0; i < rows; i++) (i, i == rows - 1 ? 'newest $i' : 'line $i')],
      hist: null, limit: null, wrapped: const {},
    ));
  }

  Future<void> settle(WidgetTester tester) async {
    await tester.pump();
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    await tester.pump(const Duration(seconds: 1));
    // What covers the bottom is measured after a layout and taken up a frame later.
    await tester.pump();
    await tester.pump();
  }

  for (final size in const [Size(390, 844), Size(402, 874), Size(874, 402), Size(375, 667)]) {
    final n = '${size.width.toInt()}x${size.height.toInt()}';

    testWidgets('8c: the newest reading line stays above the text area and the keyboard at $n', (tester) async {
      await boot(tester, size: size);
      screen(80, 24);
      await settle(tester);
      final newest = find.textContaining('newest 23');
      expect(newest, findsOneWidget);
      // Closed: above the reply bar.
      expect(tester.getRect(newest).bottom, lessThanOrEqualTo(tester.getRect(find.byKey(const Key('phone-voice'))).top),
          reason: '$n closed');
      // ⌨ with the soft keyboard up: above the text area, the bar and the keyboard.
      // ⌨ twice: the system keyboard first (直打), the text area within 5 s (SF-261213-26).
      await tester.tap(find.byKey(const Key('composer-open')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('composer-open')));
      tester.view.viewInsets = FakeViewPadding(bottom: size.height * 0.4);
      await settle(tester);
      expect(find.byType(PhoneReadingView), findsOneWidget);
      final bottom = tester.getRect(newest).bottom;
      expect(bottom, lessThanOrEqualTo(tester.getRect(find.byKey(const Key('dock-text'))).top), reason: '$n open');
      expect(bottom, lessThanOrEqualTo(size.height * 0.6), reason: '$n keyboard');
      final bar = find.byKey(const Key('phone-voice'));
      if (bar.evaluate().isNotEmpty) expect(bottom, lessThanOrEqualTo(tester.getRect(bar).top), reason: '$n bar');
    });

    testWidgets('8d: in 直打 the cursor row stands above the reply bar at $n', (tester) async {
      await boot(tester, size: size);
      screen(80, 24);
      await settle(tester);
      final rs = s.currentRemote!;
      rs.composer.open = true;
      await tester.pump();
      tester.view.viewInsets = FakeViewPadding(bottom: size.height * 0.4);
      rs.composer.fold(softKeyboard: true);
      await settle(tester);
      expect(rs.composer.direct, isTrue);
      expect(find.byType(TermStage), findsOneWidget);
      final grid = find.byKey(const Key('term-grid'));
      final painter = tester.widget<CustomPaint>(grid).painter! as TermPainter;
      final cursorBottom = tester.getTopLeft(grid).dy + 24 * painter.metrics.cellH;
      final bar = tester.getRect(find.byKey(const Key('phone-voice')));
      expect(cursorBottom, lessThanOrEqualTo(bar.top + 0.5), reason: '$n: cursor row above the bar');
      expect(cursorBottom, lessThanOrEqualTo(size.height * 0.6 + 0.5), reason: '$n: and above the keyboard');
    });
  }

  group('＋ beside 按住说话', () {
    final plus = find.byKey(const Key('phone-attach'));
    final bar = find.byKey(const Key('phone-voice'));
    final strip = find.byType(AttachStrip);

    String made(String name) => (File('${tmp.path}/$name')..writeAsStringSync('x')).path;
    String draft() => s.currentRemote!.composer.draftText;
    List<Object?> pasted() => [for (final c in term.calls) if (c.$1 == 'paste') c.$2['data']];

    /// The files picked are copied for real: until they are in.
    Future<void> work(WidgetTester tester) async {
      for (var i = 0; i < 100 && s.currentRemote!.composer.bringing; i++) {
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 5)));
        await tester.pump();
      }
      expect(s.currentRemote!.composer.bringing, isFalse);
      await settle(tester);
    }

    Future<void> pick(WidgetTester tester, String label) async {
      await tester.tap(plus);
      await settle(tester);
      await tester.tap(find.text(label));
      await settle(tester);
      await work(tester);
    }

    testWidgets('a 64 square left of the bar, 12 between', (tester) async {
      await boot(tester, attach: true);
      final p = tester.getRect(plus), b = tester.getRect(bar);
      expect(p.size, const Size(64, 64));
      expect((b.left - p.right, b.top, b.height), (12, p.top, 64));
      expect(b.right, 390 - 12);
      expect(find.bySemanticsLabel('加附件'), findsOneWidget);
      await settle(tester);
    });

    testWidgets('without a recogniser it stands alone, and the panel still gets the pick', (tester) async {
      await boot(tester, attach: true, withVoice: false);
      expect(bar, findsNothing);
      expect(tester.getRect(plus).size, const Size(64, 64));
      expect(tester.getRect(plus).left, 12);
      source.picked = [made('a.txt')];
      await pick(tester, '文件');
      expect(strip, findsOneWidget);
    });

    testWidgets('a picture has none', (tester) async {
      await boot(tester, app: 'Safari', attach: true);
      expect(bar, findsOneWidget);
      expect(plus, findsNothing);
      await settle(tester);
    });

    testWidgets('nowhere to take them from: the bar has the row', (tester) async {
      await boot(tester);
      expect(plus, findsNothing);
      expect(tester.getRect(bar).left, 12);
      await settle(tester);
    });

    testWidgets('a pick goes into the panel, which opens', (tester) async {
      await boot(tester, attach: true);
      for (final (i, (label, kind))
          in [('照片', AttachKind.photos), ('拍照', AttachKind.camera), ('文件', AttachKind.files)].indexed) {
        source.picked = [made('n$i.txt')];
        s.currentRemote!.composer.open = false;
        await settle(tester);
        await pick(tester, label);
        expect(source.asked.last, kind);
        expect(s.currentRemote!.composer.open, isTrue);
        expect(s.currentRemote!.composer.attachments, hasLength(i + 1));
        expect(strip, findsOneWidget);
      }
      expect([...sent, ...pasted()], isEmpty);
    });

    testWidgets('closed or cancelled, nothing changes and nothing opens', (tester) async {
      await boot(tester, attach: true);
      final c = s.currentRemote!.composer;
      await tester.tap(plus);
      await settle(tester);
      await tester.tapAt(const Offset(200, 100));
      await settle(tester);
      expect(source.asked, isEmpty);
      expect(c.open, isFalse);
      await pick(tester, '照片');
      expect(source.asked, [AttachKind.photos]);
      expect((c.open, c.draft, c.holdsAttachments, c.bringing), (false, '', false, false));
      expect(c.status, isNull);
    });

    testWidgets('a pick that failed says so in the panel', (tester) async {
      await boot(tester, attach: true);
      source.pickFails = Exception('x');
      await tester.tap(plus);
      await settle(tester);
      await tester.tap(find.text('照片'));
      await settle(tester);
      expect(s.currentRemote!.composer.open, isTrue);
      expect(find.text('没有加上，再试一次'), findsOneWidget);
      await tester.pump(const Duration(seconds: 5));
    });

    testWidgets('a device too old for files: ＋ stays, the sheet says why', (tester) async {
      await boot(tester, attach: true);
      s.probes['m1'] =
          DeviceProbe(Lamp.active, '在线', apps: const AppList('m1', 'lan', [], capabilities: {'reply': true, 'res': false}));
      await tester.tap(plus);
      await settle(tester);
      expect(find.text('对方版本太旧'), findsNWidgets(3));
      await tester.tap(find.text('照片'));
      await settle(tester);
      expect(source.asked, isEmpty);
    });

    for (final reply in [true, false]) {
      final path = reply ? 'the reply path' : "the session's own path";

      testWidgets('$path: what is said with attachments held goes into the panel, nothing is sent', (tester) async {
        await boot(tester, attach: true, reply: reply);
        expect(s.voiceSends.containsKey(s.currentRemote!.sid), reply);
        source.picked = [made('a.txt')];
        await pick(tester, '文件');
        s.currentRemote!.composer.open = false;
        await settle(tester);
        await hold(tester, bar, '看这个');
        expect(s.currentRemote!.composer.open, isTrue);
        expect(find.text(voiceWithAttachments), findsOneWidget);
        // Said again with the panel open and the keyboard up: the hint is over the keyboard.
        tester.view.viewInsets = const FakeViewPadding(bottom: 300);
        await settle(tester);
        await tester.pump(const Duration(seconds: 3));
        await hold(tester, bar, '再看看');
        final hint = find.text(voiceWithAttachments);
        expect(hint, findsOneWidget);
        expect(tester.getRect(hint).bottom, lessThanOrEqualTo(tester.getRect(find.byKey(const Key('dock-text'))).top));
        await settle(tester);
        await tester.pump(const Duration(seconds: 3));
        expect(draft(), endsWith('看这个\n再看看'));
        expect(s.currentRemote!.composer.holdsAttachments, isTrue);
        expect([...sent, ...pasted()], isEmpty);
      });

      testWidgets('$path: also while the pick is still coming in; without any they are sent', (tester) async {
        await boot(tester, attach: true, reply: reply);
        final gate = source.gate = Completer<void>();
        source.picked = [made('a.txt')];
        await tester.tap(plus);
        await settle(tester);
        await tester.tap(find.text('照片'));
        await settle(tester);
        await hold(tester, bar, '看这个');
        await settle(tester);
        expect([...sent, ...pasted()], isEmpty);
        expect(draft(), '看这个');
        gate.complete();
        await work(tester);
        expect(strip, findsOneWidget);
        final c = s.currentRemote!.composer;
        c.removeBlock(c.attachments.single.n);
        await settle(tester);
        await tester.pump(const Duration(seconds: 3));
        await hold(tester, bar, '好');
        await settle(tester);
        expect(reply ? [for (final m in sent) m['text']] : pasted(), ['好']);
        await tester.pump(const Duration(seconds: 4));
      });
    }

    /// Sends a.txt, with a long name when [name] is; its put is then on its way.
    Future<void> sending(WidgetTester tester, {String name = 'a.txt'}) async {
      source.picked = [made(name)];
      await pick(tester, '文件');
      await tester.tap(find.byKey(const Key('composer-send')));
      await settle(tester);
      expect(files.puts, hasLength(1));
      expect(s.currentRemote!.composer.holdsAttachments, isFalse);
    }

    for (final reply in [true, false]) {
      testWidgets('said while attachments are being sent (${reply ? 'reply' : 'own'} path): it waits in the panel', (tester) async {
        await boot(tester, attach: true, reply: reply);
        await sending(tester);
        await hold(tester, bar, '再看看');
        expect(find.text(voiceBusy), findsOneWidget);
        await settle(tester);
        expect([...sent, ...pasted()], isEmpty);
        await tester.pump(const Duration(seconds: 3));
        expect(draft(), '再看看');
        files.puts.single.land();
        await settle(tester);
        expect(pasted(), ['/far/${files.puts.single.name}']);
        expect(sent, isEmpty);
        expect(draft(), '再看看');
        await tester.pump(const Duration(seconds: 4));
      });
    }

    testWidgets('said while a text alone is being sent: the reply goes out as ever', (tester) async {
      await boot(tester, attach: true);
      final c = s.currentRemote!.composer;
      final wait = term.pasteWait = Completer<String?>();
      c.open = true;
      await settle(tester);
      await tester.enterText(find.byKey(const Key('composer-field')), 'ls');
      await tester.tap(find.byKey(const Key('composer-send')));
      await settle(tester);
      expect(c.busy, isTrue);
      await hold(tester, bar, '好');
      expect([for (final m in sent) m['text']], ['好']);
      wait.complete(null);
      await settle(tester);
      await tester.pump(const Duration(seconds: 4));
    });

    for (final size in const [Size(568, 320), Size(667, 375), Size(844, 390)]) {
      for (final reply in [true, false]) {
        for (final (what, released, slow) in [
          ('the pick lands during the hold', false, false),
          ('the pick lands after the release, before the words', true, false),
          ('正在准备附件… comes during the hold', false, true),
          ('正在准备附件… comes after the release, before the words', true, true),
        ]) {
          final n = '${size.width.toInt()}x${size.height.toInt()}';
          testWidgets('$n, ${reply ? 'reply' : 'own'} path, $what: the words are in the panel', (tester) async {
            await boot(tester, attach: true, reply: reply, size: size);
            final gate = Completer<void>(), words = voice.stopGate = Completer<String>();
            source.picked = [made('a.txt')];
            source.gate = gate;
            final loading = slow ? source.loading = Completer<void>() : null;
            await tester.tap(plus);
            await settle(tester);
            await tester.tap(find.text('照片'));
            await settle(tester);
            final c = s.currentRemote!.composer;
            Future<void> lands() async {
              gate.complete();
              for (var i = 0; i < 100 && !c.open; i++) {
                await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 5)));
                await tester.pump(const Duration(milliseconds: 10));
              }
              expect((c.open, c.bringing), (true, slow));
              tester.view.viewInsets = FakeViewPadding(bottom: size.height * 0.55); // the panel took the caret
              await settle(tester);
            }

            final g = await tester.startGesture(tester.getCenter(bar));
            await tester.pump();
            await tester.pump(const Duration(milliseconds: 240));
            if (!released) await lands();
            expect(voice.phase, VoicePhase.listening);
            await g.up();
            await tester.pump();
            if (released) await lands();
            expect(voice.phase, VoicePhase.finishing);
            words.complete('看这个');
            await settle(tester);
            loading?.complete();
            await work(tester);
            await tester.pump(const Duration(seconds: 3));
            expect(tester.takeException(), isNull);
            expect(draft(), contains('看这个'));
            expect(c.holdsAttachments, isTrue);
            expect([...sent, ...pasted()], isEmpty);
            expect(bar, findsNothing, reason: 'no room: it stands down once the words are in');
            expect(plus, findsNothing);
          });
        }
      }
    }

    testWidgets("a pick that lands during a hold on the pinned card's button: the card still gets its answer", (tester) async {
      await boot(tester, attach: true, card: true, size: const Size(375, 667));
      final gate = source.gate = Completer<void>();
      source.picked = [made('a.txt')];
      await tester.tap(plus);
      await settle(tester);
      await tester.tap(find.text('照片'));
      await settle(tester);
      voice.stopResult = '改一下';
      final g = await tester.startGesture(tester.getCenter(find.text('要改')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 240));
      expect(voice.phase, VoicePhase.listening);
      gate.complete();
      tester.view.viewInsets = const FakeViewPadding(bottom: 300);
      await work(tester);
      expect(s.currentRemote!.composer.open, isTrue);
      await g.up();
      await settle(tester);
      expect(tester.takeException(), isNull);
      expect(sent, isNotEmpty);
      expect(find.text('要改'), findsNothing, reason: 'the card waits again until the panel closes');
      await tester.pump(const Duration(seconds: 4));
    });

    for (final (size, keyboard) in const [(Size(375, 667), 300.0), (Size(667, 375), 200.0)]) {
      for (final released in [false, true]) {
        final n = '${size.width.toInt()}x${size.height.toInt()}';
        testWidgets('$n: the same while the AI has the words (the pick lands ${released ? 'then' : 'during the hold'})', (tester) async {
          await boot(tester, attach: true, card: true, size: size);
          s.setLlm(const LlmEndpoint(url: 'localhost:1', key: 'k'));
          final gate = source.gate = Completer<void>();
          source.picked = [made('a.txt')];
          await tester.tap(plus);
          await settle(tester);
          await tester.tap(find.text('照片'));
          await settle(tester);
          Future<void> lands() async {
            gate.complete();
            tester.view.viewInsets = FakeViewPadding(bottom: keyboard);
            await work(tester);
            expect(s.currentRemote!.composer.open, isTrue);
          }

          voice.stopResult = _long;
          await tester.ensureVisible(find.text('要改'));
          await tester.pump();
          final g = await tester.startGesture(tester.getCenter(find.text('要改')));
          await tester.pump();
          await tester.pump(const Duration(milliseconds: 240));
          expect(voice.phase, VoicePhase.listening);
          if (!released) await lands();
          await g.up();
          await settle(tester);
          if (released) await lands();
          expect(find.text('要改'), findsNothing, reason: 'the card waits until the panel closes');
          expect(llm.calls.single.cancelled, isFalse);
          llm.calls.single.complete(const LlmDone('整理过的一段中性文字'));
          await settle(tester);
          await tester.pump(const Duration(seconds: 3));
          await settle(tester);
          expect(tester.takeException(), isNull);
          expect([for (final m in sent) m['text']], contains('整理过的一段中性文字'));
          await tester.pump(const Duration(seconds: 4));
        });
      }
    }

    testWidgets('a pinned card that has no room beside the panel stays away during a hold on the bar', (tester) async {
      await boot(tester, attach: true, card: true, size: const Size(375, 667));
      s.currentRemote!.composer.open = true;
      tester.view.viewInsets = const FakeViewPadding(bottom: 300);
      await settle(tester);
      expect(find.text('要改'), findsNothing);
      final was = tester.getRect(bar);
      final g = await tester.startGesture(tester.getCenter(bar));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 240));
      expect(voice.phase, VoicePhase.listening);
      await tester.pump();
      expect(find.text('要改'), findsNothing);
      expect(tester.getRect(bar), was);
      voice.stopResult = ' ';
      await g.up();
      await settle(tester);
      s.currentRemote!.composer.open = false;
      tester.view.viewInsets = FakeViewPadding.zero;
      await settle(tester);
      expect(find.text('要改'), findsOneWidget);
      await tester.pump(const Duration(seconds: 4));
    });

    testWidgets('landscape: once the bar stands down after a hold, the newest line is right over the panel again', (tester) async {
      await boot(tester, attach: true, size: const Size(667, 375));
      final c = s.currentRemote!.composer;
      double cover() => tester.widget<PhoneReadingView>(find.byType(PhoneReadingView)).bottom;
      Future<void> opened(bool on) async {
        c.open = on;
        tester.view.viewInsets = on ? const FakeViewPadding(bottom: 200) : FakeViewPadding.zero;
        await settle(tester);
        await settle(tester);
      }

      await opened(true);
      expect(bar, findsNothing);
      final right = cover();
      await opened(false);
      final g = await tester.startGesture(tester.getCenter(bar));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 240));
      await opened(true);
      expect(bar, findsOneWidget);
      voice.stopResult = ' ';
      await g.up();
      await settle(tester);
      await settle(tester);
      expect(bar, findsNothing);
      expect(cover(), right);
      await tester.pump(const Duration(seconds: 4));
    });

    for (final size in const [Size(320, 568), Size(568, 320)]) {
      final n = '${size.width.toInt()}x${size.height.toInt()}';
      testWidgets('$n: with the panel folded a send shows how far it is and 取消; what did not go opens the panel', (tester) async {
        await boot(tester, attach: true, size: size);
        await sending(tester, name: '一个名字很长很长很长很长很长很长很长很长很长很长的文件.docx');
        final c = s.currentRemote!.composer;
        final cancel = find.text('取消'), openIt = find.text('打开输入框');
        expect(cancel, findsOneWidget, reason: "the open panel's own");
        c.open = false;
        await settle(tester);
        files.puts.single.onProgress!(45, 100);
        await settle(tester);
        expect(tester.takeException(), isNull);
        final line = find.textContaining('正在送 1/1');
        expect(tester.widget<Text>(line).data, endsWith('45%'));
        final button = find.ancestor(of: cancel, matching: find.byType(PhoneButton));
        expect(tester.getSize(button).height, greaterThanOrEqualTo(phoneTap));
        expect(tester.getRect(button).bottom, lessThanOrEqualTo(tester.getRect(bar).top));
        expect(line.hitTestable(), findsOneWidget);

        await tester.tap(cancel);
        await settle(tester);
        expect(files.puts.single.stopped, isTrue);
        expect(cancel, findsNothing);
        expect(find.text('已取消'), findsOneWidget);
        expect([...sent, ...pasted()], isEmpty);
        expect(tester.takeException(), isNull);

        await tester.tap(openIt);
        tester.view.viewInsets = FakeViewPadding(bottom: size.height * 0.4);
        await settle(tester);
        expect(tester.takeException(), isNull);
        expect(c.open, isTrue);
        expect(openIt, findsNothing, reason: 'the panel has it');
        tester.view.viewInsets = FakeViewPadding.zero;
        await settle(tester);
        await tester.tap(find.text('重试'));
        await settle(tester);
        expect(files.puts, hasLength(2));
        c.open = false;
        await settle(tester);
        files.puts.last.fail('old version');
        await settle(tester);
        expect(tester.takeException(), isNull);
        expect(find.text(putWord('old version')).hitTestable(), findsOneWidget);
        await tester.tap(openIt);
        await settle(tester);
        await tester.tap(find.text('放回输入框'));
        await settle(tester);
        expect(c.holdsAttachments, isTrue);
        c.open = false;
        await settle(tester);
        expect(openIt, findsNothing);
        expect([...sent, ...pasted()], isEmpty);
        await tester.pump(const Duration(seconds: 3));
      });
    }

    testWidgets('a text alone that did not go has no line with the panel folded, as before', (tester) async {
      await boot(tester, attach: true);
      term.pasteReply = '没有贴进去';
      final c = s.currentRemote!.composer..open = true;
      await settle(tester);
      await tester.enterText(find.byKey(const Key('composer-field')), 'ls');
      await tester.tap(find.byKey(const Key('composer-send')));
      await settle(tester);
      expect(c.failed, hasLength(1));
      c.open = false;
      await settle(tester);
      expect(find.text('打开输入框'), findsNothing);
      await tester.pump(const Duration(seconds: 4));
    });

    testWidgets('a reply that failed, then the panel with attachments on a small phone: nothing overflows', (tester) async {
      await boot(tester, attach: true, size: const Size(320, 568));
      failSend = true;
      await hold(tester, bar, '好');
      expect(find.text('没成功，进去看看'), findsOneWidget);
      source.picked = [made('a.txt')];
      await pick(tester, '文件');
      tester.view.viewInsets = const FakeViewPadding(bottom: 228);
      await settle(tester);
      expect(tester.takeException(), isNull);
      for (var i = 0; i < 4; i++) {
        await hold(tester, bar, '第 $i 行', at: (r) => r.bottomCenter - const Offset(0, 4));
        expect(tester.takeException(), isNull);
        await settle(tester);
        expect(tester.takeException(), isNull);
      }
      expect(sent, hasLength(1));
      await tester.pump(const Duration(seconds: 4));
    });

    testWidgets("the tidy's send on the reply path waits too, with the AI's mark", (tester) async {
      await boot(tester, attach: true);
      source.picked = [made('a.txt')];
      await pick(tester, '文件');
      const ai = VoiceAi(app: 'dictation', original: '嗯这个', result: '这个');
      final sid = s.currentRemote!.sid;
      expect(s.tidyOf(sid).send(sid, '这个', const VoiceOrigin(ai: ai)), voiceWithAttachments);
      expect(s.currentRemote!.composer.pendingAi, ai);
      await settle(tester);
      expect(sent, isEmpty);
      expect(draft(), endsWith('这个'));
    });

    testWidgets("a pinned card's own buttons answer the card, whatever the panel holds", (tester) async {
      await boot(tester, attach: true, card: true);
      source.picked = [made('a.txt')];
      await pick(tester, '文件');
      s.currentRemote!.composer.open = false;
      await settle(tester);
      await hold(tester, find.text('要改'), '改一下');
      await settle(tester);
      expect(sent, isNotEmpty);
      expect(draft(), isEmpty);
      await tester.pump(const Duration(seconds: 4));
    });

    testWidgets('the hold is the same with ＋ beside the bar: its panel, and ＋ does nothing meanwhile', (tester) async {
      (Rect, bool) ring() {
        final r = tester.widget<PhoneReplyBar>(find.byType(PhoneReplyBar)).hold!.panel!;
        return (r.send, r.right);
      }

      Future<TestGesture> press() async {
        final g = await tester.startGesture(tester.getRect(bar).centerLeft + const Offset(4, 0));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 240));
        return g;
      }

      await boot(tester);
      var g = await press();
      final alone = ring();
      await g.up();
      await settle(tester);
      await tester.pumpWidget(const SizedBox());
      nav.dispose();
      s.dispose();
      term.dispose();

      await boot(tester, attach: true);
      voice.stopResult = '好';
      g = await press();
      expect(ring(), alone);
      await tester.tap(plus, pointer: 9, warnIfMissed: false);
      await tester.pump(const Duration(milliseconds: 400));
      expect(find.text('照片'), findsNothing);
      // Over ＋ it is still the hold.
      await g.moveTo(tester.getCenter(plus));
      await g.up();
      await settle(tester);
      expect(find.text('照片'), findsNothing);
      expect([for (final m in sent) m['text']], ['好']);
      await tester.pump(const Duration(seconds: 4));
    });

    for (final size in const [Size(320, 568), Size(375, 667), Size(390, 844), Size(568, 320)]) {
      final n = '${size.width.toInt()}x${size.height.toInt()}';

      for (final reply in [true, false]) {
        testWidgets('$n, keyboard up, ${reply ? 'reply' : 'own'} path: the newest line stays above the panel and its row; nothing overflows',
            (tester) async {
          await boot(tester, attach: true, reply: reply, size: size);
          screen(80, 24);
          source.picked = [made('一个名字很长很长很长很长很长很长的文件.docx'), made('b.txt')];
          await pick(tester, '文件');
          tester.view.viewInsets = FakeViewPadding(bottom: size.height * 0.4);
          await settle(tester);
          final newest = find.textContaining('newest 23');
          void fits() {
            expect(tester.takeException(), isNull);
            final top = tester.getRect(find.byKey(const Key('dock-text'))).top;
            for (final f in [newest, bar]) {
              if (f.evaluate().isNotEmpty) expect(tester.getRect(f).bottom, lessThanOrEqualTo(top));
            }
            if (bar.evaluate().isEmpty) {
              expect(plus, findsNothing, reason: 'it goes with the bar');
            } else if (newest.evaluate().isNotEmpty) {
              expect(tester.getRect(newest).bottom, lessThanOrEqualTo(tester.getRect(bar).top));
            }
            // Never under 返回.
            if (plus.evaluate().isNotEmpty) {
              expect(tester.getRect(plus).overlaps(tester.getRect(find.byKey(const Key('phone-back')))), isFalse);
            }
          }

          fits();
          if (size.height >= 667) {
            expect(strip, findsOneWidget);
            expect(plus, findsOneWidget);
            expect(tester.getRect(newest).bottom, greaterThanOrEqualTo(phoneTap + 14), reason: 'in view, under the floating buttons');
          }
          // The text grows line by line: the room over the panel goes down through every size.
          for (var i = 0; i < 10 && bar.evaluate().isNotEmpty; i++) {
            final was = tester.getRect(bar).top;
            // At its lower edge: the rest can be under the floating buttons.
            await hold(tester, bar, '第 $i 行', at: (r) => r.bottomCenter - const Offset(0, 4));
            expect(tester.takeException(), isNull);
            if (bar.evaluate().isNotEmpty) expect(tester.getRect(bar).top, lessThan(was));
            await settle(tester);
            fits();
          }
          expect([...sent, ...pasted()], isEmpty);
          await tester.pump(const Duration(seconds: 4));
        });
      }
    }
  });
}
