import 'dart:async';

import 'package:fake_async/fake_async.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_voice.dart';
import 'package:rapp/embed/voice_input.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('rapp/speech');
  final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  tearDown(() => messenger.setMockMethodCallHandler(channel, null));

  test('the system-only build keeps the system recognizer wording and wait', () {
    final v = androidVoiceInput(xasr: false);
    addTearDown(v.dispose);
    expect(v.languageHint, androidVoiceLanguageHint);
    expect(v.finalWait, const Duration(seconds: 2));
    expect(v.unavailableText, androidVoiceUnavailable);
  });

  test('the default build carries the offline wording and waits 5.1 s for the final', () {
    final v = androidVoiceInput();
    addTearDown(v.dispose);
    expect(v.languageHint, androidXasrLanguageHint);
    expect(v.finalWait, const Duration(milliseconds: 5100));
    expect(v.deniedText, androidVoiceDenied);
  });

  test('the engine reply replaces the preset unavailable text (spec §5.4)', () async {
    messenger.setMockMethodCallHandler(
        channel,
        (c) async => c.method == 'engine'
            ? {'name': 'xasr', 'final_wait_ms': 5100, 'denied': '需要麦克风权限', 'unavailable': '还没有离线语音模型，到设置的「语音识别」里点下载'}
            : null);
    final v = androidVoiceInput(xasr: true);
    addTearDown(v.dispose);
    await v.loadEngine(localDir: '/d/local');
    expect(v.engineName, 'xasr');
    expect(v.unavailableText, '还没有离线语音模型，到设置的「语音识别」里点下载');
    expect(v.finalWait, const Duration(milliseconds: 5100));
    expect(v.languageHint, androidXasrLanguageHint);
  });

  group('native answers available late (android-parity)', () {
    VoiceInput made() => VoiceInput(finalWait: const Duration(seconds: 2));

    test('in time: the voice now, nothing later', () {
      fakeAsync((t) {
        final asked = Completer<bool>();
        final a = androidVoiceAnswers(asked.future, make: made);
        VoiceInput? now, later = made();
        a.now.then((v) => now = v);
        a.later.then((v) => later = v);
        t.elapse(const Duration(seconds: 1));
        asked.complete(true);
        t.flushMicrotasks();
        expect(now, isNotNull);
        expect(later, isNull);
      });
    });

    test('after 3 s: none at launch, the voice once it says yes', () {
      fakeAsync((t) {
        final asked = Completer<bool>();
        final a = androidVoiceAnswers(asked.future, make: made);
        VoiceInput? now = made(), later;
        var laterCame = false;
        a.now.then((v) => now = v);
        a.later.then((v) {
          later = v;
          laterCame = true;
        });
        t.elapse(const Duration(seconds: 3));
        expect(now, isNull, reason: 'the launch does not wait past 3 s');
        t.elapse(const Duration(seconds: 7));
        expect(laterCame, isFalse);
        asked.complete(true);
        t.flushMicrotasks();
        expect(later, isNotNull);
      });
    });

    test('a late no, a late failure, or nothing at all within a minute: no voice', () {
      for (final end in <void Function(Completer<bool>)>[(c) => c.complete(false), (c) => c.completeError(StateError('x')), (_) {}]) {
        fakeAsync((t) {
          final asked = Completer<bool>();
          final a = androidVoiceAnswers(asked.future, make: made);
          var later = 'waiting';
          a.later.then((v) => later = v == null ? 'none' : 'voice');
          t.elapse(const Duration(seconds: 5));
          end(asked);
          t.elapse(const Duration(seconds: 60));
          expect(later, 'none');
        });
      }
    });
  });

  test('the offline engine switch defaults to on unless --dart-define=RAPP_SPEECH=system', () {
    expect(androidSpeechXasr, isTrue);
  });
}
