import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/term/term_id.dart';

void main() {
  test('cleanTermName mirrors clean_name', () {
    expect(cleanTermName(' a '), 'a');
    expect(cleanTermName(''), isNull);
    expect(cleanTermName('   '), isNull);
    expect(cleanTermName('x' * 64), 'x' * 64);
    expect(cleanTermName('x' * 65), isNull);
    // On one line (name-line): a line break or a control character is a space.
    expect(cleanTermName('a\nb'), 'a b');
    expect(cleanTermName('a\u{7}'), 'a');
    expect(cleanTermName('a\u{7f}b'), 'a b');
    expect(cleanTermName('小三\u{2028}xi 小加'), '小三 xi 小加');
    expect(cleanTermName(' \u{2028}\t '), isNull);
    // Counted in characters (code points), as Rust chars().count().
    expect(cleanTermName('😀' * 64), '😀' * 64);
    expect(cleanTermName('😀' * 65), isNull);
    expect(cleanTermName('终端'), '终端');
  });
}
