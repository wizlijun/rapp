// The 直打 catcher (direct keyboard, Task 4): a hidden text input client that holds the soft keyboard after 收起 and
// sends what it types; it ends 直打 when the keyboard goes, a hardware keyboard comes, or it goes away.
import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/direct_input.dart';
import 'package:rapp/embed/direct_keys.dart';
import 'package:rapp/embed/remote_session.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/keyboard_attached.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/user_input.dart';

import '../fakes.dart';

/// A state whose picture freezes on demand (a network drop's [MainState.sendBlocked]).
class _FreezeState extends MainState {
  _FreezeState({required super.hub, required super.data, required super.prefs, super.port});
  bool frozen = false;
  @override
  bool sendBlocked(Object sid) => frozen;
  void freeze() {
    frozen = true;
    notifyListeners();
  }
}

void main() {
  late Directory tmp;
  late FakeSessionPort port;
  late _FreezeState s;
  late RemoteSession app;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('direct_keys_test');
    port = FakeSessionPort();
    s = _FreezeState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs(), port: port);
    app = RemoteSession(1, 'Safari');
    app.composer.open = true;
    app.composer.fold(softKeyboard: true);
    keyboardAttached.value = false;
    debugResetDirectHint();
  });

  tearDown(() {
    keyboardAttached.value = false;
    app.dispose();
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Widget host({double keyboard = 300, bool show = true}) => Directionality(
        textDirection: TextDirection.ltr,
        // Notified during the unmount, this would throw (the tree is locked).
        child: ListenableBuilder(
          listenable: app.composer,
          builder: (context, _) => Center(
            child: show ? DirectKeys(state: s, session: app, port: port, keyboard: keyboard) : const SizedBox(),
          ),
        ),
      );

  List<int> keyCodes() => [for (final c in port.calls) if (c.$1 == 'key') c.$2['keyCode']! as int];

  TextEditingValue rest(WidgetTester tester) {
    final st = tester.testTextInput.editingState!;
    return TextEditingValue(
        text: st['text'] as String,
        selection: TextSelection(baseOffset: st['selectionBase'] as int, extentOffset: st['selectionExtent'] as int));
  }

  testWidgets('attaches with the plain ASCII keyboard config and shows it', (tester) async {
    await tester.pumpWidget(host());
    final args = tester.testTextInput.setClientArgs!;
    expect((args['inputType'] as Map)['name'], 'TextInputType.visiblePassword');
    expect(args['autocorrect'], isFalse);
    expect(args['enableSuggestions'], isFalse);
    expect(args['smartQuotesType'], '${SmartQuotesType.disabled.index}');
    expect(args['smartDashesType'], '${SmartDashesType.disabled.index}');
    expect(args['textCapitalization'], 'TextCapitalization.none');
    expect(args['inputAction'], 'TextInputAction.newline');
    expect(tester.testTextInput.isVisible, isTrue);
    expect(rest(tester), directRest);
  });

  testWidgets('typing sends keys', (tester) async {
    await tester.pumpWidget(host());
    tester.testTextInput.updateEditingValue(
        const TextEditingValue(text: '${directSentinel}hi', selection: TextSelection.collapsed(offset: 3)));
    await tester.pump();
    expect(keyCodes(), [4, 34]);
    expect(rest(tester), directRest);
  });

  testWidgets('composing sends nothing until it is committed', (tester) async {
    await tester.pumpWidget(host());
    tester.testTextInput.updateEditingValue(const TextEditingValue(
        text: '${directSentinel}ni', selection: TextSelection.collapsed(offset: 3), composing: TextRange(start: 1, end: 3)));
    await tester.pump();
    expect(port.calls.where((c) => c.$1 == 'key' || c.$1 == 'composer_send'), isEmpty);
    tester.testTextInput.updateEditingValue(
        const TextEditingValue(text: '$directSentinel你', selection: TextSelection.collapsed(offset: 2)));
    await tester.pump();
    expect(port.calls.where((c) => c.$1 == 'composer_send').single.$2['pieces'], [
      {'text': '你'},
    ]);
    expect(rest(tester), directRest);
  });

  testWidgets('key event then matching edit sends once', (tester) async {
    await tester.pumpWidget(host());
    await tester.sendKeyEvent(LogicalKeyboardKey.backspace);
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: '', selection: TextSelection.collapsed(offset: 0)));
    await tester.pump();
    expect(keyCodes(), [51]);
    // The next frame's edit is a press of its own.
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: '', selection: TextSelection.collapsed(offset: 0)));
    await tester.pump();
    expect(keyCodes(), [51, 51]);
  });

  testWidgets('an Enter key event then the newline edit sends once', (tester) async {
    await tester.pumpWidget(host());
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    tester.testTextInput.updateEditingValue(
        const TextEditingValue(text: '$directSentinel\n', selection: TextSelection.collapsed(offset: 2)));
    await tester.pump();
    expect(keyCodes(), [36]);
  });

  testWidgets('edit without key event still sends', (tester) async {
    await tester.pumpWidget(host());
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: '', selection: TextSelection.collapsed(offset: 0)));
    await tester.pump();
    expect(keyCodes(), [51]);
    expect(rest(tester), directRest);
  });

  testWidgets('soft keyboard typing tells the app lock, pinyin still being composed and iOS\'s return too', (tester) async {
    await tester.pumpWidget(host());
    var heard = 0;
    onUserInput = () => heard++;
    addTearDown(() => onUserInput = null);
    tester.testTextInput.updateEditingValue(const TextEditingValue(
        text: '${directSentinel}ni', selection: TextSelection.collapsed(offset: 3), composing: TextRange(start: 1, end: 3)));
    await tester.pump();
    expect(port.calls.where((c) => c.$1 == 'key' || c.$1 == 'composer_send'), isEmpty);
    expect(heard, 1);
    debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
    try {
      await tester.testTextInput.receiveAction(TextInputAction.newline);
      await tester.pump();
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
    expect(keyCodes(), isEmpty);
    expect(heard, 2);
  });

  testWidgets('android: the newline action is Enter; iOS: the newline edit carries it', (tester) async {
    await tester.pumpWidget(host());
    await tester.testTextInput.receiveAction(TextInputAction.newline);
    await tester.pump();
    expect(keyCodes(), [36]);
    debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
    try {
      await tester.testTextInput.receiveAction(TextInputAction.newline);
      tester.testTextInput.updateEditingValue(
          const TextEditingValue(text: '$directSentinel\n', selection: TextSelection.collapsed(offset: 2)));
      await tester.pump();
      expect(keyCodes(), [36, 36]);
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  });

  testWidgets('connection closed ends direct', (tester) async {
    await tester.pumpWidget(host());
    tester.testTextInput.closeConnection();
    await tester.pump();
    expect(app.composer.direct, isFalse);
    expect(find.byType(DirectKeys), findsOneWidget, reason: 'the host here does not follow direct');
    await tester.pumpWidget(host(show: false));
    expect(tester.takeException(), isNull);
  });

  testWidgets('keyboard gone ends direct', (tester) async {
    await tester.pumpWidget(host(keyboard: 300));
    await tester.pumpWidget(host(keyboard: 0));
    await tester.pump(const Duration(milliseconds: 350));
    expect(app.composer.direct, isFalse);
  });

  testWidgets('a keyboard dip shorter than the grace does not end direct', (tester) async {
    await tester.pumpWidget(host(keyboard: 300));
    await tester.pumpWidget(host(keyboard: 0));
    await tester.pump(const Duration(milliseconds: 100));
    await tester.pumpWidget(host(keyboard: 300));
    await tester.pump(const Duration(milliseconds: 400));
    expect(app.composer.direct, isTrue);
  });

  testWidgets('no keyboard yet is not a keyboard gone', (tester) async {
    await tester.pumpWidget(host(keyboard: 0));
    await tester.pump(const Duration(milliseconds: 400));
    expect(app.composer.direct, isTrue);
  });

  testWidgets('hardware keyboard ends direct', (tester) async {
    await tester.pumpWidget(host());
    keyboardAttached.value = true;
    await tester.pump();
    expect(app.composer.direct, isFalse);
  });

  testWidgets('losing focus ends direct', (tester) async {
    final other = FocusNode();
    addTearDown(other.dispose);
    await tester.pumpWidget(Directionality(
        textDirection: TextDirection.ltr,
        child: Column(children: [
          Focus(focusNode: other, child: const SizedBox()),
          DirectKeys(state: s, session: app, port: port, keyboard: 300),
        ])));
    expect(app.composer.direct, isTrue);
    other.requestFocus();
    await tester.pump();
    expect(app.composer.direct, isFalse);
  });

  testWidgets('a frozen picture ends direct and sends nothing', (tester) async {
    await tester.pumpWidget(host());
    expect(app.composer.direct, isTrue);
    s.freeze();
    await tester.pump();
    expect(app.composer.direct, isFalse);
    expect(keyCodes(), isEmpty);
  });

  testWidgets('mounted on a frozen picture: direct ends after the frame', (tester) async {
    s.frozen = true;
    await tester.pumpWidget(host());
    expect(tester.takeException(), isNull);
    expect(app.composer.direct, isFalse);
  });

  testWidgets('leaving the foreground ends direct', (tester) async {
    await tester.pumpWidget(host());
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    await tester.pump();
    expect(app.composer.direct, isFalse);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
  });

  testWidgets('disposing the catcher ends direct after the frame', (tester) async {
    await tester.pumpWidget(host());
    final phases = <SchedulerPhase>[];
    app.composer.addListener(() => phases.add(SchedulerBinding.instance.schedulerPhase));
    await tester.pumpWidget(host(show: false));
    expect(tester.takeException(), isNull);
    expect(phases, [SchedulerPhase.postFrameCallbacks], reason: 'never during the unmount');
    expect(app.composer.direct, isFalse);
    expect(tester.testTextInput.hasAnyClients, isFalse);
  });

  testWidgets('a key with no stroke never ends direct', (tester) async {
    await tester.pumpWidget(Directionality(
        textDirection: TextDirection.ltr,
        child: Column(children: [
          const Focus(child: SizedBox()),
          DirectKeys(state: s, session: app, port: port, keyboard: 300),
        ])));
    await tester.sendKeyEvent(LogicalKeyboardKey.pageUp);
    await tester.sendKeyEvent(LogicalKeyboardKey.f5);
    await tester.pump();
    expect(app.composer.direct, isTrue);
    expect(tester.testTextInput.hasAnyClients, isTrue);
  });

  testWidgets('arrows, Tab and Esc go out as keys and keep direct', (tester) async {
    await tester.pumpWidget(Directionality(
        textDirection: TextDirection.ltr,
        child: Column(children: [
          const Focus(child: SizedBox()),
          DirectKeys(state: s, session: app, port: port, keyboard: 300),
        ])));
    for (final k in [
      LogicalKeyboardKey.arrowLeft,
      LogicalKeyboardKey.arrowUp,
      LogicalKeyboardKey.arrowRight,
      LogicalKeyboardKey.arrowDown,
      LogicalKeyboardKey.tab,
      LogicalKeyboardKey.escape,
    ]) {
      await tester.sendKeyEvent(k);
    }
    await tester.pump();
    expect(keyCodes(), [123, 126, 124, 125, 48, 53]);
    expect(app.composer.direct, isTrue);
    expect(tester.testTextInput.hasAnyClients, isTrue);
  });

  testWidgets('a route pushed above the catcher does not end direct; popping brings the keyboard back', (tester) async {
    final nav = GlobalKey<NavigatorState>();
    await tester.pumpWidget(MaterialApp(
      navigatorKey: nav,
      home: Scaffold(body: DirectKeys(state: s, session: app, port: port, keyboard: 300)),
    ));
    expect(app.composer.direct, isTrue);
    unawaited(showModalBottomSheet<void>(
        context: nav.currentContext!, builder: (_) => const SizedBox(height: 100, child: Text('sheet'))));
    await tester.pumpAndSettle();
    expect(find.text('sheet'), findsOneWidget);
    expect(app.composer.direct, isTrue);
    nav.currentState!.pop();
    await tester.pumpAndSettle();
    expect(find.text('sheet'), findsNothing);
    expect(app.composer.direct, isTrue);
    expect(FocusManager.instance.primaryFocus?.debugLabel, 'direct keys');
    expect(tester.testTextInput.hasAnyClients, isTrue);
    expect(tester.testTextInput.isVisible, isTrue);
    tester.testTextInput.updateEditingValue(
        const TextEditingValue(text: '${directSentinel}a', selection: TextSelection.collapsed(offset: 2)));
    await tester.pump();
    expect(keyCodes(), [0]);
  });

  testWidgets('a full page above the catcher ends direct and nothing typed reaches the remote', (tester) async {
    final nav = GlobalKey<NavigatorState>();
    await tester.pumpWidget(MaterialApp(
      navigatorKey: nav,
      home: Scaffold(body: DirectKeys(state: s, session: app, port: port, keyboard: 300)),
    ));
    unawaited(nav.currentState!.push(MaterialPageRoute<void>(builder: (_) => const Scaffold(body: Text('settings page')))));
    await tester.pumpAndSettle();
    expect(find.text('settings page'), findsOneWidget);
    expect(app.composer.direct, isFalse);
    tester.testTextInput.updateEditingValue(
        const TextEditingValue(text: '${directSentinel}a', selection: TextSelection.collapsed(offset: 2)));
    await tester.sendKeyEvent(LogicalKeyboardKey.backspace);
    await tester.pump();
    expect(keyCodes(), isEmpty);
  });

  testWidgets('a sheet popped and a full page pushed in one step ends direct', (tester) async {
    final nav = GlobalKey<NavigatorState>();
    await tester.pumpWidget(MaterialApp(
      navigatorKey: nav,
      home: Scaffold(body: DirectKeys(state: s, session: app, port: port, keyboard: 300)),
    ));
    unawaited(showModalBottomSheet<void>(
        context: nav.currentContext!, builder: (_) => const SizedBox(height: 100, child: Text('sheet'))));
    await tester.pumpAndSettle();
    expect(app.composer.direct, isTrue);
    nav.currentState!.pop();
    unawaited(nav.currentState!.push(MaterialPageRoute<void>(builder: (_) => const Scaffold(body: Text('settings page')))));
    await tester.pumpAndSettle();
    expect(find.text('settings page'), findsOneWidget);
    expect(app.composer.direct, isFalse);
    tester.testTextInput.updateEditingValue(
        const TextEditingValue(text: '${directSentinel}a', selection: TextSelection.collapsed(offset: 2)));
    await tester.pump();
    expect(keyCodes(), isEmpty);
  });

  testWidgets('a popup menu route does not end direct either', (tester) async {
    final nav = GlobalKey<NavigatorState>();
    await tester.pumpWidget(MaterialApp(
      navigatorKey: nav,
      home: Scaffold(body: DirectKeys(state: s, session: app, port: port, keyboard: 300)),
    ));
    unawaited(showMenu<void>(
        context: nav.currentContext!,
        position: const RelativeRect.fromLTRB(0, 0, 0, 0),
        items: [const PopupMenuItem<void>(child: Text('item'))]));
    await tester.pumpAndSettle();
    expect(app.composer.direct, isTrue);
    nav.currentState!.pop();
    await tester.pumpAndSettle();
    expect(app.composer.direct, isTrue);
    expect(FocusManager.instance.primaryFocus?.debugLabel, 'direct keys');
  });

  testWidgets('the keyboard inset alone arms the dip timer when the lift is 0', (tester) async {
    Widget h(double inset, double lift) => MediaQuery(
        data: MediaQueryData(viewInsets: EdgeInsets.only(bottom: inset)),
        child: Directionality(
            textDirection: TextDirection.ltr, child: DirectKeys(state: s, session: app, port: port, keyboard: lift)));
    await tester.pumpWidget(h(300, 0));
    await tester.pumpWidget(h(0, 0));
    await tester.pump(const Duration(milliseconds: 350));
    expect(app.composer.direct, isFalse);
  });

  testWidgets('hint once per launch', (tester) async {
    int hints() => s.hintHistory.where((r) => r.text == '键盘直接打到远端').length;
    await tester.pumpWidget(host());
    await tester.pump();
    expect(hints(), 1);
    app.composer.endDirect();
    await tester.pumpWidget(host(show: false));
    app.composer.open = true;
    app.composer.fold(softKeyboard: true);
    await tester.pumpWidget(host());
    await tester.pump();
    expect(hints(), 1);
  });
}
