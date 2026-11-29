// Direct typing: strokes from the hidden catcher's edits and key events.
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/direct_input.dart';

KeyEvent _ev(bool down, LogicalKeyboardKey k, {bool repeat = false}) {
  const ts = Duration.zero;
  final phys = PhysicalKeyboardKey.keyA;
  if (!down) return KeyUpEvent(physicalKey: phys, logicalKey: k, timeStamp: ts);
  return repeat
      ? KeyRepeatEvent(physicalKey: phys, logicalKey: k, timeStamp: ts)
      : KeyDownEvent(physicalKey: phys, logicalKey: k, timeStamp: ts);
}

void main() {
  const s = directSentinel;
  test('typed letters', () {
    expect(directStrokesOf(const TextEditingValue(text: '${s}ab', selection: TextSelection.collapsed(offset: 3))),
        [const DirectChar('a'), const DirectChar('b')]);
  });
  test('sentinel deleted is one back', () {
    expect(directStrokesOf(const TextEditingValue(text: '', selection: TextSelection.collapsed(offset: 0))), [const DirectBack()]);
  });
  test('newline is enter', () {
    expect(directStrokesOf(const TextEditingValue(text: '$s\n', selection: TextSelection.collapsed(offset: 2))), [const DirectEnter()]);
  });
  test('mixed run', () {
    expect(directStrokesOf(const TextEditingValue(text: '${s}a你好b', selection: TextSelection.collapsed(offset: 5))),
        [const DirectChar('a'), const DirectText('你好'), const DirectChar('b')]);
  });
  test('composing sends nothing, commit sends DirectText', () {
    expect(
        directStrokesOf(const TextEditingValue(
            text: '${s}ni', selection: TextSelection.collapsed(offset: 3), composing: TextRange(start: 1, end: 3))),
        isEmpty);
    expect(directStrokesOf(const TextEditingValue(text: '$s你', selection: TextSelection.collapsed(offset: 2))),
        [const DirectText('你')]);
  });
  test('rest is nothing', () {
    expect(directStrokesOf(directRest), isEmpty);
  });
  test('directStrokeOfKey', () {
    expect(directStrokeOfKey(_ev(true, LogicalKeyboardKey.backspace)), const DirectBack());
    expect(directStrokeOfKey(_ev(true, LogicalKeyboardKey.backspace, repeat: true)), const DirectBack());
    expect(directStrokeOfKey(_ev(true, LogicalKeyboardKey.enter)), const DirectEnter());
    expect(directStrokeOfKey(_ev(true, LogicalKeyboardKey.numpadEnter)), const DirectEnter());
    expect(directStrokeOfKey(_ev(false, LogicalKeyboardKey.backspace)), isNull);
    expect(directStrokeOfKey(_ev(true, LogicalKeyboardKey.keyA)), isNull);
  });
}
