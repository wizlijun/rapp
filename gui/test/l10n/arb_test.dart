// Every slice's ARB files (i18n spec §2.1, §4): English is the template; 中文 and 日本語 have the same messages and
// placeholders,
// Japanese marked 待母语审 until a native speaker read it, and the generated .dart run after the last edit.
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/language.dart';

void main() {
  final root = Directory('lib/l10n');
  final slices = [for (final d in root.listSync().whereType<Directory>()) d.path.split(RegExp(r'[\\/]')).last]..sort();

  Map<String, Object?> read(String slice, AppLanguage l) =>
      jsonDecode(File('lib/l10n/$slice/${slice}_${l.name}.arb').readAsStringSync()) as Map<String, Object?>;
  Set<String> messages(Map<String, Object?> arb) => {for (final k in arb.keys) if (!k.startsWith('@')) k};
  /// The placeholder names in a message: `{name}` and a plural's or select's `{name, …}` (not a case like `=1{1 device}`).
  Set<String> holes(String text) => {for (final m in RegExp(r'\{([A-Za-z_]\w*)\s*[,}]').allMatches(text)) m.group(1)!};

  test('English comes first: the template, the menu, the fallback', () {
    expect(AppLanguage.values.first, AppLanguage.en);
    expect(supportedLocales.first.languageCode, 'en');
    for (final d in slices) {
      expect(File('lib/l10n/$d/${d}_en.arb').existsSync(), isTrue, reason: d);
    }
  });

  test('the slices are the ones l10nDelegates lists', () {
    expect(slices, ['chat', 'common', 'embed', 'pages', 'phone', 'root', 'service', 'ui_a', 'ui_m']);
    expect(l10nDelegates.length, slices.length + 3);
  });

  for (final slice in slices) {
    test('$slice: every language has every message, with the same placeholders', () {
      final en = read(slice, AppLanguage.en);
      for (final l in AppLanguage.values) {
        final arb = read(slice, l);
        expect(arb['@@locale'], l.name);
        expect(messages(arb), messages(en), reason: '$slice ${l.name}');
        if (l != AppLanguage.en) {
          expect(arb.keys.where((k) => k.startsWith('@') && !k.startsWith('@@')), isEmpty,
              reason: '$slice ${l.name}: descriptions and placeholders go in the English template only');
        }
        for (final k in messages(en)) {
          final want = holes(en[k] as String);
          expect(holes(arb[k] as String), want, reason: '$slice ${l.name} $k');
        }
      }
      expect(read(slice, AppLanguage.ja)['@@x-review'], '待母语审', reason: 'Japanese is not read by a native speaker yet');
    });

    test('$slice: the generated .dart is up to date (scripts/gen-l10n.sh $slice)', () {
      final dart = File('lib/l10n/$slice/${slice}_l10n.dart').readAsStringSync();
      for (final k in messages(read(slice, AppLanguage.en))) {
        expect(RegExp('String (get )?$k\\b').hasMatch(dart), isTrue, reason: '$slice: $k');
      }
    });
  }
}
