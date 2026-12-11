import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/voice_ime.dart';

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('voice_ime'));
  tearDown(() => tmp.deleteSync(recursive: true));

  test('names', () {
    for (final n in ['DoubaoIme.app', '豆包输入法.lnk', 'iFlyIME.app', 'Typeless.app', 'Wispr Flow.app']) {
      expect(isVoiceIme(n), isTrue, reason: n);
    }
    for (final n in ['豆包.app', 'Doubao.app', 'Fcitx5.app', 'SogouInput.app', 'WeType.app', 'rapp.app']) {
      expect(isVoiceIme(n), isFalse, reason: n);
    }
  });

  test('found by name in a folder; the folder path itself does not count', () async {
    final d = Directory('${tmp.path}/typeless')..createSync();
    Future<bool> ask() => voiceImeInstalled(const {}, 'macos', dirs: ['${tmp.path}/none', d.path]);
    expect(await ask(), isFalse);
    Directory('${d.path}/DoubaoIme.app').createSync();
    expect(await ask(), isTrue);
  });

  test('Windows also asks for the registered input methods; a failure is none', () async {
    Future<bool> ask(Future<String> Function() ims) => voiceImeInstalled(const {}, 'windows', dirs: const [], inputMethods: ims);
    expect(await ask(() async => '    Description    REG_SZ    豆包输入法'), isTrue);
    expect(await ask(() async => '    Description    REG_SZ    Microsoft Pinyin'), isFalse);
    expect(await ask(() async => throw const ProcessException('reg', [])), isFalse);
  });

  test('where to look', () {
    expect(voiceImeDirs(const {'HOME': '/Users/x'}, 'macos'), contains('/Users/x/Library/Input Methods'));
    expect(voiceImeDirs(const {'ProgramData': r'C:\ProgramData'}, 'windows'),
        [r'C:\ProgramData\Microsoft\Windows\Start Menu\Programs']);
    expect(voiceImeDirs(const {'HOME': '/home/x'}, 'linux'),
        ['/home/x/.local/share/applications', '/usr/local/share/applications', '/usr/share/applications']);
    expect(isVoiceIme('superwhisper.desktop'), isTrue);
  });
}
