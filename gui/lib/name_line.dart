// One line of a name: a Host's, a device's, a terminal's (spec 2026-12-10-rapp-host-profile-p1-design §4.1). The same
// rule as Rust's `rapp_net::name::one_line` (rust/net/src/name.rs): a line break (\r, \n, U+2028, U+2029), a tab, any
// other control character (Unicode Cc) and any other white space each count as a space; a run of them is one space;
// none at either end. The characters that turn text around (bidi) are dropped. Lengths are each caller's own.
import 'package:flutter/services.dart';

/// Rust's `char::is_control`: Unicode Cc (C0, DEL, C1).
bool isControlRune(int r) => r <= 0x1f || (r >= 0x7f && r <= 0x9f);

/// Unicode White_Space (Rust's `char::is_whitespace`); every one is in the BMP, so a code unit is enough.
bool isWhiteSpaceRune(int c) =>
    (c >= 0x09 && c <= 0x0d) ||
    c == 0x20 ||
    c == 0x85 ||
    c == 0xa0 ||
    c == 0x1680 ||
    (c >= 0x2000 && c <= 0x200a) ||
    c == 0x2028 ||
    c == 0x2029 ||
    c == 0x202f ||
    c == 0x205f ||
    c == 0x3000;

/// What turns the text around it, as `rapp_net::name::is_bidi`.
bool isBidiRune(int r) => r == 0x200e || r == 0x200f || (r >= 0x202a && r <= 0x202e) || (r >= 0x2066 && r <= 0x2069);

/// [s] as one line of a name (the rule above): no line breaks, tabs, control or bidi characters, single spaces, trimmed.
String oneLineName(String s) {
  final out = StringBuffer();
  var space = false;
  for (final r in s.runes) {
    if (isBidiRune(r)) continue;
    if (isWhiteSpaceRune(r) || isControlRune(r)) {
      space = out.isNotEmpty;
    } else {
      if (space) out.write(' ');
      space = false;
      out.writeCharCode(r);
    }
  }
  return out.toString();
}

/// What a one-line name box takes as it is typed or pasted: a line break, a tab or another control character becomes a
/// space, a bidi character is dropped. Runs of spaces and the ends are left to the save ([oneLineName]), so typing a
/// space between two words still works.
class OneLineNameFormatter extends TextInputFormatter {
  const OneLineNameFormatter();

  static bool _space(int c) => isControlRune(c) || c == 0x2028 || c == 0x2029;

  @override
  TextEditingValue formatEditUpdate(TextEditingValue oldValue, TextEditingValue newValue) {
    final t = newValue.text;
    if (!t.codeUnits.any((c) => _space(c) || isBidiRune(c))) return newValue;
    final out = StringBuffer();
    // dropped[i]: the code units dropped before offset i.
    final dropped = List<int>.filled(t.length + 1, 0);
    var gone = 0;
    for (var i = 0; i < t.length; i++) {
      dropped[i] = gone;
      final c = t.codeUnitAt(i);
      if (isBidiRune(c)) {
        gone++;
      } else {
        out.writeCharCode(_space(c) ? 0x20 : c);
      }
    }
    dropped[t.length] = gone;
    int at(int o) => o < 0 || o > t.length ? o : o - dropped[o];
    final s = newValue.selection;
    final k = newValue.composing;
    return TextEditingValue(
      text: out.toString(),
      selection: s.copyWith(baseOffset: at(s.baseOffset), extentOffset: at(s.extentOffset)),
      composing: k.isValid ? TextRange(start: at(k.start), end: at(k.end)) : k,
    );
  }
}
