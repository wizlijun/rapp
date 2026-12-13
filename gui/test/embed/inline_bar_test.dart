import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/inline_bar.dart';

KeyWay way({
  bool barFocused = false,
  bool remoteIme = false,
  bool cmdCtrl = false,
  bool control = false,
  bool modifier = false,
  String? ch = 'x',
  bool? ascii = false,
  bool repeat = false,
  bool secure = false,
  bool allowed = true,
  ChineseOnPicture choice = ChineseOnPicture.bar,
}) =>
    keyWay(
      barFocused: barFocused,
      remoteIme: remoteIme,
      commandOrControl: cmdCtrl,
      controlKey: control,
      modifierOnly: modifier,
      character: ch,
      localAscii: ascii,
      repeat: repeat,
      secure: secure,
      allowed: allowed,
      choice: choice,
    );

void main() {
  group('keyWay (spec §4.3)', () {
    test('1: the bar with the caret takes every key', () {
      expect(way(barFocused: true), KeyWay.bar);
      expect(way(barFocused: true, cmdCtrl: true), KeyWay.bar);
      expect(way(barFocused: true, control: true, ch: null), KeyWay.bar);
      expect(way(barFocused: true, ascii: true), KeyWay.bar);
    });

    test('2: ⌘ / ⌃ chords go as key codes, Chinese or not', () {
      expect(way(cmdCtrl: true), KeyWay.remote);
      expect(way(cmdCtrl: true, ascii: true), KeyWay.remote);
    });

    test('3: control keys go as key codes', () {
      expect(way(control: true, ch: null), KeyWay.remote);
      expect(way(control: true, ch: '\r'), KeyWay.remote);
    });

    test('4: a modifier alone is the local input method\'s to see', () {
      expect(way(modifier: true, ch: null), KeyWay.modifier);
    });

    test('5: printable with an ASCII source is a key code, as today (G6)', () {
      for (final c in ['y', 'n', 'h', 'j', 'k', 'l', ':', '1']) {
        expect(way(ch: c, ascii: true), KeyWay.remote, reason: c);
      }
      // Unknown source: never the bar.
      expect(way(ascii: null), KeyWay.remote);
    });

    test('6: printable with a non-ASCII source opens the bar', () {
      expect(way(ch: 'x'), KeyWay.openBar);
      expect(way(ch: 'X'), KeyWay.openBar);
      expect(way(ch: ','), KeyWay.openBar);
      expect(way(ch: '2'), KeyWay.openBar);
    });

    test('6: the app set to 打开写作版 opens the panel instead; 上屏就发 falls back to the bar', () {
      expect(way(choice: ChineseOnPicture.panel), KeyWay.openPanel);
      expect(way(choice: ChineseOnPicture.live), KeyWay.openBar);
    });

    test('not opening: a space, a repeat, a password field, not allowed', () {
      expect(way(ch: ' '), KeyWay.remote);
      expect(way(repeat: true), KeyWay.remote);
      expect(way(secure: true), KeyWay.remote);
      expect(way(allowed: false), KeyWay.remote);
      expect(way(ch: null), KeyWay.remote);
    });

    test('用远端输入法 skips rules 1 and 6: every key goes as it is', () {
      expect(way(remoteIme: true), KeyWay.remote);
      expect(way(remoteIme: true, barFocused: true), KeyWay.remote);
      expect(way(remoteIme: true, modifier: true, ch: null), KeyWay.modifier);
    });
  });

  group('opensBar', () {
    test('one printable character', () {
      expect(opensBar('a'), isTrue);
      expect(opensBar('中'), isTrue);
      expect(opensBar('；'), isTrue);
    });
    test('not a space, control, function key or more than one', () {
      expect(opensBar(' '), isFalse);
      expect(opensBar('\t'), isFalse);
      expect(opensBar('\u007f'), isFalse);
      expect(opensBar(''), isFalse); // NSF1FunctionKey
      expect(opensBar('ab'), isFalse);
      expect(opensBar(''), isFalse);
      expect(opensBar(null), isFalse);
    });
  });

  group('barRect (spec §4.1)', () {
    const stage = Size(1000, 600);
    const line = 50.0, height = 80.0, minWidth = 380.0;

    test('a cell: from the cursor to the right edge, first line centred on the row', () {
      final r = barRect(
          anchor: const BarAtCell(Rect.fromLTWH(200, 300, 9, 18), right: 992),
          stage: stage,
          height: height,
          line: line,
          minWidth: minWidth);
      expect(r.left, 200);
      expect(r.width, 792);
      expect(r.top, 309 - 25);
    });

    test('a cursor too far right: the bar moves left, keeping its least width', () {
      final r = barRect(
          anchor: const BarAtCell(Rect.fromLTWH(900, 300, 9, 18), right: 992),
          stage: stage,
          height: height,
          line: line,
          minWidth: minWidth);
      expect(r.width, minWidth);
      expect(r.right, 992);
    });

    test('a cursor on the last row: kept inside the stage, above a keyboard', () {
      final r = barRect(
          anchor: const BarAtCell(Rect.fromLTWH(0, 580, 9, 18), right: 992),
          stage: stage,
          height: height,
          line: line,
          minWidth: minWidth);
      expect(r.bottom, 592);
      final k = barRect(
          anchor: const BarAtCell(Rect.fromLTWH(0, 580, 9, 18), right: 992),
          stage: stage,
          height: height,
          line: line,
          minWidth: minWidth,
          keyboard: 100);
      expect(k.bottom, 492);
      expect(r.left, 8);
    });

    test('a point: centred on it', () {
      final r = barRect(
          anchor: const BarAtPoint(Offset(500, 200)), stage: stage, height: height, line: line, minWidth: minWidth);
      expect(r.center.dx, 500);
      expect(r.width, 520);
      expect(r.top, 175);
    });

    test('at rest: bottom centre', () {
      final r = barRect(anchor: const BarAtRest(), stage: stage, height: height, line: line, minWidth: minWidth);
      expect(r.center.dx, 500);
      expect(r.bottom, 600 - 64);
    });

    test('a narrow stage: never wider than it', () {
      final r = barRect(
          anchor: const BarAtPoint(Offset(100, 100)),
          stage: const Size(300, 400),
          height: height,
          line: line,
          minWidth: minWidth);
      expect(r.width, 284);
      expect(r.left, 8);
    });
  });

  test('barTagOf', () {
    expect(barTagOf(null), '本机');
    expect(barTagOf('com.apple.inputmethod.SCIM.ITABC'), '本机');
    expect(barTagOf('com.bytedance.inputmethod.doubaoime.pinyin'), '豆包');
    expect(barTagOf('com.iflytek.inputmethod.xunfei'), '讯飞');
    expect(barTagOf('com.sogou.inputmethod.sogou.pinyin'), '搜狗');
    expect(barTagOf('im.rime.inputmethod.Squirrel.Hans'), '鼠须管');
  });

  test('chinese choice json', () {
    for (final c in ChineseOnPicture.values) {
      expect(chineseFromJson(chineseToJson(c)), c);
    }
    expect(chineseFromJson('nope'), isNull);
    expect(chineseFromJson(null), isNull);
  });

  group('DictationIntoBar (spec §4.5)', () {
    test('no bar: sent as today', () {
      final d = DictationIntoBar()..started(1, null);
      expect(d.done(1, barUp: false, changes: 0), DictationWay.send);
    });
    test('the bar got the words from the input method: the clipboard copy is dropped', () {
      final d = DictationIntoBar()..started(1, 4);
      expect(d.done(1, barUp: true, changes: 6), DictationWay.drop);
    });
    test('the bar got nothing: the words go into it', () {
      final d = DictationIntoBar()..started(1, 4);
      expect(d.done(1, barUp: true, changes: 4), DictationWay.intoBar);
    });
    test('a bar that came up after the start: into it', () {
      final d = DictationIntoBar()..started(1, null);
      expect(d.done(1, barUp: true, changes: 9), DictationWay.intoBar);
    });
    test('each recording once', () {
      final d = DictationIntoBar()..started(1, 4);
      expect(d.done(1, barUp: true, changes: 6), DictationWay.drop);
      expect(d.done(1, barUp: true, changes: 6), DictationWay.intoBar);
    });
  });
}
