import 'dart:async';

import 'package:fake_async/fake_async.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/voice_input.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('rapp/speech');
  final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  late List<String> calls;

  void mock(Future<Object?> Function(MethodCall) reply) {
    calls = [];
    messenger.setMockMethodCallHandler(channel, (c) {
      calls.add(c.method);
      return reply(c);
    });
  }

  tearDown(() => messenger.setMockMethodCallHandler(channel, null));

  Future<Object?> ok(MethodCall c) async => c.method == 'start' ? 'ok' : null;

  Future<Object?> noResponse(MethodCall c) async => c.method == 'start' ? 'noresponse' : null;

  test('noresponse from start is VoiceStart.noResponse and leaves it idle', () async {
    mock(noResponse);
    final v = VoiceInput();
    addTearDown(v.dispose);
    expect(await v.start(), VoiceStart.noResponse);
    expect(v.phase, VoicePhase.idle);
  });

  test('events after noresponse are ignored', () async {
    mock(noResponse);
    final v = VoiceInput();
    addTearDown(v.dispose);
    await v.start();
    var notified = 0;
    v.addListener(() => notified++);
    v.handle(const MethodCall('partial', {'text': '晚了'}));
    expect(v.text, isEmpty);
    expect(notified, 0);
  });

  test('start hands the hotwords to native, none when there are none', () async {
    final args = <Object?>[];
    messenger.setMockMethodCallHandler(channel, (c) async {
      if (c.method == 'start') args.add(c.arguments);
      return c.method == 'start' ? 'ok' : null;
    });
    final v = VoiceInput();
    addTearDown(v.dispose);
    await v.start();
    await v.cancel();
    v.hotwords = () => ['Dify', 'Lovable'];
    await v.start();
    await v.cancel();
    expect(args, [
      null,
      {
        'hotwords': ['Dify', 'Lovable']
      }
    ]);
  });

  test('loadEngine takes the wait and the hints native reports, and hands it the local dir', () async {
    final args = <Object?>[];
    messenger.setMockMethodCallHandler(channel, (c) async {
      args.add(c.arguments);
      return c.method == 'engine'
          ? {'name': 'wx', 'final_wait_ms': 5100, 'denied': '需要麦克风权限', 'unavailable': '没有找到离线语音模型'}
          : null;
    });
    final v = VoiceInput();
    addTearDown(v.dispose);
    expect(v.finalWait, const Duration(seconds: 1));
    await v.loadEngine(localDir: '/d/local');
    expect(args, [
      {'local_dir': '/d/local'}
    ]);
    expect(v.engineName, 'wx');
    expect(v.finalWait, const Duration(milliseconds: 5100));
    expect(v.deniedText, '需要麦克风权限');
    expect(v.unavailableText, '没有找到离线语音模型');
  });

  test('loadEngine keeps the defaults without an answer', () async {
    mock((c) async => null);
    final v = VoiceInput(finalWait: const Duration(milliseconds: 700));
    addTearDown(v.dispose);
    await v.loadEngine();
    expect(v.finalWait, const Duration(milliseconds: 700));
    expect(v.engineName, isNull);
    expect(v.unavailableText, isNull);
    messenger.setMockMethodCallHandler(channel, (c) async => throw PlatformException(code: 'x'));
    await v.loadEngine();
    expect(v.finalWait, const Duration(milliseconds: 700));
  });

  test('native log lines reach onLog, even while idle', () async {
    final v = VoiceInput();
    addTearDown(v.dispose);
    final lines = <String>[];
    v.onLog = lines.add;
    await v.handle(const MethodCall('log', {'line': 'voice: model loaded in 5ms'}));
    expect(lines, ['voice: model loaded in 5ms']);
  });

  test('engineStatus: null until asked, then what native says', () async {
    mock((c) async => c.method == 'status'
        ? {'engine': 'apple', 'model': 'missing', 'size': 98000000}
        : null);
    final v = VoiceInput();
    addTearDown(v.dispose);
    expect(v.engineStatus.value, isNull);
    await v.refreshStatus();
    final s = v.engineStatus.value!;
    expect((s.engine, s.model, s.size, s.canDownload), ('apple', 'missing', 98000000, true));
  });

  test('a native status event updates engineStatus, even while idle', () async {
    final v = VoiceInput();
    addTearDown(v.dispose);
    await v.handle(const MethodCall('status',
        {'engine': 'apple', 'model': 'downloading', 'received': 49000000, 'total': 98000000, 'size': 98000000}));
    final s = v.engineStatus.value!;
    expect(s.model, 'downloading');
    expect(s.fraction, 0.5);
    expect(s.canDownload, isFalse);
    await v.handle(const MethodCall('status', {'engine': 'wx', 'model': 'ready'}));
    expect(v.engineStatus.value!.engine, 'wx');
    // A map without an engine is not a status.
    await v.handle(const MethodCall('status', {'model': 'ready'}));
    expect(v.engineStatus.value!.engine, 'wx');
  });

  test('downloadModel asks native, then refreshes', () async {
    mock((c) async => c.method == 'status' ? {'engine': 'apple', 'model': 'downloading'} : null);
    final v = VoiceInput();
    addTearDown(v.dispose);
    await v.downloadModel();
    expect(calls, ['download', 'status']);
    expect(v.engineStatus.value!.model, 'downloading');
  });

  test('an old native without status leaves engineStatus null', () async {
    mock((c) async => throw MissingPluginException());
    final v = VoiceInput();
    addTearDown(v.dispose);
    await v.refreshStatus();
    await v.downloadModel();
    expect(v.engineStatus.value, isNull);
  });

  test('VoiceEngineStatus.fromMap', () {
    expect(VoiceEngineStatus.fromMap(null), isNull);
    expect(VoiceEngineStatus.fromMap({'engine': 3}), isNull);
    final s = VoiceEngineStatus.fromMap({'engine': 'wx', 'model': 'failed', 'error': 'wifi'})!;
    expect((s.model, s.error, s.canDownload, s.fraction), ('failed', 'wifi', true, null));
    expect(VoiceEngineStatus.fromMap({'engine': 'system'})!.model, isNull);
  });

  test('start ok -> listening; partials update text', () async {
    mock(ok);
    final v = VoiceInput();
    addTearDown(v.dispose);
    expect(await v.start(), VoiceStart.ok);
    expect(v.phase, VoicePhase.listening);
    await v.handle(const MethodCall('partial', {'text': '你'}));
    expect(v.text, '你');
  });

  test('stop resolves with the final text', () async {
    mock(ok);
    final v = VoiceInput();
    addTearDown(v.dispose);
    await v.start();
    final f = v.stop();
    await Future<void>.delayed(Duration.zero);
    expect(calls, ['start', 'stop']);
    expect(v.phase, VoicePhase.finishing);
    await v.handle(const MethodCall('final', {'text': '你好'}));
    expect(await f, '你好');
    expect(v.phase, VoicePhase.idle);
  });

  test('stop falls back to the last partial after 1 s', () {
    fakeAsync((fa) {
      mock(ok);
      final v = VoiceInput();
      v.start();
      fa.flushMicrotasks();
      v.handle(const MethodCall('partial', {'text': '你好'}));
      String? got;
      v.stop().then((t) => got = t);
      fa.flushMicrotasks();
      expect(got, isNull);
      fa.elapse(const Duration(seconds: 1));
      expect(got, '你好');
      expect(v.phase, VoicePhase.idle);
      v.dispose();
    });
  });

  test('cancel clears and calls native cancel', () async {
    mock(ok);
    final v = VoiceInput();
    addTearDown(v.dispose);
    await v.start();
    await v.handle(const MethodCall('partial', {'text': '你'}));
    await v.cancel();
    expect(calls, ['start', 'cancel']);
    expect(v.text, '');
    expect(v.phase, VoicePhase.idle);
  });

  test('5 minutes fires onMaxLength once, not at the old 60 s', () {
    fakeAsync((fa) {
      mock(ok);
      final v = VoiceInput();
      var n = 0;
      v.onMaxLength = () => n++;
      v.start();
      fa.flushMicrotasks();
      fa.elapse(const Duration(seconds: 61));
      expect(n, 0);
      fa.elapse(const Duration(minutes: 3, seconds: 58)); // 4:59 in total
      expect(n, 0);
      fa.elapse(const Duration(minutes: 3));
      expect(n, 1);
      v.dispose();
    });
  });

  test('error goes idle and reports the code', () async {
    mock(ok);
    final v = VoiceInput();
    addTearDown(v.dispose);
    String? code;
    v.onError = (c) => code = c;
    await v.start();
    await v.handle(const MethodCall('error', {'code': 'interrupted'}));
    expect(code, 'interrupted');
    expect(v.phase, VoicePhase.idle);
  });

  test('a stop before start answers cancels and gives empty text', () async {
    final gate = Completer<Object?>();
    mock((c) => c.method == 'start' ? gate.future : Future.value(null));
    final v = VoiceInput();
    addTearDown(v.dispose);
    final s = v.start();
    await Future<void>.delayed(Duration.zero);
    expect(v.phase, VoicePhase.starting);
    final f = v.stop();
    gate.complete('ok');
    // Aborted: silent, whatever native answered.
    expect(await s, VoiceStart.cancelled);
    expect(await f, '');
    expect(calls, ['start', 'cancel']);
    expect(v.phase, VoicePhase.idle);
  });

  test('a late final, partial or level from the last run while starting is not used by the next stop', () async {
    final gate = Completer<Object?>();
    mock((c) => c.method == 'start' ? gate.future : Future.value(null));
    final v = VoiceInput();
    addTearDown(v.dispose);
    final s = v.start();
    await Future<void>.delayed(Duration.zero);
    expect(v.phase, VoicePhase.starting);
    await v.handle(const MethodCall('final', {'text': '旧的'}));
    await v.handle(const MethodCall('partial', {'text': '旧'}));
    await v.handle(const MethodCall('level', {'value': .5}));
    expect(v.text, '');
    expect(v.level.value, 0);
    gate.complete('ok');
    expect(await s, VoiceStart.ok);
    final f = v.stop();
    await Future<void>.delayed(Duration.zero);
    expect(calls, ['start', 'stop']);
    expect(v.phase, VoicePhase.finishing);
    await v.handle(const MethodCall('final', {'text': '新的'}));
    expect(await f, '新的');
  });

  test('cancel while starting calls native cancel at once, before start answers', () async {
    final gate = Completer<Object?>();
    mock((c) => c.method == 'start' ? gate.future : Future.value(null));
    final v = VoiceInput();
    addTearDown(v.dispose);
    final s = v.start();
    await Future<void>.delayed(Duration.zero);
    await v.cancel();
    expect(calls, ['start', 'cancel']);
    expect(gate.isCompleted, isFalse);
    gate.complete('cancelled');
    expect(await s, VoiceStart.cancelled);
    expect(calls, ['start', 'cancel']);
    expect(v.phase, VoicePhase.idle);
  });

  test('stop while starting also calls native cancel at once', () async {
    final gate = Completer<Object?>();
    mock((c) => c.method == 'start' ? gate.future : Future.value(null));
    final v = VoiceInput();
    addTearDown(v.dispose);
    final s = v.start();
    await Future<void>.delayed(Duration.zero);
    final f = v.stop();
    await Future<void>.delayed(Duration.zero);
    expect(calls, ['start', 'cancel']);
    gate.complete('unavailable');
    expect(await s, VoiceStart.cancelled);
    expect(await f, '');
  });

  test('start reply cancelled (overtaken natively) is a silent cancelled', () async {
    mock((c) async => c.method == 'start' ? 'cancelled' : null);
    final v = VoiceInput();
    addTearDown(v.dispose);
    expect(await v.start(), VoiceStart.cancelled);
    expect(v.phase, VoicePhase.idle);
  });

  test('level follows native level while listening, clamped to 0..1', () async {
    mock(ok);
    final v = VoiceInput();
    addTearDown(v.dispose);
    await v.start();
    await v.handle(const MethodCall('level', {'value': .4}));
    expect(v.level.value, .4);
    await v.handle(const MethodCall('level', {'value': 1.7}));
    expect(v.level.value, 1.0);
    await v.handle(const MethodCall('level', {'value': -1}));
    expect(v.level.value, 0.0);
  });

  test('level is 0 and ignored when not listening', () async {
    mock(ok);
    final v = VoiceInput();
    addTearDown(v.dispose);
    await v.handle(const MethodCall('level', {'value': .5}));
    expect(v.level.value, 0);
    await v.start();
    await v.handle(const MethodCall('level', {'value': .5}));
    expect(v.level.value, .5);
    await v.cancel();
    expect(v.level.value, 0);
  });

  test('a final while listening makes stop return it at once', () {
    fakeAsync((fa) {
      mock(ok);
      final v = VoiceInput();
      v.start();
      fa.flushMicrotasks();
      v.handle(const MethodCall('final', {'text': '好'}));
      String? got;
      v.stop().then((t) => got = t);
      fa.flushMicrotasks();
      expect(got, '好');
      expect(v.phase, VoicePhase.idle);
      v.dispose();
    });
  });

  test('start maps replies', () async {
    for (final e in {
      'asked': VoiceStart.asked,
      'denied': VoiceStart.denied,
      'preparing': VoiceStart.preparing,
      'weird': VoiceStart.unavailable,
    }.entries) {
      mock((c) async => e.key);
      final v = VoiceInput();
      expect(await v.start(), e.value, reason: e.key);
      expect(v.phase, VoicePhase.idle);
      v.dispose();
    }
    mock((c) async => throw PlatformException(code: 'x'));
    final v = VoiceInput();
    expect(await v.start(), VoiceStart.unavailable);
    expect(v.phase, VoicePhase.idle);
    v.dispose();
  });
  test('timing arrives before final and is kept', () async {
    mock(ok);
    final v = VoiceInput();
    addTearDown(v.dispose);
    await v.start();
    expect(v.lastTiming, isNull);
    final f = v.stop();
    await Future<void>.delayed(Duration.zero);
    await v.handle(const MethodCall('timing', {'first_partial_ms': 420, 'final_ms': 310}));
    await v.handle(const MethodCall('final', {'text': '你好'}));
    expect(await f, '你好');
    expect(v.lastTiming?.firstPartialMs, 420);
    expect(v.lastTiming?.finalMs, 310);
  });

  test('timing may carry nulls, and is dropped while idle', () async {
    mock(ok);
    final v = VoiceInput();
    addTearDown(v.dispose);
    await v.handle(const MethodCall('timing', {'first_partial_ms': 1, 'final_ms': 2}));
    expect(v.lastTiming, isNull);
    await v.start();
    await v.handle(const MethodCall('timing', {'first_partial_ms': null, 'final_ms': 90}));
    expect(v.lastTiming?.firstPartialMs, isNull);
    expect(v.lastTiming?.finalMs, 90);
  });

  test('a new start clears lastTiming', () async {
    mock(ok);
    final v = VoiceInput();
    addTearDown(v.dispose);
    await v.start();
    await v.handle(const MethodCall('timing', {'first_partial_ms': 420, 'final_ms': 310}));
    await v.handle(const MethodCall('final', {'text': '你好'}));
    expect(await v.stop(), '你好');
    expect(v.lastTiming, isNotNull);
    await v.start();
    expect(v.lastTiming, isNull);
  });

  group('voiceAvailable', () {
    const speech = MethodChannel('test/speech');
    tearDown(() => messenger.setMockMethodCallHandler(speech, null));

    test('voiceAvailable is what the channel says', () async {
      final asked = <String>[];
      messenger.setMockMethodCallHandler(speech, (c) async {
        asked.add(c.method);
        return true;
      });
      expect(await voiceAvailable(speech), isTrue);
      messenger.setMockMethodCallHandler(speech, (c) async => false);
      expect(await voiceAvailable(speech), isFalse);
      expect(asked, ['available']);
    });

    test('voiceAvailable is false on an error, a null or no implementation', () async {
      messenger.setMockMethodCallHandler(speech, (c) async => throw PlatformException(code: 'x'));
      expect(await voiceAvailable(speech), isFalse);
      messenger.setMockMethodCallHandler(speech, (c) async => null);
      expect(await voiceAvailable(speech), isFalse);
      messenger.setMockMethodCallHandler(speech, null); // MissingPluginException
      expect(await voiceAvailable(speech), isFalse);
    });
  });
  group('ready and the tail (voice-ready design 2026-12-02)', () {
    Future<void> levels(VoiceInput v, List<double> xs) async {
      for (final x in xs) {
        await v.handle(MethodCall('level', {'value': x}));
      }
    }

    test('ready turns true at the first level after ok, once a press, and says how long it took', () async {
      mock(ok);
      final v = VoiceInput();
      addTearDown(v.dispose);
      var fired = 0;
      v.onReady = () => fired++;
      await v.start();
      expect(v.ready, isFalse);
      expect(v.lastReady, isNull);
      await levels(v, [0.1, 0.2]);
      expect(v.ready, isTrue);
      expect(fired, 1);
      expect(v.lastReady!.fallback, isFalse);
      expect(v.lastReady!.ms, greaterThanOrEqualTo(0));
      await v.cancel();
      await v.start();
      expect(v.ready, isFalse, reason: 'each press starts not ready');
      expect(v.lastReady, isNull);
      await v.cancel();
    });

    test('words count as audio; an empty partial does not', () async {
      mock(ok);
      final v = VoiceInput();
      addTearDown(v.dispose);
      await v.start();
      await v.handle(const MethodCall('partial', {'text': ''}));
      expect(v.ready, isFalse);
      await v.handle(const MethodCall('partial', {'text': '好'}));
      expect(v.ready, isTrue);
      await v.cancel();
    });

    test('no sign of audio for readyFallback: ready anyway, marked as the fallback', () {
      fakeAsync((fa) {
        mock(ok);
        final v = VoiceInput(readyFallback: const Duration(milliseconds: 1500));
        unawaited(v.start());
        fa.flushMicrotasks();
        fa.elapse(const Duration(milliseconds: 1400));
        expect(v.ready, isFalse);
        fa.elapse(const Duration(milliseconds: 200));
        expect(v.ready, isTrue);
        expect(v.lastReady!.fallback, isTrue);
        unawaited(v.cancel());
        fa.flushMicrotasks();
        v.dispose();
      });
    });

    test('released mid-word: native stop comes tailFor later, and the final still settles the stop', () {
      fakeAsync((fa) {
        mock(ok);
        final v = VoiceInput(tailFor: const Duration(milliseconds: 300));
        unawaited(v.start());
        fa.flushMicrotasks();
        unawaited(levels(v, [0.05, 0.6, 0.7, 0.65]));
        fa.flushMicrotasks();
        expect(v.speaking, isTrue);
        String? got;
        unawaited(v.stop().then((t) => got = t));
        fa.flushMicrotasks();
        expect(v.phase, VoicePhase.finishing);
        expect(calls, isNot(contains('stop')));
        fa.elapse(const Duration(milliseconds: 299));
        expect(calls, isNot(contains('stop')));
        fa.elapse(const Duration(milliseconds: 1));
        expect(calls, contains('stop'));
        unawaited(v.handle(const MethodCall('final', {'text': '好的'})));
        fa.flushMicrotasks();
        expect(got, '好的');
        expect(v.lastTail, const Duration(milliseconds: 300));
        v.dispose();
      });
    });

    test('released after the words ended: native stop at once, no tail', () async {
      mock(ok);
      final v = VoiceInput();
      addTearDown(v.dispose);
      await v.start();
      await levels(v, [0.05, 0.7, 0.6, 0.1, 0.06, 0.05]);
      expect(v.speaking, isFalse);
      final done = v.stop();
      await Future<void>.delayed(Duration.zero);
      expect(calls, contains('stop'));
      await v.handle(const MethodCall('final', {'text': '好的'}));
      expect(await done, '好的');
      expect(v.lastTail, Duration.zero);
    });

    test('a level that never rises is not speech', () async {
      mock(ok);
      final v = VoiceInput();
      addTearDown(v.dispose);
      await v.start();
      await levels(v, [0.3, 0.38, 0.35]);
      expect(v.speaking, isFalse, reason: 'range under 0.15');
      await v.cancel();
    });

    test('a cancel during the tail: native never gets the stop, and the stop settles empty', () {
      fakeAsync((fa) {
        mock(ok);
        final v = VoiceInput(tailFor: const Duration(milliseconds: 300));
        unawaited(v.start());
        fa.flushMicrotasks();
        unawaited(levels(v, [0.05, 0.7, 0.7]));
        fa.flushMicrotasks();
        String? got;
        unawaited(v.stop().then((t) => got = t));
        fa.flushMicrotasks();
        unawaited(v.cancel());
        fa.flushMicrotasks();
        expect(got, '');
        fa.elapse(const Duration(milliseconds: 400));
        expect(calls, isNot(contains('stop')));
        expect(v.phase, VoicePhase.idle);
        v.dispose();
      });
    });
  });
}
