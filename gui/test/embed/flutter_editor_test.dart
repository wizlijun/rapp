import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/composer_editor.dart';
import 'package:rapp/embed/flutter_editor.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/user_input.dart';
import 'package:rapp_rime/rapp_rime.dart';

import '../ui/helpers.dart';
import 'fake_rime_link.dart';

class _Log {
  int enter = 0, escape = 0, paste = 0, changed = 0;
  final focus = <bool>[];

  /// Each onArrow's `up`; [takeArrows] is what it answers.
  final arrows = <bool>[];
  bool takeArrows = true;

  /// Each onLetter's letter; [takeLetters] is what it answers.
  final letters = <String>[];
  bool takeLetters = false;
  EditorHandlers get handlers => EditorHandlers(
        onChanged: () => changed++,
        onEnter: () => enter++,
        onEscape: () => escape++,
        onPaste: () => paste++,
        onFocus: focus.add,
        onLetter: (l) {
          letters.add(l);
          return takeLetters;
        },
        onArrow: (up) {
          arrows.add(up);
          return takeArrows;
        },
      );
}

const _style = EditorStyle(
  text: TextStyle(fontSize: 15, height: 22 / 15),
  color: Colors.white,
  hintColor: Colors.grey,
  cursor: Colors.green,
);

Widget _host(FlutterEditor ed, {Widget Function(Widget)? around}) {
  final v = SizedBox(
    width: 700,
    child: Builder(builder: (c) => ed.view(c, style: _style, hint: '写给 Safari', maxHeight: 200)),
  );
  return wrap(around == null ? v : around(v));
}

void main() {
  late FlutterEditor ed;
  late _Log log;

  setUp(() {
    ed = FlutterEditor();
    log = _Log();
    ed.handlers = log.handlers;
  });
  tearDown(() => ed.dispose());

  group('onLetter', () {
    Future<TextField> open(WidgetTester tester) async {
      await tester.pumpWidget(_host(ed));
      ed.focus();
      await tester.pump();
      return tester.widget<TextField>(find.byType(TextField));
    }

    testWidgets('typed r with onLetter true: text unchanged, onLetter got r', (tester) async {
      final f = await open(tester);
      log.takeLetters = true;
      await tester.enterText(find.byType(TextField), 'r');
      expect(log.letters, ['r']);
      expect(f.controller!.text, '');
    });

    testWidgets('typed r with onLetter false goes in', (tester) async {
      final f = await open(tester);
      await tester.enterText(find.byType(TextField), 'r');
      expect(log.letters, ['r']);
      expect(f.controller!.text, 'r');
    });

    testWidgets('on-screen keyboard typing tells the app lock (no key event comes with it)', (tester) async {
      await open(tester);
      var heard = 0;
      onUserInput = () => heard++;
      addTearDown(() => onUserInput = null);
      tester.testTextInput.updateEditingValue(
          const TextEditingValue(text: '你', selection: TextSelection.collapsed(offset: 1)));
      await tester.pump();
      expect(heard, 1);
    });

    testWidgets('composing r (Chinese keyboard) with onLetter true: no composing range left, text unchanged', (tester) async {
      final f = await open(tester);
      log.takeLetters = true;
      tester.testTextInput.updateEditingValue(const TextEditingValue(
          text: 'r', selection: TextSelection.collapsed(offset: 1), composing: TextRange(start: 0, end: 1)));
      await tester.pump();
      expect(log.letters, ['r']);
      expect(f.controller!.text, '');
      expect(f.controller!.value.composing, TextRange.empty);
    });

    testWidgets('pasted "ab" never calls onLetter; typed "1" never calls onLetter', (tester) async {
      final f = await open(tester);
      log.takeLetters = true;
      await tester.enterText(find.byType(TextField), 'ab');
      await tester.enterText(find.byType(TextField), 'ab1');
      expect(log.letters, isEmpty);
      expect(f.controller!.text, 'ab1');
    });
  });

  group('onLetter, hardware keys', () {
    Future<TextField> open(WidgetTester tester) async {
      await tester.pumpWidget(_host(ed));
      ed.focus();
      await tester.pump();
      return tester.widget<TextField>(find.byType(TextField));
    }

    testWidgets('plain r is caught: onLetter r, the key is handled, text unchanged', (tester) async {
      final f = await open(tester);
      log.takeLetters = true;
      expect(await simulateKeyDownEvent(LogicalKeyboardKey.keyR), isTrue);
      await simulateKeyUpEvent(LogicalKeyboardKey.keyR);
      expect(log.letters, ['r']);
      expect(f.controller!.text, '');
    });

    testWidgets('Shift+r is caught as R', (tester) async {
      await open(tester);
      log.takeLetters = true;
      await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyR);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
      expect(log.letters, ['R']);
    });

    testWidgets('Ctrl+r held is not caught', (tester) async {
      await open(tester);
      log.takeLetters = true;
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyR);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      expect(log.letters, isEmpty);
    });

    testWidgets('a letter while composing is not caught', (tester) async {
      await open(tester);
      log.takeLetters = true;
      tester.testTextInput.updateEditingValue(const TextEditingValue(
          text: 'ni', selection: TextSelection.collapsed(offset: 2), composing: TextRange(start: 0, end: 2)));
      await tester.pump();
      log.letters.clear();
      await tester.sendKeyEvent(LogicalKeyboardKey.keyR);
      expect(log.letters, isEmpty);
    });
  });

  testWidgets('native handoff prevents the old editor from regaining input', (tester) async {
    await tester.pumpWidget(_host(ed));
    ed.setText('retained draft');
    ed.focus();
    await tester.pump();
    ed.setHandoff(true);
    await tester.pump();
    ed.focus();
    await tester.tap(find.byType(TextField));
    await tester.pump();
    expect(tester.widget<TextField>(find.byType(TextField)).focusNode!.hasFocus, false);
    expect(await ed.read(), 'retained draft');
    ed.setHandoff(false);
    ed.focus();
    await tester.pump();
    expect(tester.widget<TextField>(find.byType(TextField)).focusNode!.hasFocus, true);
  });

  testWidgets('handoff snapshot includes an insertion queued behind IME composition', (tester) async {
    await tester.pumpWidget(_host(ed));
    ed.focus();
    await tester.pump();
    tester.testTextInput.updateEditingValue(const TextEditingValue(
        text: 'ni', selection: TextSelection.collapsed(offset: 2), composing: TextRange(start: 0, end: 2)));
    ed.insert(' pasted');
    ed.setHandoff(true);
    final snapshot = ed.read();
    await tester.pump();
    expect(await snapshot, 'ni pasted');
  });

  testWidgets('Enter reports, Shift+Enter is a newline, both stay with the IME while composing', (tester) async {
    await tester.pumpWidget(_host(ed));
    ed.focus();
    await tester.pump();

    tester.testTextInput.updateEditingValue(const TextEditingValue(
        text: 'ni', selection: TextSelection.collapsed(offset: 2), composing: TextRange(start: 0, end: 2)));
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    expect(log.enter, 0);
    expect(log.escape, 0);

    tester.testTextInput.updateEditingValue(const TextEditingValue(text: 'a', selection: TextSelection.collapsed(offset: 1)));
    await tester.pump();
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await tester.pump();
    expect(await ed.read(), 'a\n');
    expect(log.enter, 0);

    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(log.enter, 1);
  });

  testWidgets('Ctrl+Enter is neither a send nor a newline', (tester) async {
    var shortcut = 0;
    await tester.pumpWidget(_host(ed, around: (v) => CallbackShortcuts(
          bindings: {
            const SingleActivator(LogicalKeyboardKey.enter, control: true): () => shortcut++,
            const SingleActivator(LogicalKeyboardKey.numpadEnter, control: true): () => shortcut++,
          },
          child: v,
        )));
    ed.focus();
    await tester.pump();
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: 'a', selection: TextSelection.collapsed(offset: 1)));
    await tester.pump();
    for (final k in [LogicalKeyboardKey.enter, LogicalKeyboardKey.numpadEnter]) {
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(k);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    }
    await tester.pump();
    expect(log.enter, 0);
    expect(await ed.read(), 'a');
    expect(shortcut, 2); // the event was not the editor's: it reached the shortcut above
  });

  testWidgets('Esc reports and never reaches a CallbackShortcuts Esc above', (tester) async {
    var outer = 0;
    await tester.pumpWidget(_host(ed,
        around: (v) => CallbackShortcuts(
            bindings: {const SingleActivator(LogicalKeyboardKey.escape): () => outer++}, child: v)));
    ed.focus();
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    expect(log.escape, 1);
    expect(outer, 0);
  });

  for (final (platform, cmd) in [
    (TargetPlatform.macOS, LogicalKeyboardKey.metaLeft),
    (TargetPlatform.iOS, LogicalKeyboardKey.metaLeft),
    (TargetPlatform.linux, LogicalKeyboardKey.controlLeft),
  ]) {
    Future<void> undo(WidgetTester tester) async {
      addTearDown(() => lastHardwareKey = null); // the keys below say a hardware keyboard is there
      await tester.sendKeyDownEvent(cmd);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyZ);
      await tester.sendKeyUpEvent(cmd);
      await tester.pump();
    }

    testWidgets('${platform.name}: one undo after replaceAll gives back what was there', (tester) async {
      await tester.pumpWidget(_host(ed));
      ed.focus();
      await tester.pump();
      ed.setText('嗯那个原话');
      await tester.pump();
      ed.replaceAll('原话。');
      await tester.pump();
      expect(await ed.read(), '原话。');
      await undo(tester);
      expect(await ed.read(), '嗯那个原话');
      expect(tester.widget<TextField>(find.byKey(const Key('composer-field'))).controller!.selection,
          const TextSelection.collapsed(offset: 5));
    }, variant: TargetPlatformVariant.only(platform));

    testWidgets('${platform.name}: typing after replaceAll leaves undo to the field', (tester) async {
      await tester.pumpWidget(_host(ed));
      ed.focus();
      await tester.pump();
      ed.setText('嗯那个原话');
      ed.replaceAll('原话。');
      ed.insert('好');
      await tester.pump();
      await undo(tester);
      expect(await ed.read(), isNot('嗯那个原话'));
    }, variant: TargetPlatformVariant.only(platform));
  }

  testWidgets('removeMark takes one chip out; the caret and a selection keep their place', (tester) async {
    await tester.pumpWidget(_host(ed));
    final c = tester.widget<TextField>(find.byKey(const Key('composer-field'))).controller!;
    final mark = blockMarks[0], m = String.fromCharCode(mark);
    ed.chips({mark: 'a'});
    for (final (sel, want) in [
      (const TextSelection.collapsed(offset: 1), const TextSelection.collapsed(offset: 1)),
      (const TextSelection.collapsed(offset: 2), const TextSelection.collapsed(offset: 2)),
      (const TextSelection.collapsed(offset: 4), const TextSelection.collapsed(offset: 3)),
      (const TextSelection(baseOffset: 4, extentOffset: 1), const TextSelection(baseOffset: 3, extentOffset: 1)),
    ]) {
      ed.setText('一二$m三四');
      ed.selection = sel;
      final changed = log.changed;
      ed.removeMark(mark);
      expect(await ed.read(), '一二三四');
      expect(c.selection, want);
      expect(log.changed, changed + 1);
    }
    final changed = log.changed;
    ed.removeMark(mark); // not there
    expect(log.changed, changed);
  });

  testWidgets('removeMark while composing: after the commit, and the committed text stays', (tester) async {
    await tester.pumpWidget(_host(ed));
    final mark = blockMarks[0], m = String.fromCharCode(mark);
    ed.chips({mark: 'a'});
    ed.setText('$m看');
    ed.focus();
    await tester.pump();
    tester.testTextInput.updateEditingValue(TextEditingValue(
        text: '$m看ni', selection: const TextSelection.collapsed(offset: 4), composing: const TextRange(start: 2, end: 4)));
    ed.removeMark(mark);
    expect(ed.text, '$m看ni');
    tester.testTextInput
        .updateEditingValue(TextEditingValue(text: '$m看你', selection: const TextSelection.collapsed(offset: 3)));
    expect(ed.text, '看你');
    expect(ed.selection, const TextSelection.collapsed(offset: 2));
  });

  testWidgets('read while composing: the text with the edits that wait, as the commit will leave it', (tester) async {
    await tester.pumpWidget(_host(ed));
    ed.focus();
    await tester.pump();
    ed.setText('甲乙');
    const composing = TextEditingValue(
        text: '甲ni乙', selection: TextSelection.collapsed(offset: 2), composing: TextRange(start: 1, end: 3));
    tester.testTextInput.updateEditingValue(composing);
    ed.insert('一');
    expect(await ed.read(), '甲ni一乙', reason: 'behind the composition');
    ed.insert('二');
    ed.removeMark('一'.codeUnitAt(0));
    expect(await ed.read(), '甲ni二乙');
    expect(ed.text, '甲ni乙');
    tester.testTextInput
        .updateEditingValue(const TextEditingValue(text: '甲你乙', selection: TextSelection.collapsed(offset: 2)));
    expect(ed.text, '甲你二乙');
    tester.testTextInput.updateEditingValue(composing);
    ed.setText('换');
    ed.insert('了');
    expect(await ed.read(), '换了');
  });

  testWidgets('Android: a send while composing puts what waits where a read had it', (tester) async {
    final android = FlutterEditor(takeComposing: true)..handlers = log.handlers;
    addTearDown(android.dispose);
    await tester.pumpWidget(_host(android));
    android.focus();
    await tester.pump();
    tester.testTextInput.updateEditingValue(const TextEditingValue(
        text: '甲ni乙', selection: TextSelection.collapsed(offset: 3), composing: TextRange(start: 1, end: 3)));
    android.insert('一');
    final seen = await android.read();
    expect(seen, '甲ni一乙');
    expect(await android.take(), seen);
  });

  testWidgets('disposed while composing: a take that waits gets the edits that waited', (tester) async {
    final gone = FlutterEditor(takeComposing: false)..handlers = log.handlers;
    await tester.pumpWidget(_host(gone));
    gone.focus();
    await tester.pump();
    tester.testTextInput.updateEditingValue(const TextEditingValue(
        text: 'ni', selection: TextSelection.collapsed(offset: 2), composing: TextRange(start: 0, end: 2)));
    gone.insert('一');
    final taken = gone.take();
    await tester.pumpWidget(const SizedBox());
    gone.dispose();
    expect(await taken, 'ni一');
  });

  testWidgets('⌘V reports a paste and inserts nothing itself', (tester) async {
    await tester.pumpWidget(_host(ed));
    ed.focus();
    await tester.pump();
    await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyV);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
    await tester.pump();
    expect(log.paste, 1);
    expect(await ed.read(), '');
  }, skip: !Platform.isMacOS, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  for (final shiftInsert in [false, true]) {
    testWidgets('Linux ${shiftInsert ? 'Shift+Insert' : 'Ctrl+V'} uses the application paste pipeline', (tester) async {
      await tester.pumpWidget(_host(ed));
      ed.setText('draft');
      ed.focus();
      await tester.pump();
      final modifier = shiftInsert ? LogicalKeyboardKey.shiftLeft : LogicalKeyboardKey.controlLeft;
      await tester.sendKeyDownEvent(modifier);
      await tester.sendKeyEvent(shiftInsert ? LogicalKeyboardKey.insert : LogicalKeyboardKey.keyV);
      await tester.sendKeyUpEvent(modifier);
      await tester.pump();
      expect(log.paste, 1);
      expect(await ed.read(), 'draft'); // attachments/text are inserted by ComposerPanel, once
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));
  }

  testWidgets('Linux context menu offers application paste even without clipboard text', (tester) async {
    await tester.pumpWidget(_host(ed));
    ed.focus();
    await tester.pump();
    await tester.tap(find.byType(TextField), buttons: kSecondaryMouseButton, kind: PointerDeviceKind.mouse);
    await tester.pumpAndSettle();
    expect(find.text('Paste'), findsOneWidget);
    await tester.tap(find.text('Paste'));
    await tester.pump();
    expect(log.paste, 1);
    expect(await ed.read(), '');
    expect(find.text('Paste'), findsNothing);
  }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

  testWidgets('a tap while composing cannot move the caret', (tester) async {
    await tester.pumpWidget(_host(ed));
    await tester.tap(find.byType(TextField));
    await tester.pump();
    final field = tester.widget<TextField>(find.byType(TextField));
    final c = field.controller!;
    final start = tester.getTopLeft(find.byType(EditableText)) + const Offset(1, 5);

    tester.testTextInput.updateEditingValue(const TextEditingValue(
        text: 'bu dui', selection: TextSelection.collapsed(offset: 6), composing: TextRange(start: 0, end: 6)));
    await tester.pump();

    await tester.tapAt(start);
    await tester.pump(const Duration(milliseconds: 500));
    expect(c.value.selection, const TextSelection.collapsed(offset: 6));
    expect(c.value.composing, const TextRange(start: 0, end: 6));
    expect(c.value.text, 'bu dui');

    tester.testTextInput.updateEditingValue(const TextEditingValue(text: '不对', selection: TextSelection.collapsed(offset: 2)));
    await tester.pump();
    await tester.tapAt(start);
    await tester.pump(const Duration(milliseconds: 500));
    expect(c.value.selection, const TextSelection.collapsed(offset: 0));
  });

  testWidgets('insert while composing waits for the commit', (tester) async {
    await tester.pumpWidget(_host(ed));
    ed.focus();
    await tester.pump();
    tester.testTextInput.updateEditingValue(const TextEditingValue(
        text: 'ni', selection: TextSelection.collapsed(offset: 2), composing: TextRange(start: 0, end: 2)));
    await tester.pump();
    ed.insert('X');
    await tester.pump();
    expect(ed.text, 'ni');
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: '你', selection: TextSelection.collapsed(offset: 1)));
    await tester.pump();
    expect(await ed.read(), '你X');
  });

  testWidgets('a labelled mark shows as a chip in the text, at its place; read gives the mark back',
      (tester) async {
    await tester.pumpWidget(_host(ed));
    ed.focus();
    await tester.pump();
    ed.chips({0xFDD0: '[图片 #1]'});
    ed.setText('ab');
    tester.testTextInput.updateEditingValue(
        const TextEditingValue(text: 'ab', selection: TextSelection.collapsed(offset: 1)));
    await tester.pump();
    ed.insert('﷐');
    await tester.pump();
    expect(await ed.read(), 'a﷐b');
    final chip = tester.getRect(find.text('[图片 #1]'));
    final field = tester.getRect(find.byKey(const Key('composer-field')));
    expect(field.contains(chip.center), isTrue);
    // A mark without a label is just text: no chip.
    ed.chips({});
    await tester.pump();
    expect(find.text('[图片 #1]'), findsNothing);
    expect(await ed.read(), 'a﷐b');
  });

  testWidgets('a chip next to composing text keeps the input method\'s underline span', (tester) async {
    await tester.pumpWidget(_host(ed));
    ed.focus();
    await tester.pump();
    ed.chips({0xFDD0: '[c]'});
    ed.setText('﷐');
    await tester.pump();
    tester.testTextInput.updateEditingValue(const TextEditingValue(
        text: '﷐ni', selection: TextSelection.collapsed(offset: 3), composing: TextRange(start: 1, end: 3)));
    await tester.pump();
    expect(find.text('[c]'), findsOneWidget);
    final editable = tester.widget<EditableText>(find.byType(EditableText));
    final span = editable.controller.buildTextSpan(
        context: tester.element(find.byType(EditableText)), style: const TextStyle(), withComposing: true);
    final kids = span.children!;
    expect(kids.first, isA<WidgetSpan>());
    expect((kids[1] as TextSpan).text, 'ni');
    expect((kids[1] as TextSpan).style!.decoration, TextDecoration.underline);
  });

  Future<void> composeNi(WidgetTester tester) async {
    await tester.pumpWidget(_host(ed));
    ed.focus();
    await tester.pump();
    tester.testTextInput.updateEditingValue(const TextEditingValue(
        text: 'ni', selection: TextSelection.collapsed(offset: 2), composing: TextRange(start: 0, end: 2)));
    await tester.pump();
  }

  Future<void> commit(WidgetTester tester) async {
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: '你', selection: TextSelection.collapsed(offset: 1)));
    await tester.pump();
  }

  // A desktop or iOS composition (pinyin) ends with the pick: the send waits for it. Tests run as Android by
  // default, where the send takes the composition as typed (below), so these pin the waiting editor.
  testWidgets('take while composing waits for the commit', (tester) async {
    ed.dispose();
    ed = FlutterEditor(takeComposing: false)..handlers = log.handlers;
    await composeNi(tester);
    String? got;
    ed.take().then((s) => got = s);
    await tester.pump();
    expect(await ed.read(), 'ni');
    expect(got, isNull);
    await commit(tester);
    await tester.pump();
    expect(got, '你');
    expect(await ed.read(), '');
  });

  testWidgets('take after a pending insert takes both', (tester) async {
    ed.dispose();
    ed = FlutterEditor(takeComposing: false)..handlers = log.handlers;
    await composeNi(tester);
    ed.insert('X');
    String? got;
    ed.take().then((s) => got = s);
    await commit(tester);
    await tester.pump();
    expect(got, '你X');
    expect(await ed.read(), '');
  });

  testWidgets('dispose completes a pending take', (tester) async {
    ed.dispose();
    ed = FlutterEditor(takeComposing: false)..handlers = log.handlers;
    await composeNi(tester);
    String? got;
    ed.take().then((s) => got = s);
    await tester.pumpWidget(const SizedBox());
    ed.dispose();
    await tester.pump();
    expect(got, 'ni');
  });

  // Android keyboards (Gboard) keep the word being typed composing, underlined for suggestions, until a space or
  // a pick; that composition never ends on its own. 发送 waiting for it hung until a space was typed.
  testWidgets('Android: take while a word is composing takes it as typed, at once', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    try {
      ed.dispose();
      ed = FlutterEditor()..handlers = log.handlers; // built as on Android
      await tester.pumpWidget(_host(ed));
      ed.focus();
      await tester.pump();
      tester.testTextInput.updateEditingValue(const TextEditingValue(
          text: 't6 hi', selection: TextSelection.collapsed(offset: 5), composing: TextRange(start: 3, end: 5)));
      await tester.pump();
      String? got;
      ed.take().then((s) => got = s);
      await tester.pump();
      expect(got, 't6 hi');
      expect(await ed.read(), '');
      final c = tester.widget<TextField>(find.byKey(const Key('composer-field'))).controller!;
      expect(c.value.composing, TextRange.empty);
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  });

  // 同文输入法 (Trime) writes its pinyin into the box with a caret mark, U+2038 ‸ ("ni hao‸"). Taken as typed,
  // the mark went out to the terminal. The send drops it from the composition, and only there.
  testWidgets('Android: a composition taken as typed loses the input method\'s caret mark', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    try {
      ed.dispose();
      ed = FlutterEditor()..handlers = log.handlers;
      await tester.pumpWidget(_host(ed));
      ed.focus();
      await tester.pump();
      tester.testTextInput.updateEditingValue(const TextEditingValue(
          text: 'a‸ ni‸ hao‸', selection: TextSelection.collapsed(offset: 11), composing: TextRange(start: 3, end: 11)));
      await tester.pump();
      String? got;
      ed.take().then((s) => got = s);
      await tester.pump();
      expect(got, 'a‸ ni hao');
      expect(await ed.read(), '');
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  });

  // 常用语 taps and attachment marks insert while Gboard is composing: the insert waits in line. A send takes
  // the composition and everything queued behind it, in order, and leaves the box empty.
  testWidgets('Android: take after a pending insert takes both', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    try {
      ed.dispose();
      ed = FlutterEditor()..handlers = log.handlers; // built as on Android
      await composeNi(tester);
      ed.insert('X');
      String? got;
      ed.take().then((s) => got = s);
      await tester.pump();
      expect(got, 'niX');
      expect(await ed.read(), '');
      expect(ed.isEmpty, isTrue);
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  });

  testWidgets('one line is 48 high; many lines stop at maxHeight and scroll', (tester) async {
    await tester.pumpWidget(_host(ed));
    expect(tester.getSize(find.byKey(const Key('composer-field'))).height, 48);
    ed.setText(List.generate(40, (i) => 'line $i').join('\n'));
    await tester.pump();
    expect(tester.getSize(find.byKey(const Key('composer-field'))).height, 200);
  });

  testWidgets('the hint shows while empty; no text glow under MATRIX', (tester) async {
    await tester.pumpWidget(_host(ed));
    expect(find.text('写给 Safari'), findsOneWidget);
    final f = tester.widget<TextField>(find.byKey(const Key('composer-field')));
    expect(f.style!.shadows, isEmpty);
  });

  testWidgets('focus and changes are reported', (tester) async {
    await tester.pumpWidget(_host(ed));
    ed.focus();
    await tester.pump();
    expect(log.focus, [true]);
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: 'a', selection: TextSelection.collapsed(offset: 1)));
    await tester.pump();
    expect(log.changed, 1);
    expect(await ed.take(), 'a');
    expect(await ed.read(), '');
  });

  testWidgets('FlutterEditor reports up only on the first line and never while composing', (tester) async {
    await tester.pumpWidget(_host(ed));
    ed.focus();
    await tester.pump();
    TextEditingValue at(String text, int caret) =>
        TextEditingValue(text: text, selection: TextSelection.collapsed(offset: caret));
    int caret() =>
        tester.widget<TextField>(find.byKey(const Key('composer-field'))).controller!.selection.baseOffset;

    // Empty: one line, both the first and the last.
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    expect(log.arrows, [true, false]);

    // Caret on the second of two lines: up moves the caret, down is reported.
    log.arrows.clear();
    log.takeArrows = false;
    tester.testTextInput.updateEditingValue(at('one\ntwo', 6));
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    expect(log.arrows, [false]);
    expect(caret(), 7); // not taken: the field moves the caret to the end itself
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await tester.pump();
    expect(log.arrows, [false]); // not on the first line: not reported
    expect(caret(), lessThan(4)); // the caret went up a line

    // On the first line now: reported; answered false, the field moves the caret itself.
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await tester.pump();
    expect(log.arrows, [false, true]);
    expect(caret(), 0);

    // Taken: the caret stays.
    log.arrows.clear();
    log.takeArrows = true;
    tester.testTextInput.updateEditingValue(at('one\ntwo', 2));
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await tester.pump();
    expect(log.arrows, [true]);
    expect(caret(), 2);
    // Down from the first of two lines: not the last line, not reported.
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    expect(log.arrows, [true]);

    // Shift+arrow selects: never reported.
    log.arrows.clear();
    tester.testTextInput.updateEditingValue(at('one', 3));
    await tester.pump();
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    expect(log.arrows, isEmpty);

    // Composing: the arrows are the input method's.
    tester.testTextInput.updateEditingValue(const TextEditingValue(
        text: 'ni', selection: TextSelection.collapsed(offset: 2), composing: TextRange(start: 0, end: 2)));
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    expect(log.arrows, isEmpty);
  });

  testWidgets('isEmpty follows the text', (tester) async {
    await tester.pumpWidget(_host(ed));
    expect(ed.isEmpty, isTrue);
    ed.setText('a');
    expect(ed.isEmpty, isFalse);
    expect(await ed.take(), 'a');
    expect(ed.isEmpty, isTrue);
  });

  group('soft keyboard Return (iPad P1 task 9)', () {
    TextInputAction? action(WidgetTester tester) =>
        tester.widget<TextField>(find.byKey(const Key('composer-field'))).textInputAction;

    tearDown(() => lastHardwareKey = null);

    testWidgets('iOS with no hardware key: Return is a newline', (tester) async {
      debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
      lastHardwareKey = null; // earlier tests may have left a key stamp
      try {
        expect(hardwareKeyboard(), isFalse);
        await tester.pumpWidget(_host(ed));
        expect(action(tester), TextInputAction.newline);
      } finally {
        debugDefaultTargetPlatformOverride = null;
      }
    });

    // A floating input method on an Android tablet covers 发送, and some (微信输入法) commit their Return as a newline:
    // the text could never leave. On Android the input method's Return is 发送, for every input method.
    testWidgets('Android with no hardware key: the input method Return sends', (tester) async {
      debugDefaultTargetPlatformOverride = TargetPlatform.android;
      lastHardwareKey = null;
      try {
        await tester.pumpWidget(_host(ed));
        expect(action(tester), TextInputAction.send);
        ed.focus();
        await tester.pump();
        expect(tester.testTextInput.setClientArgs?['inputType']?['name'], 'TextInputType.text',
            reason: 'a multi-line field makes many input methods show 换行 instead of the action');
        tester.testTextInput.updateEditingValue(
            const TextEditingValue(text: '你好', selection: TextSelection.collapsed(offset: 2)));
        await tester.pump();
        await tester.testTextInput.receiveAction(TextInputAction.send);
        await tester.pump();
        expect(log.enter, 1);
        expect(ed.text, '你好', reason: 'no newline went in');
        expect(tester.testTextInput.isVisible, isTrue, reason: 'the keyboard stays up for the next line');
      } finally {
        debugDefaultTargetPlatformOverride = null;
      }
    });

    // 微信输入法 and 豆包 keep unpicked pinyin in their own bar: the box stays empty, and their 发送 used to go out as
    // a bare Return (blank lines in the terminal). An empty box's 发送 does nothing; the key bar's ⏎ still sends one.
    testWidgets('Android: the input method 发送 on an empty box sends nothing', (tester) async {
      debugDefaultTargetPlatformOverride = TargetPlatform.android;
      lastHardwareKey = null;
      try {
        await tester.pumpWidget(_host(ed));
        ed.focus();
        await tester.pump();
        await tester.testTextInput.receiveAction(TextInputAction.send);
        await tester.pump();
        expect(log.enter, 0);
        tester.testTextInput.updateEditingValue(
            const TextEditingValue(text: 'a', selection: TextSelection.collapsed(offset: 1)));
        await tester.pump();
        await tester.testTextInput.receiveAction(TextInputAction.send);
        await tester.pump();
        expect(log.enter, 1);
      } finally {
        debugDefaultTargetPlatformOverride = null;
      }
    });

    testWidgets('iOS with a hardware key in the last 10 s: the desktop rules', (tester) async {
      debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
      try {
        lastHardwareKey = DateTime.now();
        expect(hardwareKeyboard(), isTrue);
        await tester.pumpWidget(_host(ed));
        expect(action(tester), isNull);
        expect(hardwareKeyboard(now: DateTime.now().add(const Duration(seconds: 11))), isFalse);
      } finally {
        debugDefaultTargetPlatformOverride = null;
      }
    });

    testWidgets('iOS: a hardware key event marks the keyboard as there', (tester) async {
      debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
      try {
        await tester.pumpWidget(_host(ed));
        expect(hardwareKeyboard(), isFalse);
        await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
        expect(hardwareKeyboard(), isTrue, reason: 'a key is down');
        await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
        expect(lastHardwareKey, isNotNull);
        expect(hardwareKeyboard(), isTrue, reason: 'pressed just now');
      } finally {
        debugDefaultTargetPlatformOverride = null;
      }
    });

    testWidgets('the desktop always has a keyboard: no newline action, Return still sends', (tester) async {
      for (final p in [TargetPlatform.macOS, TargetPlatform.linux, TargetPlatform.windows]) {
        debugDefaultTargetPlatformOverride = p;
        try {
          expect(hardwareKeyboard(), isTrue, reason: '$p');
          await tester.pumpWidget(_host(ed));
          expect(action(tester), isNull, reason: '$p');
        } finally {
          debugDefaultTargetPlatformOverride = null;
        }
      }
      ed.focus();
      await tester.pump();
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      expect(log.enter, 1);
    });
  });

  group('rime', () {
    late FakeRimeLink fake;

    setUp(() {
      ed.dispose();
      fake = FakeRimeLink(delayed: true);
      ed = FlutterEditor(rime: fake);
      ed.handlers = log.handlers;
    });

    void rimeTest(String name, Future<void> Function(WidgetTester) body) => testWidgets(name, (tester) async {
          debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
          try {
            await body(tester);
          } finally {
            debugDefaultTargetPlatformOverride = null;
          }
        });

    // What the field draws: its text plus the composition.
    InlineSpan drawn(WidgetTester tester) => tester.allRenderObjects.whereType<RenderEditable>().single.text!;
    List<String> underlined(InlineSpan span) {
      final out = <String>[];
      span.visitChildren((s) {
        if (s is TextSpan && s.text != null && s.style?.decoration == TextDecoration.underline) out.add(s.text!);
        return true;
      });
      return out;
    }

    Future<void> focused(WidgetTester tester) async {
      await tester.pumpWidget(_host(ed));
      ed.focus();
      await tester.pump();
    }

    rimeTest('attaches on construction, active with focus, detaches on dispose', (tester) async {
      expect(fake.calls.first, 'attach');
      expect(fake.owner, same(ed));
      await focused(tester);
      expect(fake.calls.last, 'setActive(true)');
      final other = FlutterEditor(rime: FakeRimeLink());
      other.dispose();
      ed.dispose();
      expect(fake.calls.last, 'detach');
      expect(fake.owner, isNull);
    });

    rimeTest('a declined single letter with no preedit calls onLetter; true drops it, false inserts it', (tester) async {
      await focused(tester);
      log.takeLetters = true;
      fake.push(const RimeUpdate(commit: 'r'));
      await tester.pump();
      expect(log.letters, ['r']);
      expect(tester.widget<TextField>(find.byType(TextField)).controller!.text, '');
      log.takeLetters = false;
      fake.push(const RimeUpdate(commit: 'r'));
      await tester.pump();
      expect(log.letters, ['r', 'r']);
      expect(tester.widget<TextField>(find.byType(TextField)).controller!.text, 'r');
    });

    rimeTest('a commit that follows a preedit does not call onLetter', (tester) async {
      await focused(tester);
      log.takeLetters = true;
      fake.push(const RimeUpdate(preedit: 'r', input: 'r'));
      await tester.pump();
      fake.push(const RimeUpdate(commit: 'r'));
      await tester.pump();
      expect(log.letters, isEmpty);
      expect(tester.widget<TextField>(find.byType(TextField)).controller!.text, 'r');
    });

    rimeTest('rime preedit shows inline, underlined, not in the text', (tester) async {
      await focused(tester);
      fake.push(const RimeUpdate(preedit: 'ni hao', input: 'nihao'));
      await tester.pump();
      expect(find.text('ni hao'), findsNothing);
      expect(find.text('写给 Safari'), findsNothing, reason: 'the hint does not cover the composition');
      expect(await ed.read(), '');
      expect(drawn(tester).toPlainText(), 'ni hao');
      expect(underlined(drawn(tester)), ['ni hao']);
    });

    rimeTest('rime preedit sits at the caret, next to a chip', (tester) async {
      await focused(tester);
      ed.chips({0xFDD0: '[c]'});
      tester.testTextInput.updateEditingValue(
          const TextEditingValue(text: '﷐b', selection: TextSelection.collapsed(offset: 1)));
      await tester.pump();
      fake.push(const RimeUpdate(preedit: 'ni', input: 'ni'));
      await tester.pump();
      expect(find.text('[c]'), findsOneWidget);
      final kids = (drawn(tester) as TextSpan).children!;
      expect(kids.first, isA<WidgetSpan>());
      expect((kids[1] as TextSpan).text, 'ni');
      expect((kids[2] as TextSpan).text, 'b');
      expect(underlined(drawn(tester)), ['ni']);
      expect(await ed.read(), '﷐b');
    });

    rimeTest('rime commit lands at the caret', (tester) async {
      await focused(tester);
      tester.testTextInput.updateEditingValue(
          const TextEditingValue(text: 'ab', selection: TextSelection.collapsed(offset: 1)));
      await tester.pump();
      fake.push(const RimeUpdate(commit: '你好'));
      await tester.pump();
      expect(await ed.read(), 'a你好b');
      // A commit and the next composition in one update: the composition follows the commit.
      fake.push(const RimeUpdate(commit: '我', preedit: 'ni', input: 'ni'));
      await tester.pump();
      expect(await ed.read(), 'a你好我b');
      expect(drawn(tester).toPlainText(), 'a你好我nib');
    });

    Future<void> withText(WidgetTester tester, String text, {TextSelection? selection}) async {
      tester.testTextInput.updateEditingValue(
          TextEditingValue(text: text, selection: selection ?? TextSelection.collapsed(offset: text.length)));
      await tester.pump();
    }

    rimeTest('a replayed ⌫ after a commit deletes the commit', (tester) async {
      await focused(tester);
      await withText(tester, 'abc');
      fake.push(const RimeUpdate(commit: '你'));
      fake.push(const RimeUpdate(delete: 1));
      await tester.pump();
      expect(await ed.read(), 'abc');
    });

    rimeTest('a replayed ⌫ after declined letters deletes the last one', (tester) async {
      await focused(tester);
      await withText(tester, 'x');
      fake.push(const RimeUpdate(commit: 'h'));
      fake.push(const RimeUpdate(commit: 'i'));
      fake.push(const RimeUpdate(delete: 1));
      await tester.pump();
      expect(await ed.read(), 'xh');
    });

    rimeTest('a replayed ⌫ at the start does nothing', (tester) async {
      await focused(tester);
      await withText(tester, 'ab', selection: const TextSelection.collapsed(offset: 0));
      fake.push(const RimeUpdate(delete: 1));
      await tester.pump();
      expect(await ed.read(), 'ab');
    });

    rimeTest('a replayed ⌫ with a selection deletes the selection only', (tester) async {
      await focused(tester);
      await withText(tester, 'abcd', selection: const TextSelection(baseOffset: 1, extentOffset: 3));
      fake.push(const RimeUpdate(delete: 1));
      await tester.pump();
      expect(await ed.read(), 'ad');
    });

    rimeTest('a replayed ⌫ removes a whole grapheme', (tester) async {
      await focused(tester);
      await withText(tester, 'a👍🏽');
      fake.push(const RimeUpdate(delete: 1));
      await tester.pump();
      expect(await ed.read(), 'a');
    });

    rimeTest('insert while composing commits the raw input first', (tester) async {
      await focused(tester);
      fake.push(const RimeUpdate(preedit: 'ni hao', input: 'nihao'));
      ed.insert('[语音]');
      ed.insert('!');
      expect(ed.text, '', reason: 'the commit is still on its way');
      await tester.pump();
      expect(fake.calls.where((c) => c == 'flush'), hasLength(1), reason: 'one flush in flight at a time');
      expect(await ed.read(), 'nihao[语音]!');
      expect(drawn(tester).toPlainText(), 'nihao[语音]!');
    });

    rimeTest('setText while composing commits first, then replaces', (tester) async {
      await focused(tester);
      fake.push(const RimeUpdate(preedit: 'ni', input: 'ni'));
      ed.setText('x');
      await tester.pump();
      expect(fake.calls, contains('flush'));
      expect(await ed.read(), 'x');
    });

    rimeTest('take while composing returns the raw input', (tester) async {
      await focused(tester);
      fake.push(const RimeUpdate(preedit: 'ni', input: 'ni'));
      expect(await ed.take(), 'ni');
      await tester.pump();
      expect(await ed.read(), '');
      expect(drawn(tester).toPlainText(), '');
    });

    rimeTest('handoff read while composing includes the raw input', (tester) async {
      await focused(tester);
      fake.push(const RimeUpdate(preedit: 'ni', input: 'ni'));
      ed.setHandoff(true);
      final snapshot = ed.read();
      await tester.pump();
      expect(await snapshot, 'ni');
      expect(fake.calls.where((c) => c == 'flush'), hasLength(1), reason: 'the blur does not commit it twice');
    });

    rimeTest('blur commits the composition', (tester) async {
      await focused(tester);
      fake.push(const RimeUpdate(preedit: 'wo', input: 'wo'));
      await tester.pump();
      ed.unfocus();
      await tester.pump();
      expect(fake.calls, containsAllInOrder(['setActive(false)', 'flush']));
      expect(await ed.read(), 'wo');
      expect(drawn(tester).toPlainText(), 'wo');
      // Nothing composing: a blur sends no flush.
      ed.focus();
      await tester.pump();
      fake.calls.clear();
      ed.unfocus();
      await tester.pump();
      expect(fake.calls, ['setActive(false)']);
    });

    rimeTest('flush failing still runs pending edits', (tester) async {
      await focused(tester);
      fake.flushOk = false;
      fake.push(const RimeUpdate(preedit: 'ni', input: 'ni'));
      ed.setText('x');
      await tester.pump();
      expect(fake.calls, contains('flush'));
      expect(await ed.read(), 'x');
      expect(drawn(tester).toPlainText(), 'x', reason: 'the composition is gone');
    });

    rimeTest('a tap while rime composes cannot move the caret', (tester) async {
      await focused(tester);
      tester.testTextInput.updateEditingValue(
          const TextEditingValue(text: 'abc', selection: TextSelection.collapsed(offset: 3)));
      fake.push(const RimeUpdate(preedit: 'ni', input: 'ni'));
      await tester.pump();
      await tester.tapAt(tester.getTopLeft(find.byType(EditableText)) + const Offset(1, 5));
      await tester.pump(const Duration(milliseconds: 500));
      expect(tester.widget<TextField>(find.byType(TextField)).controller!.selection,
          const TextSelection.collapsed(offset: 3));
    });

    rimeTest('tapping 系 drops the composition', (tester) async {
      await focused(tester);
      fake.push(const RimeUpdate(preedit: 'ni', input: 'ni'));
      await tester.pump();
      expect(drawn(tester).toPlainText(), 'ni');
      fake.toggleBuiltin();
      await tester.pump();
      expect(drawn(tester).toPlainText(), '');
      expect(await ed.read(), '', reason: 'cleared, not committed');
      expect(fake.calls, containsAllInOrder(['clear', 'flush']));
      ed.insert('x');
      expect(await ed.read(), 'x', reason: 'nothing composing: edits apply at once');
    });

    rimeTest('moving to a 系 session keeps the letters for the old panel\'s draft, however late they come', (tester) async {
      await focused(tester);
      fake.push(const RimeUpdate(preedit: 'ni', input: 'ni'));
      await tester.pump();
      fake.flushGate = Completer<void>();
      fake.set(builtin: false); // configure from the session switch: 「内」 → 「系」, the switch still on
      await tester.pump();
      expect(fake.calls.where((c) => c == 'flush'), hasLength(1));
      // As ComposerPanel.dispose on the switch: the field goes, the draft is read, then the editor goes.
      await tester.pumpWidget(const SizedBox());
      String? draft;
      ed.read().then((t) => draft = t).whenComplete(ed.dispose);
      await tester.pump();
      expect(draft, isNull, reason: 'waits for the engine');
      fake.flushGate!.complete();
      await tester.pump();
      expect(draft, 'ni');
      expect(fake.calls.last, 'detach');
    });

    rimeTest('turning the switch off drops the composition; on again while focused activates', (tester) async {
      await focused(tester);
      fake.push(const RimeUpdate(preedit: 'ni', input: 'ni'));
      await tester.pump();
      expect(drawn(tester).toPlainText(), 'ni');
      fake.set(enabled: false);
      await tester.pump();
      expect(drawn(tester).toPlainText(), '');
      expect(fake.calls.last, 'setActive(false)');
      fake.set(enabled: true);
      await tester.pump();
      expect(fake.calls.last, 'setActive(true)');
    });

    rimeTest('candidate row is reserved while the keyboard is there', (tester) async {
      fake.status = const RimeStatus(state: RimeState.ready, keyboard: true);
      await focused(tester);
      expect(find.byType(RimeCandidateRow), findsOneWidget);
      final state = tester.state(find.byType(EditableText));
      ed.setText(List.generate(40, (i) => 'line $i').join('\n'));
      await tester.pump();
      final row = tester.getSize(find.byType(RimeCandidateRow)).height;
      expect(row, greaterThan(0));
      expect(tester.getSize(find.byKey(const Key('composer-field'))).height + row, 200);
      fake.push(const RimeUpdate(
          preedit: 'ni',
          input: 'ni',
          menu: RimeMenu(rows: [RimeCandidate(0, '1', '你')], cursor: 0)));
      await tester.pump();
      expect(tester.widget<RimeCandidateRow>(find.byType(RimeCandidateRow)).menu.rows.single.text, '你');
      fake.set(status: const RimeStatus(state: RimeState.ready));
      await tester.pump();
      expect(find.byType(RimeCandidateRow), findsNothing);
      expect(tester.state(find.byType(EditableText)), same(state), reason: 'the field keeps its state');
      expect(tester.widget<TextField>(find.byType(TextField)).focusNode!.hasFocus, isTrue);
    });

    rimeTest('a mouse or trackpad tap on the candidate row keeps the focus and the composition', (tester) async {
      fake.status = const RimeStatus(state: RimeState.ready, keyboard: true);
      await focused(tester);
      fake.push(const RimeUpdate(
          preedit: 'ni',
          input: 'ni',
          menu: RimeMenu(rows: [RimeCandidate(0, '1', '你'), RimeCandidate(1, '2', '尼')], cursor: 0)));
      await tester.pump();
      fake.calls.clear();
      // On iOS a non-touch tap outside the field unfocuses it (EditableText's tap-outside action).
      await tester.tap(find.textContaining('尼', findRichText: true), kind: PointerDeviceKind.mouse);
      await tester.pump();
      expect(tester.widget<TextField>(find.byType(TextField)).focusNode!.hasFocus, isTrue);
      expect(fake.calls, ['select(1)'], reason: 'no setActive(false), no flush of the raw letters');
      expect(await ed.read(), '');
      expect(drawn(tester).toPlainText(), 'ni');
      await tester.tap(find.byKey(const Key('rime-toggle')), kind: PointerDeviceKind.mouse);
      await tester.pump();
      expect(tester.widget<TextField>(find.byType(TextField)).focusNode!.hasFocus, isTrue);
      // The flush after the clear commits nothing; its answer ends the composition shown.
      expect(fake.calls, ['select(1)', 'toggleBuiltin', 'clear', 'flush']);
    });

    rimeTest('a read while typing leaves the composition alone (the 1 s draft copy)', (tester) async {
      await focused(tester);
      tester.testTextInput.updateEditingValue(
          const TextEditingValue(text: '你', selection: TextSelection.collapsed(offset: 1)));
      fake.push(const RimeUpdate(preedit: 'hao', input: 'hao'));
      await tester.pump();
      expect(await ed.read(), '你');
      await tester.pump();
      expect(fake.calls, isNot(contains('flush')));
      expect(drawn(tester).toPlainText(), '你hao');
    });

    rimeTest('read() once the field is gone commits the raw input first', (tester) async {
      await focused(tester);
      fake.push(const RimeUpdate(preedit: 'ni', input: 'ni'));
      await tester.pumpWidget(const SizedBox()); // the panel closes while the field has the focus
      final draft = ed.read();
      await tester.pump();
      expect(await draft, 'ni');
      expect(fake.calls.where((c) => c == 'flush'), hasLength(1));
    });

    rimeTest('dispose after the closing read keeps the letters', (tester) async {
      await focused(tester);
      fake.push(const RimeUpdate(preedit: 'ni', input: 'ni'));
      await tester.pumpWidget(const SizedBox());
      // As ComposerPanel.dispose: the draft is read, then the editor goes.
      String? draft;
      ed.read().then((t) => draft = t).whenComplete(ed.dispose);
      await tester.pump();
      expect(draft, 'ni');
      expect(fake.calls.last, 'detach');
    });

    rimeTest('two editors: B attaches while A composes, A keeps its letters', (tester) async {
      // RappRime over a channel whose native side commits on flush, pushing the update before it answers.
      const channel = MethodChannel('test/rime');
      final messenger = tester.binding.defaultBinaryMessenger;
      Future<void> native(String method, Object? args) => messenger.handlePlatformMessage(
          channel.name, const StandardMethodCodec().encodeMethodCall(MethodCall(method, args)), (_) {});
      var raw = '';
      messenger.setMockMethodCallHandler(channel, (call) async {
        if (call.method == 'flush') {
          final commit = raw;
          raw = '';
          await native('update', {'commit': commit});
        }
        return null;
      });
      addTearDown(() => messenger.setMockMethodCallHandler(channel, null));
      final link = RappRime(channel)
        ..configure(enabled: true, builtin: true, dictionary: RimeDictionary.bundled, onBuiltin: (_) {});
      addTearDown(link.dispose);
      final edA = FlutterEditor(rime: link);
      await tester.pumpWidget(_host(edA));
      edA.focus();
      await tester.pump();
      raw = 'ni';
      await native('update', {'preedit': 'ni', 'input': 'ni'});
      await tester.pump();
      expect(drawn(tester).toPlainText(), 'ni');

      // A session switch: the new panel's editor attaches before the old panel goes.
      final edB = FlutterEditor(rime: link);
      addTearDown(edB.dispose);
      await tester.pumpWidget(_host(edB));
      String? draftA;
      edA.read().then((t) => draftA = t).whenComplete(edA.dispose);
      await tester.pump();
      await tester.pump();
      expect(draftA, 'ni');
      expect(await edB.read(), '');

      // After the handover, updates are B's.
      edB.focus();
      await tester.pump();
      await native('update', {'commit': '好'});
      await tester.pump();
      expect(await edB.read(), '好');
    });

    rimeTest('an update for an editor already disposed is dropped, not applied', (tester) async {
      // A handover whose flush answer is late: meanwhile the old editor goes without a closing read.
      const channel = MethodChannel('test/rime-late');
      final messenger = tester.binding.defaultBinaryMessenger;
      Future<void> native(String method, Object? args) => messenger.handlePlatformMessage(
          channel.name, const StandardMethodCodec().encodeMethodCall(MethodCall(method, args)), (_) {});
      final answer = Completer<void>();
      messenger.setMockMethodCallHandler(channel, (call) async {
        if (call.method == 'flush') await answer.future;
        return null;
      });
      addTearDown(() => messenger.setMockMethodCallHandler(channel, null));
      final link = RappRime(channel)
        ..configure(enabled: true, builtin: true, dictionary: RimeDictionary.bundled, onBuiltin: (_) {});
      addTearDown(link.dispose);
      final edA = FlutterEditor(rime: link);
      final edB = FlutterEditor(rime: link); // handover: updates stay A's until the flush answers
      addTearDown(edB.dispose);
      edA.dispose();
      // Routed to A: must not touch its disposed controller. A throw would come back as an error reply.
      ByteData? reply;
      await messenger.handlePlatformMessage(channel.name,
          const StandardMethodCodec().encodeMethodCall(const MethodCall('update', {'commit': 'ni', 'preedit': 'hao'})),
          (r) => reply = r);
      expect(() => const StandardMethodCodec().decodeEnvelope(reply!), returnsNormally);
      answer.complete();
      await tester.pump();
      await native('update', {'commit': '好'});
      expect(await edB.read(), '好');
    });

    rimeTest('master switch off: no row, no attach side effects', (tester) async {
      fake.set(enabled: false, status: const RimeStatus(state: RimeState.ready, keyboard: true));
      fake.calls.clear();
      await focused(tester);
      expect(find.byType(RimeCandidateRow), findsNothing);
      expect(fake.calls.where((c) => c != 'setActive(false)'), isEmpty);
      fake.push(const RimeUpdate(preedit: 'ni', input: 'ni'));
      await tester.pump();
      expect(drawn(tester).toPlainText(), '', reason: 'no composition while off');
      ed.insert('x');
      expect(await ed.read(), 'x');
      expect(fake.calls, isNot(contains('flush')));
    });
  });

  // Android built-in IME §5.5/§5.6: with the hardware keys owned the system input method is told there is nothing to
  // type in, and type-to-compose letters wait for the caret, then go to the engine with the activation.
  group('rime on Android', () {
    late FakeRimeLink fake;
    const ready = RimeStatus(state: RimeState.ready, keyboard: true);

    setUp(() {
      ed.dispose();
      fake = FakeRimeLink(status: ready);
      ed = FlutterEditor(rime: fake);
      ed.handlers = log.handlers;
    });

    void androidTest(String name, Future<void> Function(WidgetTester) body) => testWidgets(name, (tester) async {
          debugDefaultTargetPlatformOverride = TargetPlatform.android;
          lastHardwareKey = null;
          try {
            await body(tester);
          } finally {
            debugDefaultTargetPlatformOverride = null;
          }
        });

    TextInputType? type(WidgetTester tester) =>
        tester.widget<TextField>(find.byKey(const Key('composer-field'))).keyboardType;

    androidTest('owning the keys: no system input method; giving them up: the usual type again', (tester) async {
      await tester.pumpWidget(_host(ed));
      ed.focus();
      await tester.pump();
      expect(type(tester), TextInputType.none);
      expect(tester.testTextInput.setClientArgs?['inputType']?['name'], 'TextInputType.none');
      fake.set(status: const RimeStatus(state: RimeState.ready)); // keyboard unplugged
      await tester.pump();
      expect(tester.widget<TextField>(find.byKey(const Key('composer-field'))).readOnly, isTrue,
          reason: 'one read-only frame reopens the connection with the new type');
      await tester.pump();
      expect(tester.widget<TextField>(find.byKey(const Key('composer-field'))).readOnly, isFalse);
      expect(type(tester), TextInputType.text);
      expect(tester.testTextInput.setClientArgs?['inputType']?['name'], 'TextInputType.text');
    });

    androidTest('not ready, 「系」 or switched off: the usual type', (tester) async {
      for (final f in <void Function()>[
        () => fake.set(status: const RimeStatus(state: RimeState.starting, keyboard: true)),
        () => fake.set(status: ready, builtin: false),
        () => fake.set(builtin: true, enabled: false),
      ]) {
        f();
        await tester.pumpWidget(_host(ed));
        expect(type(tester), TextInputType.text);
      }
    });

    androidTest('typed letters wait for the caret, then go with the activation', (tester) async {
      await tester.pumpWidget(_host(ed));
      fake.calls.clear();
      ed.typeLetters('n');
      ed.typeLetters('i');
      expect(fake.calls, isEmpty);
      expect(ed.text, '');
      ed.focus();
      await tester.pump();
      expect(fake.calls, ['typeLetters(ni)']);
      expect(ed.text, '', reason: 'the engine took them');
    });

    androidTest('what the engine leaves goes in as text', (tester) async {
      fake.lettersLeft = (t) => t;
      await tester.pumpWidget(_host(ed));
      ed.focus();
      await tester.pump();
      ed.typeLetters('ab');
      await tester.pump();
      expect(fake.calls.last, 'typeLetters(ab)');
      expect(ed.text, 'ab');
    });

    androidTest('letters held when the keys are given up go in as text', (tester) async {
      await tester.pumpWidget(_host(ed));
      ed.typeLetters('x');
      fake.set(status: const RimeStatus(state: RimeState.ready));
      await tester.pump();
      expect(ed.text, 'x');
      expect(fake.calls, isNot(contains('typeLetters(x)')));
    });

    androidTest('a send before the caret came takes the held letters with it', (tester) async {
      await tester.pumpWidget(_host(ed));
      ed.typeLetters('ab');
      expect(ed.isEmpty, isFalse, reason: 'held letters are part of the draft');
      expect(await ed.take(), 'ab');
      ed.focus();
      await tester.pump();
      expect(fake.calls, isNot(contains('typeLetters(ab)')), reason: 'not typed again into the next message');
      expect(ed.text, '');
    });

    androidTest('not owning the keys: letters go straight in', (tester) async {
      fake.set(enabled: false);
      await tester.pumpWidget(_host(ed));
      ed.typeLetters('q');
      expect(ed.text, 'q');
    });
  });
}
