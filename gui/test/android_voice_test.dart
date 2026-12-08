import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_voice.dart';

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

  test('the offline engine switch defaults to on unless --dart-define=RAPP_SPEECH=system', () {
    expect(androidSpeechXasr, isTrue);
  });
}
