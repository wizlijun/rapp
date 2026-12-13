// 豆包说完直接发到远端 wired into MainState (dictation-clip design 2026-12-07).
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/app_profile.dart';
import 'package:rapp/embed/dictation.dart';
import 'package:rapp/embed/inline_bar.dart';
import 'package:rapp/embed/remote_session.dart';
import 'package:rapp/embed/voice_button.dart';
import 'package:rapp/embed/voice_key_gate.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/side_panel.dart';

import '../embed/voice_button_test.dart' show FakeVoice;
import '../fakes.dart';
import 'helpers.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('test/dictation');
  late Directory tmp;
  late MainState s;
  late FakeSessionPort port;
  late FakeVoice voice;
  late Dictation d;
  late RemoteSession a, b;
  late List<Object?> enables;
  late List<String> logs;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('dictation_test');
    Directory('${tmp.path}/local').createSync();
    File('${tmp.path}/local/service.json').writeAsStringSync('{"id":"dev1"}');
    enables = [];
    logs = [];
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(channel, (c) async {
      if (c.method == 'enable') enables.add(c.arguments);
      return null;
    });
    port = FakeSessionPort();
    d = Dictation(channel: channel);
    s = MainState(
        hub: HubClient(FakeTransport()),
        data: DataDir(tmp.path),
        prefs: UiPrefs(),
        port: port,
        voice: voice = FakeVoice(),
        dictation: d,
        log: logs.add);
    s.remote[1] = a = RemoteSession(1, 'Safari');
    s.remote[2] = b = RemoteSession(2, 'Notes');
    s.pictureFocused = 1;
  });
  tearDown(() {
    s.dispose();
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(channel, null);
    tmp.deleteSync(recursive: true);
  });

  Future<void> native(String m, [Object? args]) => d.handle(MethodCall(m, args));
  Future<void> say(int id, String text) async {
    await native('start', {'id': id});
    await native('stop');
    await native('text', {'id': id, 'text': text});
  }

  List<(Object?, Object?)> sends() =>
      [for (final c in port.calls) if (c.$1 == 'composer_send') (c.$2['sid'], c.$2['pieces'])];

  test('goes at once to the session with the keys, however long, and the log has no words', () async {
    const long = '帮我把昨天说的那个登录页面的按钮颜色改成蓝色然后跑一下测试';
    await say(1, '$long\n');
    expect(sends().single.$1, 1);
    expect(sends().single.$2, [
      {'text': long}
    ]);
    expect(logs.join(), isNot(contains('登录')));
  });

  for (final after in AfterSend.values) {
    test('Return follows the app: ${after.name}', () async {
      var returns = 0;
      final rs = s.remote[1] = RemoteSession(1, 'Safari', onReturn: () => returns++)
        ..setProfile(ResolvedProfile(afterSend: after));
      await say(1, '你好');
      rs.composer.done(1, null);
      expect(returns, after == AfterSend.pressReturn ? 1 : 0);
    });
  }

  test('not sent when the keys moved to another session, or were nowhere', () async {
    await native('start', {'id': 1});
    s.pictureFocused = 2;
    await native('text', {'id': 1, 'text': '你好'});
    s.pictureFocused = null;
    await native('start', {'id': 2});
    s.pictureFocused = 2;
    await native('text', {'id': 2, 'text': '你好'});
    expect(sends(), isEmpty);
    await say(3, '好了');
    expect(sends().single.$1, 2);
    expect(b.composer.busy, isTrue);
  });

  test('a text no recording started is not sent', () async {
    await native('text', {'id': 9, 'text': '你好'});
    expect(sends(), isEmpty);
  });

  test('a text terminal with the keyboard gets it', () async {
    s.pictureFocused = null;
    b.termFocused = () => true;
    await say(1, 'ls');
    expect(sends().single.$1, 2);
  });

  test('while the last text is still going, the next stays in the draft', () async {
    await say(1, '第一句');
    await say(2, '第二句');
    await Future<void>.delayed(Duration.zero);
    expect(sends().length, 1);
    expect(a.composer.draftText, '第二句');
    expect(s.hint, voiceBusy);
  });

  test('豆包 and rapp on one key: rapp lets go, whoever came first', () async {
    final keys = <(Object, VoiceKeyPhase)>[];
    final sub = s.voiceKeys.listen(keys.add);
    await voice.start();
    await native('start', {'id': 1});
    s.voiceKey(1, VoiceKeyPhase.start);
    await Future<void>.delayed(Duration.zero);
    expect(keys, [(1, VoiceKeyPhase.cancel)]);
    expect(port.calls.where((c) => c.$1 == 'voice_end').length, 1);
    await native('stop');
    s.voiceKey(1, VoiceKeyPhase.start);
    await Future<void>.delayed(Duration.zero);
    expect(keys.last, (1, VoiceKeyPhase.start));
    await sub.cancel();
  });

  // 就地写作条 (inline-ime §4.5): with the bar up, 豆包's words are the bar's.
  group('the inline bar', () {
    void barUp() {
      s.pictureFocused = null; // the bar's editor has the keys
      a.composer.openBar(const InlineBar());
      a.composer.editorFocused = true;
    }

    test('豆包 typed into the bar: its clipboard copy is not sent again', () async {
      barUp();
      await native('start', {'id': 1});
      a.composer.editorChanged(); // the input method wrote into the bar while it listened
      await native('stop');
      await native('text', {'id': 1, 'text': '修复登录'});
      expect(sends(), isEmpty);
      expect(a.composer.draft, isEmpty); // nothing added twice
      expect(logs.any((l) => l.contains('kept in the bar')), isTrue);
    });

    test('豆包 did not type into the bar: its words go in at the caret, nothing is sent', () async {
      barUp();
      await say(1, '修复登录');
      expect(sends(), isEmpty);
      expect(a.composer.draft, '修复登录');
    });

    test('no bar: sent at once, as before', () async {
      await say(1, '修复登录');
      expect(sends().single.$1, 1);
    });
  });

  test('a refused clipboard says where to allow it', () async {
    await native('paste_access', {'denied': true});
    expect(s.hint, contains('从其他App粘贴'));
  });

  testWidgets('the switch: on by default, saved, told to native', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    try {
      await tester.binding.setSurfaceSize(const Size(800, 1400));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      await tester.pumpWidget(wrap(SidePanel(state: s, devicesTab: const Text('d'))));
      expect(enables, [true]);
      await tester.ensureVisible(find.byKey(const Key('dictation-direct')));
      await tester.tap(find.byKey(const Key('dictation-direct')));
      await tester.pump();
      expect(enables, [true, false]);
      expect(UiPrefs.load('${tmp.path}/devices/dev1').dictationDirect, isFalse);
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  });
}
