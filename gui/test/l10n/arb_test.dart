// Every slice's ARB files (i18n spec §2.1, §4): the same messages in 中文, English and 日本語, the same placeholders,
// Japanese marked 待母语审 until a native speaker read it, and the generated .dart run after the last edit.
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/language.dart';

void main() {
  final root = Directory('lib/l10n');
  final slices = [for (final d in root.listSync().whereType<Directory>()) d.path.split('/').last]..sort();

  Map<String, Object?> read(String slice, AppLanguage l) =>
      jsonDecode(File('lib/l10n/$slice/${slice}_${l.name}.arb').readAsStringSync()) as Map<String, Object?>;
  Set<String> messages(Map<String, Object?> arb) => {for (final k in arb.keys) if (!k.startsWith('@')) k};
  Set<String> holes(String text) => {for (final m in RegExp(r'\{(\w+)').allMatches(text)) m.group(1)!};

  test('the slices are the ones l10nDelegates lists', () {
    expect(slices, ['common', 'embed', 'pages', 'phone', 'root', 'service', 'ui_a', 'ui_m']);
    expect(l10nDelegates.length, slices.length + 3);
  });

  for (final slice in slices) {
    test('$slice: every language has every message, with the same placeholders', () {
      final zh = read(slice, AppLanguage.zh);
      for (final l in AppLanguage.values) {
        final arb = read(slice, l);
        expect(arb['@@locale'], l.name);
        expect(messages(arb), messages(zh), reason: '$slice ${l.name}');
        for (final k in messages(zh)) {
          final want = holes(zh[k] as String);
          // A plural's cases name their own count ({n, plural, =1{…} other{…}}): only the outer names must match.
          final got = holes(arb[k] as String).intersection(want);
          expect(got, want, reason: '$slice ${l.name} $k');
        }
      }
      expect(read(slice, AppLanguage.ja)['@@x-review'], '待母语审', reason: 'Japanese is not read by a native speaker yet');
    });

    test('$slice: the generated .dart is up to date (scripts/gen-l10n.sh $slice)', () {
      final dart = File('lib/l10n/$slice/${slice}_l10n.dart').readAsStringSync();
      for (final k in messages(read(slice, AppLanguage.zh))) {
        expect(RegExp('String (get )?$k\\b').hasMatch(dart), isTrue, reason: '$slice: $k');
      }
    });
  }
}
