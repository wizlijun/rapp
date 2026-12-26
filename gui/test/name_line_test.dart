import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/name_line.dart';

void main() {
  test('oneLineName: the same rule as rapp_net::name::one_line', () {
    expect(oneLineName('小三\u{2028}xi 小加'), '小三 xi 小加');
    expect(oneLineName('a\u{2029}b'), 'a b');
    expect(oneLineName('a\r\nb\nc\rd'), 'a b c d');
    expect(oneLineName('a\tb'), 'a b');
    expect(oneLineName('a  \t \u{2028}\u{3000} b'), 'a b');
    expect(oneLineName('  \n 办公室 \u{2029} '), '办公室');
    expect(oneLineName('a\u{7}b\u{1b}c\u{85}d\u{9f}e'), 'a b c d e');
    expect(oneLineName('\u{202e}ev\u{2066}il\u{200f}'), 'evil');
    expect(oneLineName('a\u{200e} \u{202a} b'), 'a b');
    for (final blank in ['', ' ', '\n\r\t', '\u{2028}\u{2029}', '\u{3000}\u{a0}', '\u{202e}']) {
      expect(oneLineName(blank), '', reason: blank.runes.toList().toString());
    }
    // Not white space, not control: kept, as the center keeps it.
    expect(oneLineName(' \u{feff}书房\u{feff} '), '\u{feff}书房\u{feff}');
    expect(oneLineName('😀 书房'), '😀 书房');
    final once = oneLineName('x\u{2028}\u{2028}y\n');
    expect(oneLineName(once), once);
  });

  group('OneLineNameFormatter', () {
    const f = OneLineNameFormatter();
    TextEditingValue typed(String text, [int? at]) =>
        TextEditingValue(text: text, selection: TextSelection.collapsed(offset: at ?? text.length));

    test('a pasted line break is a space, the caret where it was', () {
      final v = f.formatEditUpdate(TextEditingValue.empty, typed('小三\u{2028}xi 小加'));
      expect(v.text, '小三 xi 小加');
      expect(v.selection, const TextSelection.collapsed(offset: 8));
      expect(f.formatEditUpdate(TextEditingValue.empty, typed('a\r\nb\t')).text, 'a  b ', reason: 'runs and ends wait for the save');
    });

    test('a bidi character is dropped, the caret moved back with it', () {
      final v = f.formatEditUpdate(TextEditingValue.empty, typed('ab\u{202e}cd', 5));
      expect(v.text, 'abcd');
      expect(v.selection, const TextSelection.collapsed(offset: 4));
    });

    test('plain text is let through as it is, spaces and composing too', () {
      const v = TextEditingValue(text: 'a  b ', selection: TextSelection.collapsed(offset: 5), composing: TextRange(start: 4, end: 5));
      expect(identical(f.formatEditUpdate(TextEditingValue.empty, v), v), isTrue);
    });
  });
}
