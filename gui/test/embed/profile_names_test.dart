// The built-in app profiles' names follow the app's language (names: {en, zh, ja}, English first); a name the person
// gave a profile stays theirs in every language.
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/app_profile.dart';
import 'package:rapp/l10n/language.dart';

void main() {
  final builtin = parseProfiles(jsonDecode(File('assets/app_profiles.json').readAsStringSync()));
  const term = 'com.apple.Terminal';
  String? shown(List<AppProfile> mine, AppLanguage l) {
    currentLanguageForTest = l;
    return resolveProfile(term, mine: mine, builtin: builtin).name;
  }

  test('a built-in name in each language, English when one is missing', () {
    expect(shown(const [], AppLanguage.en), 'Terminal');
    expect(shown(const [], AppLanguage.ja), 'ターミナル');
    expect(shown(const [], AppLanguage.zh), '终端');
    final wechat = builtin.firstWhere((p) => p.matches('com.tencent.xinWeChat'));
    expect([for (final l in AppLanguage.values) wechat.nameIn(l)], ['WeChat', '微信', 'WeChat']);
    final noNames = AppProfile(ids: ['x'], name: 'iTerm2');
    expect(noNames.nameIn(AppLanguage.ja), 'iTerm2');
    expect(AppProfile(ids: ['x'], name: '甲', names: {'en': 'A'}).nameIn(AppLanguage.ja), 'A');
  });

  test('a name the person picked stays theirs in every language', () {
    final mine = [AppProfile(ids: [term], name: 'My shell', fps: 5)];
    for (final l in AppLanguage.values) {
      expect(shown(mine, l), 'My shell');
    }
  });

  test('a built-in name kept in the person\'s file (an older app) still follows the language', () {
    final mine = [AppProfile(ids: [term], name: '终端', fps: 5)];
    expect(shown(mine, AppLanguage.en), 'Terminal');
    expect(shown(mine, AppLanguage.ja), 'ターミナル');
    expect(shown(mine, AppLanguage.zh), '终端');
    expect(resolveProfile(term, mine: mine, builtin: builtin).stream.fps, 5, reason: 'the rest of their changes still count');
  });

  test('names are never written to the person\'s file', () {
    final copy = builtin.firstWhere((p) => p.matches(term)).copy();
    expect(copy.names, isNotNull);
    expect(copy.toJson().containsKey('names'), isFalse);
    expect(AppProfile.fromJson({'ids': ['a'], 'names': {'en': ' ', 'ja': 3}})!.names, isNull);
  });
}
