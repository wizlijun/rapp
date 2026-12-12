// SF-261212-07 语音输入断线重连不丢内容 (voice-keep): every path a hold to talk can take when the link goes — the drop,
// a reconnect that works, one that fails, a switch to another session, the app quitting — loses nothing that was said.
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/composer_panel.dart' show composerLayer;
import 'package:rapp/embed/dictation.dart';
import 'package:rapp/embed/remote_session.dart';
import 'package:rapp/embed/flutter_editor.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/embed/voice_button.dart';
import 'package:rapp/embed/voice_input.dart' show VoiceStart;
import 'package:rapp/embed/voice_key_gate.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/backdrop.dart';
import 'package:rapp/ui/disconnected_stage.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/stage.dart';
import 'package:rapp/ui/tokens.dart';

import '../embed/voice_button_test.dart' show FakeVoice;
import '../fakes.dart';
import 'helpers.dart';

RemoteWindow _rw(int id) => RemoteWindow(
      id: id,
      parent: 0,
      kind: WindowKind.normal,
      title: 'w$id',
      rect: const Rect.fromLTWH(0, 0, 400, 328),
      titleBar: 28,
      resizable: true,
      focused: true,
      texture: 42,
      visible: const Rect.fromLTWH(0, 0, 1, 1),
    );

/// One app (a hub, its fake transport, the session port) around a [MainState] on a data dir.
class _App {
  _App(this.dir, this.voice) {
    t = FakeTransport();
    hub = HubClient(t);
    port = FakeSessionPort();
    t.onSend = (m) {
      final f = fail;
      if (m['cmd'] == 'close') {
        t.emit({'event': 'closed', 'sid': m['sid']});
        return;
      }
      if (m['cmd'] != 'open') return;
      if (f != null) {
        t.emit({'event': 'error', 'error': f, 'req': m['req']});
        return;
      }
      t.emit({
        'event': 'opened', 'sid': nextSid++, 'id': m['id'], 'app': m['app'], 'path': 'lan',
        'port': 5001, 'token': 'tk', 'req': m['req'],
      });
    };
  }

  final Directory dir;
  final FakeVoice voice;
  late final FakeTransport t;
  late final HubClient hub;
  late final FakeSessionPort port;
  late MainState s;
  int nextSid = 1;

  /// The next open fails with this hub error.
  String? fail;

  Future<void> start() async {
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await Future<void>.delayed(Duration.zero);
    s = MainState(hub: hub, data: DataDir(dir.path), prefs: UiPrefs(), port: port, voice: voice);
  }

  List<(Object?, Object?)> sends() => [
        for (final c in port.calls)
          if (c.$1 == 'composer_send') (c.$2['sid'], c.$2['pieces']),
      ];
}

void main() {
  late Directory tmp;
  late FakeVoice voice;
  late _App a;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  /// Lets the input record's file work finish: real IO (runAsync) and the test's own clock and microtasks, in turns.
  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 20; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 5)));
      await tester.pump(const Duration(milliseconds: 50));
    }
  }

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('voice_keep_test');
    voice = FakeVoice();
    a = _App(tmp, voice);
    await a.start();
  });

  tearDown(() {
    a.s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Widget stage(MainState s) => wrap(SizedBox(
        width: 1000,
        height: 700,
        child: Backdrop(theme: RappTheme.matrix, child: Stage(state: s, composerEditor: FlutterEditor.new)),
      ));

  /// Opens [app] on the stage and gives it its first picture: sid [a.nextSid] as it was.
  Future<int> open(WidgetTester tester, {String app = 'Safari', _App? on}) async {
    final x = on ?? a;
    final sid = x.nextSid;
    await tester.runAsync(() async {
      x.s.openOrSwitch('111', app, app);
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    await tester.pump();
    x.port.emit(ReadyEvent(sid, app));
    x.port.emit(WindowsEvent(sid, [_rw(5)]));
    await tester.pump();
    await tester.pump();
    return sid;
  }

  /// 重连 by hand (the automatic retry is stopped first, so no timer is left over), and the new session's first
  /// picture, which swaps it in. Returns the new sid.
  Future<int> reconnect(WidgetTester tester, {bool picture = true}) async {
    a.s.stopReconnectCurrent();
    final sid = a.nextSid;
    await tester.runAsync(() async {
      a.s.reconnectCurrent();
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    await tester.pump();
    if (picture) {
      a.port.emit(ReadyEvent(sid, a.s.currentRecord!.app));
      a.port.emit(WindowsEvent(sid, [_rw(5)]));
      await tester.pump();
      await tester.pump();
    }
    return sid;
  }

  final hold = find.byKey(const Key('voice-hold'));
  final bubble = find.byKey(const Key('voice-panel'));

  Future<TestGesture> press(WidgetTester tester) async {
    final g = await tester.startGesture(tester.getCenter(hold));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 240));
    return g;
  }

  Future<void> lift(WidgetTester tester, TestGesture g) async {
    await g.up();
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 200));
    await tester.pump(const Duration(milliseconds: 120));
  }

  void iosTest(String name, Future<void> Function(WidgetTester) body) => testWidgets(name, (tester) async {
        debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
        tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async => null);
        try {
          tester.view.physicalSize = const Size(1200, 900);
          tester.view.devicePixelRatio = 1;
          await body(tester);
          // Nothing left waiting: a frozen record's retry, a hint's timer.
          a.s.stopReconnectCurrent();
          await tester.pumpWidget(const SizedBox());
          await tester.pump(const Duration(seconds: 10));
        } finally {
          tester.view.reset();
          tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null);
          debugDefaultTargetPlatformOverride = null;
        }
      });

  void macTest(String name, Future<void> Function(WidgetTester) body) => testWidgets(name, (tester) async {
        debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
        try {
          tester.view.physicalSize = const Size(1200, 900);
          tester.view.devicePixelRatio = 1;
          await body(tester);
          a.s.stopReconnectCurrent();
          await tester.pumpWidget(const SizedBox());
          await tester.pump(const Duration(seconds: 10));
        } finally {
          tester.view.reset();
          debugDefaultTargetPlatformOverride = null;
        }
      });

  group('断线', () {
    iosTest('holding when the link drops: the bubble stays, the words go on, the release puts them in the panel',
        (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      final g = await press(tester);
      voice.partial('今天先');
      await tester.pump();
      a.port.emit(const DisconnectedEvent(1, 'connection closed'));
      await tester.pump();
      await tester.pump();
      expect(a.s.currentRecord!.frozen, isTrue);
      expect(bubble, findsOneWidget, reason: 'the hold is not remounted by the drop');
      expect(voice.cancelled, isFalse);
      voice.partial('今天先把报告写完');
      voice.stopResult = '今天先把报告写完';
      await lift(tester, g);
      final c = a.s.currentRemote!.composer;
      expect(c.draft, '今天先把报告写完');
      expect(c.open, isTrue);
      expect(c.said, isTrue);
      expect(a.sends(), isEmpty);
      expect(find.text(voiceBlocked), findsOneWidget);
    });

    iosTest('a drop that does not retry by itself keeps the stage while the panel holds words; without, as before',
        (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      a.s.currentRemote!.composer
        ..draft = '还没发的话'
        ..open = true;
      await tester.pump();
      a.port.emit(const DisconnectedEvent(1, 'host says: app quit'));
      await tester.pump();
      expect(a.s.currentRecord!.frozen, isTrue);
      expect(find.byType(DisconnectedStage), findsNothing);
      expect(find.byKey(const Key('offline-bar')), findsOneWidget);
      expect(a.s.currentRemote!.composer.draft, '还没发的话');
      expect(a.s.currentRemote!.composer.open, isTrue);

      // Nothing in the panel: the disconnected stage, as before.
      await open(tester, app: 'Notes');
      a.port.emit(const DisconnectedEvent(2, 'host says: app quit'));
      await tester.pump();
      expect(a.s.currentRecord!.frozen, isFalse);
      expect(find.byType(DisconnectedStage), findsOneWidget);
    });

    iosTest('the password, the user\'s own disconnect: the disconnected stage still comes; the words stay in the draft',
        (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      a.s.currentRemote!.composer
        ..draft = '还没发的话'
        ..open = true;
      a.port.emit(const DisconnectedEvent(1, 'bad password'));
      await tester.pump();
      expect(a.s.currentRecord!.frozen, isFalse);
      expect(find.byType(DisconnectedStage), findsOneWidget);
      expect(a.s.currentRemote!.composer.draft, '还没发的话');
    });

    iosTest('offline, a recogniser that will not start says 断线中，这段没记下', (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      a.port.emit(const DisconnectedEvent(1, 'connection closed'));
      await tester.pump();
      voice.startResult = VoiceStart.unavailable;
      final g = await press(tester);
      await lift(tester, g);
      expect(find.text(voiceOfflineMissed), findsOneWidget);
    });

    iosTest('offline, a recogniser that stops mid-hold: what it heard goes into the panel', (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      a.port.emit(const DisconnectedEvent(1, 'connection closed'));
      await tester.pump();
      final g = await press(tester);
      voice.partial('听到的半句');
      await tester.pump();
      voice.onError!('failed');
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      expect(a.s.currentRemote!.composer.draft, '听到的半句');
      expect(a.s.currentRemote!.composer.open, isTrue);
      expect(find.text(voiceKept), findsOneWidget);
      expect(a.sends(), isEmpty);
      await lift(tester, g);

      // Nothing heard: offline, it says so plainly.
      final g2 = await press(tester);
      voice.onError!('failed');
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      expect(find.text(voiceOfflineMissed), findsOneWidget);
      await lift(tester, g2);
    });
  });

  group('重连成功', () {
    iosTest('still holding when the new session takes the stage: the hold goes on, the release sends to it',
        (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      final g = await press(tester);
      voice.partial('接着说');
      a.port.emit(const DisconnectedEvent(1, 'connection closed'));
      await tester.pump();
      final fresh = await reconnect(tester);
      expect(a.s.currentRemote!.sid, fresh);
      expect(bubble, findsOneWidget, reason: 'the new sid does not remount the hold');
      expect(voice.cancelled, isFalse);
      voice.stopResult = '接着说完了';
      await lift(tester, g);
      expect(a.sends().single.$1, fresh);
      expect(a.sends().single.$2, [
        {'text': '接着说完了'},
      ]);
    });

    iosTest('what was said while offline is in the new session\'s panel, open, and is not sent by itself',
        (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      a.port.emit(const DisconnectedEvent(1, 'connection closed'));
      await tester.pump();
      final g = await press(tester);
      voice.stopResult = '断线时说的';
      await lift(tester, g);
      final fresh = await reconnect(tester);
      final c = a.s.currentRemote!.composer;
      expect(a.s.currentRemote!.sid, fresh);
      expect(c.draft, '断线时说的');
      expect(c.open, isTrue);
      expect(c.said, isTrue);
      expect(a.sends(), isEmpty);
    });

    iosTest('after the password: the panel that held words comes back open', (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      a.s.currentRemote!.composer
        ..draft = '还没发的话'
        ..open = true;
      a.port.emit(const DisconnectedEvent(1, 'password required'));
      await tester.pump();
      expect(find.byType(DisconnectedStage), findsOneWidget);
      await reconnect(tester);
      expect(a.s.currentRemote!.composer.draft, '还没发的话');
      expect(a.s.currentRemote!.composer.open, isTrue);
    });
  });

  group('重连失败', () {
    iosTest('a retry that fails for a reason that does not retry: the stage, the panel and the words stay', (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      a.port.emit(const DisconnectedEvent(1, 'connection closed'));
      await tester.pump();
      final g = await press(tester);
      voice.stopResult = '没白说';
      await lift(tester, g);
      a.fail = 'host says: app quit';
      await reconnect(tester, picture: false);
      expect(a.s.currentRecord!.frozen, isTrue);
      expect(find.byType(DisconnectedStage), findsNothing);
      expect(a.s.currentRemote!.composer.draft, '没白说');
      expect(a.s.currentRemote!.composer.open, isTrue);
    });

    iosTest('a retry that fails offline: still frozen, words kept; held through it, the release keeps them too',
        (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      final g = await press(tester);
      voice.partial('一直按着');
      a.port.emit(const DisconnectedEvent(1, 'connection closed'));
      await tester.pump();
      a.fail = 'offline';
      await reconnect(tester, picture: false);
      expect(a.s.currentRecord!.frozen, isTrue);
      expect(bubble, findsOneWidget);
      voice.stopResult = '一直按着说完';
      await lift(tester, g);
      expect(a.s.currentRemote!.composer.draft, '一直按着说完');
      expect(a.sends(), isEmpty);
    });
  });

  group('切换设备', () {
    iosTest('switching to another session mid-hold: the words go to the first one\'s panel, unsent', (tester) async {
      await tester.pumpWidget(stage(a.s));
      final notes = await open(tester, app: 'Notes');
      await open(tester);
      final g = await press(tester);
      voice.partial('说到一半');
      await tester.pump();
      a.s.select('111/Notes');
      await tester.pump();
      await tester.pump();
      expect(a.s.currentRemote!.sid, notes);
      final safari = a.s.remoteOfRecord(a.s.recordFor('111/Safari')!)!.composer;
      expect(safari.draft, '说到一半');
      expect(safari.open, isTrue);
      expect(a.s.currentRemote!.composer.draft, '');
      expect(a.sends(), isEmpty);
      expect(a.s.hint, '刚才说的话放进了 Safari 的输入框');
      await g.up();
      await tester.pump();
    });

    iosTest('the session ends mid-hold: the words wait in its draft and are in the panel when it opens again',
        (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      final g = await press(tester);
      voice.partial('会话没了也留着');
      await tester.pump();
      a.s.endCurrent(); // 结束会话 from elsewhere while the finger is still down
      a.port.emit(const ClosedEvent(1, 'closed'));
      await tester.pump();
      await tester.pump();
      expect(a.s.recordFor('111/Safari'), isNull);
      await settle(tester);
      await g.up();
      await tester.pump();
      await open(tester);
      expect(a.s.currentRemote!.composer.draft, '会话没了也留着');
      expect(a.s.currentRemote!.composer.open, isTrue);
    });
  });

  group('手机卡片', () {
    iosTest('a reply that did not go waits in the panel of its session, open or not yet open', (tester) async {
      await tester.pumpWidget(stage(a.s));
      a.s.keepSaid('111/Safari', '卡片上说的'); // what a card does when its reply does not go
      await tester.pump();
      await settle(tester);
      expect(a.s.hint, '会话已经结束，刚才说的话下次打开它时在输入框里');
      await open(tester);
      expect(a.s.currentRemote!.composer.draft, '卡片上说的');
      expect(a.s.currentRemote!.composer.open, isTrue);
      a.s.keepSaid('111/Safari', '又说一句');
      await settle(tester); // the open panel's editor takes it, and its copy follows
      expect(a.s.currentRemote!.composer.draft, '卡片上说的\n又说一句');
    });
  });

  group('App 重启', () {
    iosTest('words said and never sent are in the open panel after a restart', (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      a.port.emit(const DisconnectedEvent(1, 'connection closed'));
      await tester.pump();
      final g = await press(tester);
      voice.stopResult = '重启也在';
      await lift(tester, g);
      await settle(tester);
      a.s.stopReconnectCurrent();
      await tester.pumpWidget(const SizedBox());
      final b = _App(tmp, FakeVoice()); // its own: a MainState disposes its voice
      await tester.runAsync(b.start);
      addTearDown(b.s.dispose);
      await tester.pumpWidget(stage(b.s));
      await open(tester, on: b);
      final c = b.s.currentRemote!.composer;
      expect(c.draft, '重启也在');
      expect(c.open, isTrue);
      expect(c.said, isTrue);
    });

    iosTest('the app quits in the middle of a sentence: the next open has what was said so far', (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      final g = await press(tester);
      voice.partial('说到一半就退出了');
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 600)); // the backup takes it
      // Another run of the app on the same data, as after a crash: this one never got to hand anything on.
      final b = _App(tmp, FakeVoice()); // its own: a MainState disposes its voice
      await tester.runAsync(b.start);
      addTearDown(b.s.dispose);
      await open(tester, on: b);
      expect(b.s.currentRemote!.composer.draft, '说到一半就退出了');
      expect(b.s.currentRemote!.composer.open, isTrue);
      await g.up();
      await tester.pump();
    });

    iosTest('a hold that ends normally leaves no backup behind', (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      final g = await press(tester);
      voice.partial('发出去了');
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 600));
      voice.stopResult = '发出去了';
      await lift(tester, g);
      expect(a.sends(), hasLength(1));
      final held = Directory('${DataDir(tmp.path).localDir}/voice-held');
      expect(held.existsSync() ? held.listSync() : const [], isEmpty);
    });
  });

  group('电脑端快捷键', () {
    macTest('a hotkey hold over a reconnect: the release (old sid or new) ends it and sends to the new session',
        (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      a.s.voiceKey(1, VoiceKeyPhase.start);
      await tester.pump();
      await tester.pump();
      expect(voice.starts, 1);
      voice.partial('快捷键说的');
      a.port.emit(const DisconnectedEvent(1, 'connection closed'));
      await tester.pump();
      final fresh = await reconnect(tester);
      voice.stopResult = '快捷键说的';
      a.s.voiceKey(1, VoiceKeyPhase.release); // native's hold began on the old sid
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      expect(a.sends().single.$1, fresh);
      expect(a.sends().single.$2, [
        {'text': '快捷键说的'},
      ]);
    });

    macTest('losing the keyboard (an interrupt, not the user\'s Esc) keeps the words in the panel', (tester) async {
      await tester.pumpWidget(stage(a.s));
      await open(tester);
      a.s.voiceKey(1, VoiceKeyPhase.start);
      await tester.pump();
      voice.partial('切走了');
      await tester.pump();
      a.s.voiceKey(1, VoiceKeyPhase.interrupt);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      expect(a.s.currentRemote!.composer.draft, '切走了');
      expect(a.s.currentRemote!.composer.open, isTrue);
      expect(a.sends(), isEmpty);

      // Esc is the user's own 取消: nothing kept.
      a.s.currentRemote!.composer.draft = '';
      a.s.voiceKey(1, VoiceKeyPhase.start);
      await tester.pump();
      voice.partial('不要了');
      await tester.pump();
      a.s.voiceKey(1, VoiceKeyPhase.cancel);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      expect(a.s.currentRemote!.composer.draft, '');
    });
  });

  group('文字终端', () {
    // The terminal's stage puts its offline bar before the composer layer in one Stack: the bar coming must not
    // remount the layer (and the hold in it) by shifting it one place along.
    iosTest('the offline bar coming in front of the composer layer leaves a hold as it is', (tester) async {
      final rs = RemoteSession(7, 'term');
      addTearDown(rs.dispose);
      Widget layer({required bool bar}) => wrap(SizedBox(
            width: 1000,
            height: 700,
            child: Stack(children: [
              const Positioned.fill(child: SizedBox()),
              if (bar)
                const Positioned(key: ValueKey('stage-offline'), top: 0, left: 0, right: 0, child: Text('网络断了，正在重连…')),
              ...composerLayer(state: a.s, session: rs, port: a.port, editor: FlutterEditor.new),
            ]),
          ));
      await tester.pumpWidget(layer(bar: false));
      final g = await press(tester);
      voice.partial('终端里说的');
      await tester.pump();
      await tester.pumpWidget(layer(bar: true));
      await tester.pump();
      expect(bubble, findsOneWidget);
      expect(voice.cancelled, isFalse);
      voice.stopResult = '终端里说的';
      await lift(tester, g);
      expect(a.sends().single.$2, [
        {'text': '终端里说的'},
      ]);
    });
  });

  group('gate', () {
    test('only the user\'s Esc cancels; a resign, a click or a setting change interrupts', () {
      const esc = VoiceGateInput.down(53, 0);
      expect(userPhase(esc, VoiceKeyPhase.cancel), VoiceKeyPhase.cancel);
      expect(userPhase(VoiceGateInput.resign, VoiceKeyPhase.cancel), VoiceKeyPhase.interrupt);
      expect(userPhase(VoiceGateInput.pointer, VoiceKeyPhase.cancel), VoiceKeyPhase.interrupt);
      expect(userPhase(const VoiceGateInput.up(61), VoiceKeyPhase.release), VoiceKeyPhase.release);
      expect(userPhase(VoiceGateInput.resign, null), isNull);
    });
  });

  group('豆包', () {
    test('words for a session that reconnected meanwhile go to its new sid; offline, into its draft', () async {
      final d = Dictation(channel: const MethodChannel('test/dictation-keep'));
      addTearDown(d.dispose);
      Object? target = 1;
      final sent = <(Object, String)>[], kept = <(Object, String)>[];
      d
        ..target = (() => target)
        ..same = ((x, y) => {x, y}.difference({1, 2}).isEmpty) // 1 and 2: one session over a reconnect
        ..linkDown = ((sid) => sid == 1 && target == null)
        ..onText = ((sid, t) => sent.add((sid, t)))
        ..onKept = ((sid, t) => kept.add((sid, t)));
      await d.handle(const MethodCall('start', {'id': 1}));
      target = 2;
      await d.handle(const MethodCall('text', {'id': 1, 'text': '重连后'}));
      expect(sent, [(2, '重连后')]);
      target = 1;
      await d.handle(const MethodCall('start', {'id': 2}));
      target = null; // the picture lost the keys with the link
      await d.handle(const MethodCall('text', {'id': 2, 'text': '断线时'}));
      expect(kept, [(1, '断线时')]);
      target = 1;
      await d.handle(const MethodCall('start', {'id': 3}));
      target = 9; // the user went to another live session: the clipboard keeps them, as before
      await d.handle(const MethodCall('text', {'id': 3, 'text': '别处'}));
      expect(sent, hasLength(1));
      expect(kept, hasLength(1));
    });
  });
}
