// SF-261213-14: every place that asks a password has the keys as soon as it shows, and takes letters and symbols,
// on every platform. Computers (Windows, macOS, Linux; a touch screen or not) type on the keyboard at once, no pad;
// phones and tablets start on the number pad and switch to the full keyboard with 「ABC」.
import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/app_lock/app_lock.dart';
import 'package:rapp/app_lock/lock_keypad.dart';
import 'package:rapp/app_lock/lock_screen.dart';
import 'package:rapp/app_lock/wipe_flow.dart';
import 'package:rapp/embed/local_ime.dart';
import 'package:rapp/pages/app_lock_section.dart';
import 'package:rapp/ui/password_prompt.dart';
import 'package:rapp/ui/secure_text_field.dart';
import 'package:rapp/ui/tokens.dart';

import '../ui/helpers.dart';
import 'lock_rig.dart';

const _pw = 'Ab3#x';

final _desktop = TargetPlatformVariant.desktop();
final _mobile = TargetPlatformVariant({TargetPlatform.iOS, TargetPlatform.android});
final _all = TargetPlatformVariant({..._desktop.values, ..._mobile.values});

bool get _handheld => switch (defaultTargetPlatform) {
  TargetPlatform.iOS || TargetPlatform.android => true,
  _ => false,
};

final _dots = find.byKey(const ValueKey('lock-dot'));
final _field = find.byKey(const ValueKey('lock-field'));

/// The lock's own field has the keys.
bool get _pinFocused => FocusManager.instance.primaryFocus?.debugLabel == 'lock';

/// The lock screen where the app puts it: above the Navigator.
Widget _gate(AppLock lock) => MaterialApp(
  theme: themeDataFor(RappTheme.matrix),
  builder: (context, nav) => MediaQuery(
    data: MediaQuery.of(context).copyWith(disableAnimations: true),
    child: LockGate(lock: lock, onForgot: () {}, onWipe: () {}, child: nav!),
  ),
  home: const Scaffold(body: Center(child: Text('里面'))),
);

/// 设置's 应用锁, where 改密码 asks in a page of its own.
Widget _settings(AppLock lock) => MaterialApp(
  theme: themeDataFor(RappTheme.matrix),
  builder: (context, nav) => MediaQuery(
    data: MediaQuery.of(context).copyWith(disableAnimations: true),
    child: AppLockScope(lock: lock, wipe: () async {}, child: nav!),
  ),
  home: const Scaffold(body: SingleChildScrollView(child: AppLockSection())),
);

Future<void> _settle(WidgetTester tester) async {
  for (var i = 0; i < 4; i++) {
    await tester.pump(const Duration(milliseconds: 200));
  }
}

void _phoneSize(WidgetTester tester) {
  tester.view.physicalSize = const Size(390 * 3, 844 * 3);
  tester.view.devicePixelRatio = 3;
  addTearDown(tester.view.reset);
}

/// The digit key under each shifted symbol (US layout).
const _shiftDigits = {
  '!': LogicalKeyboardKey.digit1,
  '@': LogicalKeyboardKey.digit2,
  '#': LogicalKeyboardKey.digit3,
  r'$': LogicalKeyboardKey.digit4,
  '%': LogicalKeyboardKey.digit5,
};

/// Types [s] on a real keyboard, Shift held for capitals and symbols, without touching anything first.
Future<void> _keys(WidgetTester tester, String s) async {
  for (final ch in s.split('')) {
    final shifted = ch != ch.toLowerCase() || r'~!@#$%^&*()_+{}|:"<>?'.contains(ch);
    final key = _shiftDigits[ch] ?? LogicalKeyboardKey.findKeyByKeyId(ch.toLowerCase().codeUnitAt(0))!;
    if (shifted) await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await tester.sendKeyEvent(key, character: ch);
    if (shifted) await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
  }
}

/// Enters [s] into the lock's field the way this platform does and sends it: a computer's keyboard and Enter; a
/// phone or tablet's 「ABC」 (when the pad is up), the system keyboard and its done key.
Future<void> _enter(WidgetTester tester, String s) async {
  if (_handheld) {
    if (find.text('ABC').evaluate().isNotEmpty) {
      await tester.tap(find.text('ABC'));
      await tester.pump();
    }
    expect(tester.testTextInput.isVisible, isTrue, reason: '「ABC」 brings the full system keyboard');
    tester.testTextInput.enterText(s);
    await tester.pump();
    expect(_dots, findsNWidgets(s.length));
    await tester.testTextInput.receiveAction(TextInputAction.done);
  } else {
    await _keys(tester, s);
    await tester.pump();
    expect(_dots, findsNWidgets(s.length));
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
  }
  await tester.pump();
}

/// Windows' input method: Chinese until the password field turns it to English.
class _Ime implements LocalIme {
  final calls = <String>[];
  var ascii = false;

  @override
  Future<({String id, bool ascii})?> current() async => (id: 'hkl:0804', ascii: ascii);

  @override
  Future<void> toEnglish() async {
    calls.add('toEnglish');
    ascii = true;
  }

  @override
  Future<String?> toChinese(String? preferredId) async {
    calls.add('toChinese $preferredId');
    ascii = false;
    return preferredId;
  }
}

void main() {
  late _Ime ime;
  late List<String> secure;

  setUp(() {
    ime = _Ime();
    SecureInput.reset();
    SecureInput.windowsIme = ime;
    secure = [];
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(
      SecureInput.channel,
      (call) async {
        secure.add(call.method);
        return null;
      },
    );
  });

  tearDown(() {
    SecureInput.windowsIme = null;
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(SecureInput.channel, null);
  });

  group('lock screen', () {
    for (final touch in [false, true]) {
      testWidgets(
        'computer, touch screen $touch: no tap, no pad; Ab3#x on the keyboard and Enter unlock',
        (tester) async {
          final rig = LockRig()..pin = _pw;
          final lock = rig.lock(touch: touch);
          await lock.refresh();
          await tester.pumpWidget(_gate(lock));
          await tester.pump();
          expect(_pinFocused, isTrue, reason: 'the field has the keys before anything is clicked');
          expect(find.byType(LockKeypad), findsNothing);
          expect(find.text('ABC'), findsNothing);
          expect(secure.last, 'begin', reason: 'the input method is kept out while the field has the keys');
          if (touch) {
            // A finger on a touch screen still brings no pad.
            await tester.tap(_field, kind: PointerDeviceKind.touch);
            await tester.pump();
            expect(find.byType(LockKeypad), findsNothing);
            expect(_pinFocused, isTrue);
          }
          await _enter(tester, _pw);
          expect(rig.checks.single['pin'], _pw);
          rig.answer('open');
          await tester.pump();
          await tester.pump();
          expect(lock.blocked, isFalse);
          expect(secure.last, 'end');
        },
        variant: _desktop,
      );
    }

    testWidgets(
      'Windows: letters a Chinese input method took still arrive; it is turned to English and back',
      (tester) async {
        final rig = LockRig()..pin = _pw;
        final lock = rig.lock();
        await lock.refresh();
        await tester.pumpWidget(_gate(lock));
        await tester.pump();
        await SecureInput.settled();
        expect(_pinFocused, isTrue);
        expect(ime.calls, ['toEnglish']);
        expect(tester.testTextInput.hasAnyClients, isTrue, reason: 'what the input method types comes in');
        // The input method composes "Ab" (no key events reach Flutter), then commits it.
        tester.testTextInput.updateEditingValue(
          const TextEditingValue(text: 'Ab', composing: TextRange(start: 0, end: 2)),
        );
        await tester.pump();
        expect(_dots, findsNothing, reason: 'still composing');
        tester.testTextInput.updateEditingValue(
          const TextEditingValue(text: 'Ab', selection: TextSelection.collapsed(offset: 2)),
        );
        await tester.pump();
        expect(_dots, findsNWidgets(2));
        // A digit and a symbol come as keys, the last letter from the input method again.
        await _keys(tester, '3#');
        await tester.pump();
        tester.testTextInput.updateEditingValue(
          const TextEditingValue(text: 'Ab3#x', selection: TextSelection.collapsed(offset: 5)),
        );
        await tester.pump();
        expect(_dots, findsNWidgets(5));
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        await tester.pump();
        expect(rig.checks.single['pin'], _pw);
        rig.answer('open');
        await tester.pump();
        await tester.pump();
        expect(lock.blocked, isFalse);
        await SecureInput.settled();
        expect(ime.calls, ['toEnglish', 'toChinese hkl:0804']);
      },
      variant: TargetPlatformVariant.only(TargetPlatform.windows),
    );

    for (final tablet in [false, true]) {
      testWidgets(
        '${tablet ? 'tablet' : 'phone'}: the field has the keys, number pad first; ABC → letters; Ab3#x unlocks',
        (tester) async {
          if (tablet) {
            tester.view.physicalSize = const Size(1024 * 2, 1366 * 2);
            tester.view.devicePixelRatio = 2;
            addTearDown(tester.view.reset);
          } else {
            _phoneSize(tester);
          }
          final rig = LockRig()..pin = _pw;
          final lock = rig.lock(touch: true);
          await lock.refresh();
          await tester.pumpWidget(_gate(lock));
          await tester.pump();
          expect(_pinFocused, isTrue);
          expect(find.byType(LockKeypad), findsOneWidget, reason: 'number pad by default');
          expect(find.text('ABC'), findsOneWidget);
          expect(tester.testTextInput.isVisible, isFalse);
          await _enter(tester, _pw);
          expect(rig.checks.single['pin'], _pw);
          rig.answer('open');
          await tester.pump();
          await tester.pump();
          expect(lock.blocked, isFalse);
        },
        variant: _mobile,
      );
    }

    testWidgets(
      'the window goes and comes back: the keys come back to the field',
      (tester) async {
        final rig = LockRig();
        final lock = rig.lock();
        await lock.refresh();
        await tester.pumpWidget(_gate(lock));
        await tester.pump();
        expect(_pinFocused, isTrue);
        tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
        FocusManager.instance.rootScope.requestScopeFocus(); // parked, as when the window lost the keys
        await tester.pump();
        expect(_pinFocused, isFalse);
        tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
        await tester.pump();
        await tester.pump();
        expect(_pinFocused, isTrue);
        await _keys(tester, 'x');
        await tester.pump();
        expect(_dots, findsOneWidget);
      },
      variant: _desktop,
    );
  });

  testWidgets(
    'first password: the field has the keys; Ab3#x twice sets it',
    (tester) async {
      if (_handheld) _phoneSize(tester);
      final rig = LockRig(status: lockEvent('none', owner: null, after: 0));
      final lock = rig.lock(touch: _handheld);
      await lock.refresh();
      await tester.pumpWidget(_gate(lock));
      await tester.pump();
      await tester.tap(find.text('我自己的'));
      await tester.pump();
      await tester.pump();
      expect(_pinFocused, isTrue);
      expect(find.byType(LockKeypad), _handheld ? findsOneWidget : findsNothing);
      await _enter(tester, _pw);
      expect(find.text('再输一遍'), findsOneWidget);
      expect(_pinFocused, isTrue);
      await _enter(tester, _pw);
      await tester.pump();
      expect(rig.setups.single['pin'], _pw);
      expect(rig.setups.single['owner'], 'mine');
    },
    variant: _all,
  );

  testWidgets(
    '改密码: each of the three pages has the keys; letters and symbols go through',
    (tester) async {
      if (_handheld) _phoneSize(tester);
      final rig = LockRig()..pin = _pw;
      final lock = rig.lock(touch: _handheld);
      await lock.refresh();
      lock.finishFirstRun();
      await tester.pumpWidget(_settings(lock));
      await tester.pump();
      await tester.tap(find.text('改密码'));
      await _settle(tester);
      for (final (prompt, pin) in [('输入现在的密码', _pw), ('新密码（4 到 20 个字符）', 'Zz9!q'), ('再输一遍', 'Zz9!q')]) {
        expect(find.text(prompt), findsOneWidget);
        expect(_pinFocused, isTrue, reason: '$prompt: the keys are there before anything is tapped');
        await _enter(tester, pin);
        await _settle(tester);
      }
      expect(rig.changes.single, containsPair('old', _pw));
      expect(rig.changes.single, containsPair('new', 'Zz9!q'));
      expect(rig.pin, 'Zz9!q');
    },
    variant: _all,
  );

  testWidgets(
    'before a wipe (忘了密码): the question has the keys; 取消 gives the field back with them',
    (tester) async {
      if (_handheld) _phoneSize(tester);
      final rig = LockRig()..pin = _pw;
      final lock = rig.lock(touch: _handheld);
      await lock.refresh();
      await tester.pumpWidget(_gate(lock));
      await tester.pump();
      await tester.tap(find.text('忘了密码'));
      await tester.pump();
      await tester.pump();
      final primary = FocusManager.instance.primaryFocus;
      expect(primary?.context?.findAncestorWidgetOfExactType<WipeConfirm>(), isNotNull,
          reason: 'the question takes the keys (it has no field: nothing to type)');
      await tester.tap(find.text('取消'));
      await tester.pump();
      await tester.pump();
      expect(_pinFocused, isTrue);
      await _enter(tester, _pw);
      expect(rig.checks.single['pin'], _pw);
    },
    variant: _all,
  );

  testWidgets(
    "a device's password (首登): the field has the keys; letters and symbols go through",
    (tester) async {
      final tried = <String>[];
      await tester.pumpWidget(wrap(Builder(
        builder: (context) => TextButton(
          onPressed: () => askDevicePassword(context, device: 'Mac mini', login: (pw) async => tried.add(pw)),
          child: const Text('go'),
        ),
      )));
      await tester.tap(find.text('go'));
      await tester.pumpAndSettle();
      final primary = FocusManager.instance.primaryFocus;
      expect(
        primary?.context?.findAncestorWidgetOfExactType<SecureTextField>()?.key,
        const Key('device-password'),
        reason: 'the field has the keys before anything is tapped',
      );
      expect(tester.testTextInput.hasAnyClients, isTrue);
      expect(secure.last, 'begin');
      tester.testTextInput.enterText(_pw);
      await tester.pump();
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pumpAndSettle();
      expect(tried, [_pw]);
      await SecureInput.settled();
      expect(ime.calls, defaultTargetPlatform == TargetPlatform.windows ? ['toEnglish', 'toChinese hkl:0804'] : isEmpty);
    },
    variant: _all,
  );
}
