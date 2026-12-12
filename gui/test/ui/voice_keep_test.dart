// SF-261212-07: what was said is never lost to a dropped link, a reconnect (that works or not), a switch of device,
// or a restart of the app.
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/dictation.dart';
import 'package:rapp/embed/flutter_editor.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/embed/voice_button.dart';
import 'package:rapp/embed/voice_input.dart';
import 'package:rapp/embed/voice_key_gate.dart';
import 'package:rapp/history/draft_store.dart';
import 'package:rapp/history/input_recorder.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/lifecycle.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/stage.dart';

import '../embed/voice_button_test.dart' show FakeVoice;
import '../fakes.dart';
import 'helpers.dart';

/// One run of the app on [dir].
class _App {
  _App(this.dir) {
    var sid = 0;
    t.onSend = (m) {
      if (m['cmd'] != 'open') return;
      if (failOpen case final why?) {
        t.emit({'event': 'error', 'req': m['req'], 'error': why});
        return;
      }
      t.emit({
        'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan',
        'port': 5001, 'token': 'tk', 'req': m['req'],
      });
    };
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
        {'id': '222', 'name': 'studio'},
      ],
    });
    state = MainState(hub: HubClient(t), data: DataDir(dir.path), prefs: UiPrefs(), port: port, voice: voice);
    // The hub read the hosts before it listened.
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
        {'id': '222', 'name': 'studio'},
      ],
    });
  }

  final Directory dir;
  final t = FakeTransport();
  final port = FakeSessionPort();
  final voice = FakeVoice();
  late final MainState state;
  String? failOpen;

  SessionRecord get record => state.recordFor('111/Safari')!;

  Future<void> show(WidgetTester tester) async {
    await tester.pumpWidget(wrap(SizedBox(width: 1000, height: 700, child: Stage(state: state, composerEditor: FlutterEditor.new))));
    await _settle(tester);
  }

  /// Opens Safari on [device]; its first picture comes.
  Future<void> open(WidgetTester tester, [String device = '111']) async {
    unawaited(state.openOrSwitch(device, 'Safari', 'Safari'));
    await _settle(tester);
    picture(state.recordFor('$device/Safari')!.sid!);
    await _settle(tester);
  }

  void picture(Object sid) {
    port.emit(ReadyEvent(sid, 'Safari'));
    port.emit(WindowsEvent(sid, [
      const RemoteWindow(
        id: 7, parent: 0, kind: WindowKind.normal, title: 'w', rect: Rect.fromLTWH(0, 0, 400, 328), titleBar: 28,
        resizable: true, focused: false, texture: 7, visible: Rect.fromLTWH(0, 0, 1, 1),
      ),
    ]));
  }

  Future<void> drop(WidgetTester tester, [String reason = 'connection closed']) async {
    port.emit(DisconnectedEvent(record.sid!, reason));
    await _settle(tester);
  }

  /// A reconnect up to the swap onto the new session.
  Future<void> reconnect(WidgetTester tester) async {
    unawaited(state.reconnect('111/Safari'));
    await _settle(tester);
    if (record.phase == Phase.live) picture(record.sid!);
    await _settle(tester);
  }

  List<Object?> get sends => [for (final c in port.calls) if (c.$1 == 'composer_send') (c.$2['sid'], c.$2['pieces'])];
  String get draft => state.currentRemote!.composer.draftText;

  bool _gone = false;

  Future<void> quit(WidgetTester tester) async {
    if (_gone) return;
    _gone = true;
    await tester.pumpWidget(const SizedBox());
    state.stopReconnectCurrent();
    state.dispose();
    await _settle(tester);
  }
}

void unawaited(Future<void> f) {}

Future<void> _settle(WidgetTester tester) async {
  for (var i = 0; i < 4; i++) {
    await tester.pump(const Duration(milliseconds: 60));
  }
}

final _hold = find.byKey(const Key('voice-hold'));
final _bubble = find.byKey(const Key('voice-panel'));

Future<TestGesture> _press(WidgetTester tester) async {
  final g = await tester.startGesture(tester.getCenter(_hold));
  await tester.pump();
  await tester.pump(const Duration(milliseconds: 240));
  return g;
}

Future<void> _lift(WidgetTester tester, TestGesture g) async {
  await g.up();
  await _settle(tester);
  await tester.pump(const Duration(milliseconds: 400));
}

void _say(FakeVoice v, String words) {
  v.stopResult = words;
  v.partial(words);
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('voice_keep'));
  tearDown(() => tmp.deleteSync(recursive: true));

  void phone(String name, Future<void> Function(WidgetTester tester, _App app) body) =>
      testWidgets(name, (tester) async {
        debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
        tester.view.physicalSize = const Size(1200, 900);
        tester.view.devicePixelRatio = 1;
        try {
          final app = _App(tmp);
          await _settle(tester);
          await app.show(tester);
          await app.open(tester);
          await body(tester, app);
          await app.quit(tester);
          await tester.pump(const Duration(seconds: 20));
        } finally {
          tester.view.reset();
          debugDefaultTargetPlatformOverride = null;
        }
      });

  group('断线', () {
    phone('a drop in the middle of a sentence: the hold stays, what comes after is taken down too', (tester, app) async {
      final g = await _press(tester);
      _say(app.voice, '前半句');
      await tester.pump();
      await app.drop(tester);
      expect(app.record.frozen, isTrue);
      expect(_bubble, findsOneWidget, reason: 'the voice window stays');
      expect(app.voice.cancelled, isFalse);
      _say(app.voice, '前半句，后半句');
      await _lift(tester, g);
      expect(app.draft, '前半句，后半句');
      expect(app.state.currentRemote!.composer.open, isTrue);
      expect(app.sends, isEmpty);
    });

    phone('a reason that is not retried: the stage still stays while words wait', (tester, app) async {
      final g = await _press(tester);
      _say(app.voice, '别丢');
      await tester.pump();
      await app.drop(tester, 'something odd');
      expect(app.record.frozen, isTrue);
      await _lift(tester, g);
      expect(app.draft, '别丢');
    });

    phone('the recogniser stops with the link down: the words stay', (tester, app) async {
      final g = await _press(tester);
      _say(app.voice, '听到一半');
      await tester.pump();
      await app.drop(tester);
      app.voice.onError!('failed');
      await _settle(tester);
      expect(app.draft, '听到一半');
      await tester.pump(const Duration(milliseconds: 400));
      expect(find.text(voiceKept), findsOneWidget);
      await g.up();
    });

    phone('the recogniser cannot start with the link down: it says nothing was taken down', (tester, app) async {
      await app.drop(tester);
      app.voice.startResult = VoiceStart.unavailable;
      final g = await _press(tester);
      await _lift(tester, g);
      expect(find.text(voiceOfflineMissed), findsOneWidget);
    });
  });

  group('重连成功', () {
    phone('the swap happens under the finger: the hold goes on and sends to the new session', (tester, app) async {
      final g = await _press(tester);
      _say(app.voice, '前半句');
      await tester.pump();
      await app.drop(tester);
      await app.reconnect(tester);
      expect(app.record.sid, 2);
      expect(app.record.frozen, isFalse);
      expect(_bubble, findsOneWidget);
      expect(app.voice.cancelled, isFalse);
      _say(app.voice, '前半句后半句');
      await _lift(tester, g);
      final sent = app.port.calls.singleWhere((c) => c.$1 == 'composer_send').$2;
      expect(sent['sid'], 2);
      expect(sent['pieces'], [
        {'text': '前半句后半句'},
      ]);
    });

    phone('words said while it was down are in the new session\'s panel, to be sent', (tester, app) async {
      await app.drop(tester);
      final g = await _press(tester);
      _say(app.voice, '断线时说的');
      await _lift(tester, g);
      await app.reconnect(tester);
      expect(app.record.sid, 2);
      expect(app.draft, '断线时说的');
      expect(app.state.currentRemote!.composer.open, isTrue);
    });
  });

  group('重连失败', () {
    for (final why in ['timed out', 'something odd']) {
      phone('it fails ($why): the words and the panel stay', (tester, app) async {
        app.failOpen = why;
        await app.drop(tester);
        final g = await _press(tester);
        _say(app.voice, '不能白说');
        await _lift(tester, g);
        await app.reconnect(tester);
        expect(app.record.phase, Phase.disconnected);
        expect(app.record.frozen, isTrue);
        expect(app.draft, '不能白说');
        expect(find.byKey(const Key('composer-open')), findsOneWidget);
        expect(app.state.currentRemote!.composer.open, isTrue);
      });
    }

    phone('it fails in the middle of a sentence: the hold goes on', (tester, app) async {
      final g = await _press(tester);
      _say(app.voice, '一');
      app.failOpen = 'timed out';
      await app.drop(tester);
      await app.reconnect(tester);
      expect(_bubble, findsOneWidget);
      _say(app.voice, '一二');
      await _lift(tester, g);
      expect(app.draft, '一二');
    });
  });

  group('切换设备', () {
    phone('a switch in the middle of a sentence: the words are in the panel they were said to', (tester, app) async {
      await app.open(tester, '222');
      app.state.select('111/Safari');
      await _settle(tester);
      final g = await _press(tester);
      _say(app.voice, '说给 mini 的');
      await tester.pump();
      app.state.select('222/Safari');
      await _settle(tester);
      expect(app.draft, '', reason: 'not the other device\'s');
      app.state.select('111/Safari');
      await _settle(tester);
      expect(app.draft, '说给 mini 的');
      expect(app.state.currentRemote!.composer.open, isTrue);
      expect(app.sends, isEmpty);
      await g.up(); // the finger's late lift finds nothing to release
      await _settle(tester);
      expect(app.sends, isEmpty);
    });
  });

  group('App 重启', () {
    Future<_App> again(WidgetTester tester) async {
      final app = _App(tmp);
      await _settle(tester);
      await app.show(tester);
      await app.open(tester);
      return app;
    }

    phone('words that did not go are back in the panel', (tester, app) async {
      await app.drop(tester);
      final g = await _press(tester);
      _say(app.voice, '重启也在');
      await _lift(tester, g);
      await app.quit(tester);
      final next = await again(tester);
      expect(next.draft, '重启也在');
      expect(next.state.currentRemote!.composer.open, isTrue);
      await next.quit(tester);
    });

    phone('quit in the middle of a sentence: what was heard is back', (tester, app) async {
      await _press(tester);
      _say(app.voice, '还没松手');
      await tester.pump();
      // The process dies: nothing is released and nothing disposed before the next run reads the disk.
      final next = await again(tester);
      expect(next.draft, '还没松手');
      await next.quit(tester);
    });

    phone('a voice send that failed with the link is kept, though the history recorded it', (tester, app) async {
      final g = await _press(tester);
      _say(app.voice, '发到一半断了');
      await _lift(tester, g);
      expect(app.sends, hasLength(1));
      await app.drop(tester);
      expect(app.state.currentRemote!.composer.failed.single.text, '发到一半断了');
      await app.quit(tester);
      final next = await again(tester);
      expect(next.draft, '发到一半断了');
      await next.quit(tester);
    });
  });

  for (final platform in [TargetPlatform.macOS, TargetPlatform.linux]) {
    testWidgets('${platform.name}: a hotkey hold goes on over a reconnect, and its release (of the old sid) ends it', (tester) async {
      debugDefaultTargetPlatformOverride = platform;
      tester.view.physicalSize = const Size(1200, 900);
      tester.view.devicePixelRatio = 1;
      try {
        final app = _App(tmp);
        await _settle(tester);
        await app.show(tester);
        await app.open(tester);
        app.port.emit(const VoiceKeyEvent(1, VoiceKeyPhase.start));
        await _settle(tester);
        _say(app.voice, '按着键说');
        await app.drop(tester);
        await app.reconnect(tester);
        expect(app.record.sid, 2);
        expect(app.voice.cancelled, isFalse);
        app.port.emit(VoiceKeyEvent(app.record.sid!, VoiceKeyPhase.release));
        await _settle(tester);
        expect(app.voice.stops, 1);
        expect(app.sends, hasLength(1));
        await app.quit(tester);
        await tester.pump(const Duration(seconds: 20));
      } finally {
        tester.view.reset();
        debugDefaultTargetPlatformOverride = null;
      }
    });
  }

  phone('words for a session that is not open wait in its draft file for the next open', (tester, app) async {
    app.state.keepWords('222/Safari', '卡片上说的');
    await _settle(tester);
    await app.open(tester, '222');
    expect(app.draft, '卡片上说的');
    expect(app.state.currentRemote!.composer.open, isTrue);
  });

  test('豆包: words whose link went are kept; after a reconnect they go to the new session', () async {
    final d = Dictation(channel: const MethodChannel('test/dictation'));
    var target = 1 as Object?;
    var down = false;
    final sent = <(Object, String)>[], kept = <(Object, String)>[];
    d
      ..target = (() => target)
      ..slot = ((sid) => 'a')
      ..lost = ((sid) => down)
      ..onText = ((sid, t) => sent.add((sid, t)))
      ..onLost = ((sid, t) => kept.add((sid, t)));
    await d.handle(const MethodCall('start', {'id': 1}));
    down = true;
    await d.handle(const MethodCall('text', {'id': 1, 'text': '断线时'}));
    down = false;
    await d.handle(const MethodCall('start', {'id': 2}));
    target = 2;
    await d.handle(const MethodCall('text', {'id': 2, 'text': '重连后'}));
    expect(kept, [(1, '断线时')]);
    expect(sent, [(2, '重连后')]);
  });

  test('a draft with said words is never cleared away for being old', () async {
    final data = DataDir(tmp.path);
    Directory(data.localDir).createSync(recursive: true);
    File('${data.localDir}/service.json').writeAsStringSync('{"id":"dev1"}');
    final store = DraftStore(() => data.draftsDir);
    for (final (key, meta) in [('h/said', {'voice': true}), ('h/typed', <String, Object?>{})]) {
      await store.save(DraftFile(key: key, text: 'x', meta: meta));
      File(store.pathFor(key)).setLastModifiedSync(DateTime.now().subtract(const Duration(days: 30)));
    }
    final r = InputRecorder(data: () => data, enabled: () => true);
    await r.sweep();
    await r.idle();
    expect(store.load('h/typed'), isNull, reason: 'typed and old: into the history, as before');
    expect(store.load('h/said')?.text, 'x');
  });
}
