import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_voice.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('rapp/speech');
  final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  tearDown(() => messenger.setMockMethodCallHandler(channel, null));

  test('the system-only build keeps the system recognizer wording and wait', () {
    final v = androidVoiceInput(wx: false);
    addTearDown(v.dispose);
    expect(v.languageHint, androidVoiceLanguageHint);
    expect(v.finalWait, const Duration(seconds: 2));
    expect(v.unavailableText, androidVoiceUnavailable);
  });

  test('the official default build carries wx auto-fallback wording and waits 5.1 s for the final', () {
    final v = androidVoiceInput();
    addTearDown(v.dispose);
    expect(v.languageHint, androidWxLanguageHint);
    expect(v.finalWait, const Duration(milliseconds: 5100));
    expect(v.deniedText, androidVoiceDenied);
  });

  test('the wx engine reply replaces the preset unavailable text (spec §5.4)', () async {
    messenger.setMockMethodCallHandler(
        channel,
        (c) async => c.method == 'engine'
            ? {'name': 'wx', 'final_wait_ms': 5100, 'denied': '需要麦克风权限', 'unavailable': '这台手机跑不了离线语音模型'}
            : null);
    final v = androidVoiceInput(wx: true);
    addTearDown(v.dispose);
    await v.loadEngine(localDir: '/d/local');
    expect(v.engineName, 'wx');
    expect(v.unavailableText, '这台手机跑不了离线语音模型');
    expect(v.finalWait, const Duration(milliseconds: 5100));
    expect(v.languageHint, androidWxLanguageHint);
  });

  test('the wx auto-engine switch defaults to on unless --dart-define=RAPP_SPEECH=system', () {
    expect(androidSpeechWx, isTrue);
  });
}
