// Is a voice input method installed on this computer (macOS, Windows)? Then rApp's own voice input starts off
// (built-in voice design, 2026-12-07): two of them on one key, 右 ⌥ / 右 Alt, both hear the same words.
import 'dart:async';
import 'dart:io';

/// Input methods and dictation apps people get for talking, as their app, folder, shortcut or input method is named.
/// Not the ones that are mainly for typing and can also listen (搜狗, 微信输入法): those users may well use rApp's.
const _voiceImes = [
  'doubaoime', '豆包输入法', //
  'iflyime', '讯飞输入法', '讯飞语音输入法',
  'typeless', 'wispr flow', 'wisprflow', '闪电说',
  'superwhisper', 'voxtype', 'nerd-dictation', 'hyprvoice',
];

bool isVoiceIme(String name) {
  final n = name.toLowerCase();
  return _voiceImes.any(n.contains);
}

/// Where the installed apps and input methods of [os] are named.
List<String> voiceImeDirs(Map<String, String> env, String os) {
  String? v(String k) => (env[k] ?? '').isEmpty ? null : env[k];
  return switch (os) {
    'macos' => [
        '/Library/Input Methods',
        '/Applications',
        if (v('HOME') case final h?) ...['$h/Library/Input Methods', '$h/Applications'],
      ],
    'windows' => [
        for (final k in ['ProgramFiles', 'ProgramFiles(x86)', 'LOCALAPPDATA', 'APPDATA']) ?v(k),
        if (v('LOCALAPPDATA') case final l?) '$l\\Programs',
        for (final k in ['ProgramData', 'APPDATA'])
          if (v(k) case final d?) '$d\\Microsoft\\Windows\\Start Menu\\Programs',
      ],
    'linux' => [
        if (v('XDG_DATA_HOME') case final x?) '$x/applications' else if (v('HOME') case final h?) '$h/.local/share/applications',
        '/usr/local/share/applications',
        '/usr/share/applications',
      ],
    _ => const [],
  };
}

/// Names only, nothing is opened. Any failure counts as none, so rApp's own voice stays as it was.
Future<bool> voiceImeInstalled(
  Map<String, String> env,
  String os, {
  List<String>? dirs,
  Future<String> Function()? inputMethods,
}) async {
  for (final d in dirs ?? voiceImeDirs(env, os)) {
    try {
      await for (final e in Directory(d).list(followLinks: false)) {
        if (isVoiceIme(e.path.substring(d.length))) return true;
      }
    } catch (_) {} // not there, or not ours to read
  }
  if (os != 'windows') return false;
  try {
    return isVoiceIme(await (inputMethods ?? _windowsInputMethods)().timeout(const Duration(seconds: 2)));
  } catch (_) {
    return false;
  }
}

/// The text services registered with Windows, by description.
Future<String> _windowsInputMethods() async {
  final r = await Process.run('reg', ['query', r'HKLM\SOFTWARE\Microsoft\CTF\TIP', '/s', '/v', 'Description']);
  return '${r.stdout}';
}
