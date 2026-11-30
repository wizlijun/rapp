// BackgroundWatch: the iPad app going to the background and coming back (iPad spec §9), the screen kept awake
// while a session is live (§9.5) and the memory warning.
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/paths.dart';
import 'package:flutter/services.dart';
import 'package:rapp/android_channel.dart';
import 'package:rapp/ios_channel.dart';
import 'package:rapp/ui/background.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

class _State extends MainState {
  _State(Directory tmp) : super(hub: null, data: DataDir(tmp.path), prefs: UiPrefs());

  final calls = <String>[];
  bool live = false;
  Future<void> Function()? begun, ended;

  @override
  bool get stageLive => live;

  @override
  Future<void> enterBackground({Future<void> Function()? begin, Future<void> Function()? end}) async {
    calls.add('background');
    begun = begin;
    ended = end;
  }

  @override
  Future<void> enterForeground({Duration stagger = const Duration(milliseconds: 300)}) async =>
      calls.add('foreground');

  @override
  void memoryWarning() => calls.add('memory');

  @override
  void netChanged() => calls.add('net');
}

class _Ios extends IosChannel {
  final sent = <String>[];
  final events$ = StreamController<String>.broadcast();

  @override
  Future<void> keepAwake(bool on) async => sent.add('keepAwake $on');
  @override
  Future<void> sessionActive(bool on) async => sent.add('sessionActive $on');
  @override
  Future<void> beginBackground() async => sent.add('begin');
  @override
  Future<void> endBackground() async => sent.add('end');
  @override
  Stream<String> get events => events$.stream;
}

void main() {
  late Directory tmp;
  late _State s;
  late _Ios ios;
  late BackgroundWatch w;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('rapp_bg');
    s = _State(tmp);
    ios = _Ios();
  });
  tearDown(() {
    w.dispose();
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  testWidgets('inactive then resumed is not the background', (tester) async {
    w = BackgroundWatch(state: s, channel: ios);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await tester.pump();
    expect(s.calls, isEmpty);
  });

  // Startup takes a while (hub, data dir, assets); leaving the app meanwhile must not be missed.
  testWidgets('built while the app is already hidden or paused, it goes to the background at once', (tester) async {
    w = BackgroundWatch(state: s, channel: ios, initial: AppLifecycleState.paused);
    await tester.pump();
    expect(s.calls, ['background']);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await tester.pump();
    expect(s.calls, ['background', 'foreground']);
  });

  testWidgets('built while the app is resumed or inactive, nothing happens', (tester) async {
    w = BackgroundWatch(state: s, channel: ios, initial: AppLifecycleState.inactive);
    await tester.pump();
    expect(s.calls, isEmpty);
  });

  testWidgets('hidden is the background once; shown again is the foreground', (tester) async {
    w = BackgroundWatch(state: s, channel: ios);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    await tester.pump();
    expect(s.calls, ['background']);
    await s.begun!();
    await s.ended!();
    expect(ios.sent, containsAllInOrder(['begin', 'end']), reason: 'the background time of IosPlugin');
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await tester.pump();
    expect(s.calls, ['background', 'foreground']);
  });

  // Android: the system rebuilds the Activity over the same engine (MainActivity keeps it). The old one goes
  // down to detached, the new one comes straight up to resumed; that is the foreground too.
  testWidgets('detached then resumed (a new Activity on the same engine) is the foreground', (tester) async {
    w = BackgroundWatch(state: s, channel: ios);
    for (final st in [
      AppLifecycleState.inactive,
      AppLifecycleState.hidden,
      AppLifecycleState.paused,
      AppLifecycleState.detached,
      AppLifecycleState.resumed,
    ]) {
      tester.binding.handleAppLifecycleStateChanged(st);
    }
    await tester.pump();
    expect(s.calls, ['background', 'foreground']);
    // And the usual way back after that still counts once.
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await tester.pump();
    expect(s.calls, ['background', 'foreground', 'background', 'foreground']);
  });

  // A system screen rApp opened itself (file picker, share sheet) hides the Activity; the sessions stay.
  testWidgets('a hide during a system screen keeps the sessions', (tester) async {
    w = BackgroundWatch(state: s, channel: ios);
    final result = Completer<void>();
    final pick = ios.withSystemUi(() => result.future);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    await tester.pump(const Duration(seconds: 30));
    expect(s.calls, isEmpty);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    result.complete();
    await pick;
    await tester.pump(BackgroundWatch.systemUiCap);
    expect(s.calls, isEmpty, reason: 'nothing left, nothing to come back to, and the cap timer is gone');
  });

  testWidgets('after the 2 minute cap a hidden app goes to the background', (tester) async {
    w = BackgroundWatch(state: s, channel: ios);
    final result = Completer<void>();
    unawaited(ios.withSystemUi(() => result.future));
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    await tester.pump(const Duration(seconds: 119));
    expect(s.calls, isEmpty);
    await tester.pump(const Duration(seconds: 2));
    expect(s.calls, ['background']);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await tester.pump();
    expect(s.calls, ['background', 'foreground']);
    result.complete();
  });

  testWidgets('a hide with no system screen goes to the background as before', (tester) async {
    w = BackgroundWatch(state: s, channel: ios);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    await tester.pump();
    expect(s.calls, ['background']);
  });

  testWidgets('a show cancels the cap timer', (tester) async {
    w = BackgroundWatch(state: s, channel: ios);
    final result = Completer<void>();
    unawaited(ios.withSystemUi(() => result.future));
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    await tester.pump(const Duration(seconds: 60));
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await tester.pump(const Duration(minutes: 5));
    expect(s.calls, isEmpty);
    result.complete();
  });

  testWidgets('the result is back before the show: a show within 2 s keeps the sessions', (tester) async {
    w = BackgroundWatch(state: s, channel: ios);
    final result = Completer<void>();
    final pick = ios.withSystemUi(() => result.future);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    await tester.pump();
    result.complete();
    await pick;
    await tester.pump(const Duration(seconds: 1));
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await tester.pump(const Duration(minutes: 3));
    expect(s.calls, isEmpty);
  });

  testWidgets('the result is back and no show comes: background after 2 s', (tester) async {
    w = BackgroundWatch(state: s, channel: ios);
    final result = Completer<void>();
    final pick = ios.withSystemUi(() => result.future);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    await tester.pump();
    result.complete();
    await pick;
    await tester.pump(const Duration(milliseconds: 1900));
    expect(s.calls, isEmpty);
    await tester.pump(const Duration(milliseconds: 200));
    expect(s.calls, ['background']);
  });

  testWidgets('a share-sheet style call is counted for its hold time after it returns', (tester) async {
    w = BackgroundWatch(state: s, channel: ios);
    await ios.withSystemUi(() async {}, hold: const Duration(minutes: 2));
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    await tester.pump(const Duration(seconds: 10));
    expect(s.calls, isEmpty);
    w.dispose(); // the cap timer is still running
  });

  test('the screen stays awake while a session is live, and only the changes are sent', () {
    w = BackgroundWatch(state: s, channel: ios, listen: ({required onHide, required onShow}) => null);
    expect(ios.sent, ['keepAwake false', 'sessionActive false']);
    ios.sent.clear();
    s.notifyListeners();
    expect(ios.sent, isEmpty);
    s.live = true;
    s.notifyListeners();
    expect(ios.sent, ['keepAwake true', 'sessionActive true']);
    ios.sent.clear();
    s.prefs.keepAwake = false;
    s.notifyListeners();
    expect(ios.sent, ['keepAwake false'], reason: '常亮 off in 本机; the edge gestures stay held');
    ios.sent.clear();
    s.live = false;
    s.notifyListeners();
    expect(ios.sent, ['sessionActive false']);
  });

  test('a memory warning and a network change go to the state', () async {
    w = BackgroundWatch(state: s, channel: ios, listen: ({required onHide, required onShow}) => null);
    ios.events$.add('pathChanged');
    ios.events$.add('memoryWarning');
    ios.events$.add('somethingElse');
    await Future<void>.delayed(Duration.zero);
    expect(s.calls, ['net', 'memory']);
  });

  test('BackgroundWatch keeps the screen awake and the side edges for the picture over rapp/android', () async {
    const channel = MethodChannel('test/android');
    final calls = <MethodCall>[];
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add(c);
      return null;
    });
    addTearDown(() => m.setMockMethodCallHandler(channel, null));
    w = BackgroundWatch(state: s, channel: AndroidChannel(channel), listen: ({required onHide, required onShow}) => null);
    await Future<void>.delayed(Duration.zero);
    calls.clear();
    s.live = true;
    s.notifyListeners();
    await Future<void>.delayed(Duration.zero);
    expect(calls.map((c) => [c.method, c.arguments]), [
      ['keepAwake', {'on': true}],
      ['sessionActive', {'on': true}],
    ]);
  });
}
