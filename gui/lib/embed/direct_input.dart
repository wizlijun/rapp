// Direct typing: turns the hidden catcher's text edits and key events into strokes for the remote. Pure; sending is
// elsewhere.
import 'package:flutter/services.dart';

sealed class DirectStroke {
  const DirectStroke();
}

/// One printable ASCII char (0x20-0x7E).
final class DirectChar extends DirectStroke {
  const DirectChar(this.ch);
  final String ch;
  @override
  bool operator ==(Object other) => other is DirectChar && other.ch == ch;
  @override
  int get hashCode => Object.hash('char', ch);
  @override
  String toString() => 'DirectChar($ch)';
}

final class DirectBack extends DirectStroke {
  const DirectBack();
  @override
  bool operator ==(Object other) => other is DirectBack;
  @override
  int get hashCode => 'back'.hashCode;
  @override
  String toString() => 'DirectBack()';
}

final class DirectEnter extends DirectStroke {
  const DirectEnter();
  @override
  bool operator ==(Object other) => other is DirectEnter;
  @override
  int get hashCode => 'enter'.hashCode;
  @override
  String toString() => 'DirectEnter()';
}

/// A run of other chars (CJK, emoji, accents): sent as text.
final class DirectText extends DirectStroke {
  const DirectText(this.text);
  final String text;
  @override
  bool operator ==(Object other) => other is DirectText && other.text == text;
  @override
  int get hashCode => Object.hash('text', text);
  @override
  String toString() => 'DirectText($text)';
}

/// A zero-width space the catcher always keeps in front of the caret, so a backspace on an empty field still edits
/// the text and is seen.
const directSentinel = '​';
const directRest = TextEditingValue(text: directSentinel, selection: TextSelection.collapsed(offset: 1));

/// The strokes of one edit of the catcher, which held [directRest] before it. Composing text sends nothing yet.
List<DirectStroke> directStrokesOf(TextEditingValue now) {
  final c = now.composing;
  if (c.isValid && !c.isCollapsed) return const [];
  final out = <DirectStroke>[];
  var text = now.text;
  if (text.startsWith(directSentinel)) {
    text = text.substring(directSentinel.length);
  } else {
    out.add(const DirectBack());
  }
  final run = StringBuffer();
  void flush() {
    if (run.isEmpty) return;
    out.add(DirectText(run.toString()));
    run.clear();
  }

  for (final r in text.runes) {
    if (r == 0x0a) {
      flush();
      out.add(const DirectEnter());
    } else if (r >= 0x20 && r <= 0x7e) {
      flush();
      out.add(DirectChar(String.fromCharCode(r)));
    } else {
      run.writeCharCode(r);
    }
  }
  flush();
  return out;
}

/// Backspace and Enter from a hardware or soft-keyboard key event; the rest arrives as text edits.
DirectStroke? directStrokeOfKey(KeyEvent e) {
  if (e is! KeyDownEvent && e is! KeyRepeatEvent) return null;
  final k = e.logicalKey;
  if (k == LogicalKeyboardKey.backspace) return const DirectBack();
  if (k == LogicalKeyboardKey.enter || k == LogicalKeyboardKey.numpadEnter) return const DirectEnter();
  return null;
}
