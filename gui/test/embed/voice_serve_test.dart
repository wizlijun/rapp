// rapp-voice: the app's side of `rapp voice`, with a fake recogniser behind the `rapp/speech` channel.
import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/voice_input.dart';
import 'package:rapp/embed/voice_serve.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('rapp/speech');
  final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  late List<MethodCall> calls;
  late String startReply;

  setUp(() {
    calls = [];
    startReply = 'ok';
    messenger.setMockMethodCallHandler(channel, (c) async {
      calls.add(c);
      return switch (c.method) {
        'start' => startReply,
        _ => null,
      };
    });
  });
  tearDown(() => messenger.setMockMethodCallHandler(channel, null));

  Future<void> settle() => Future<void>.delayed(Duration.zero);

  /// A [VoiceServe] for [v], and what it answered.
  (VoiceServe, List<Map<String, Object?>>) serve(VoiceInput? v) {
    final sent = <Map<String, Object?>>[];
    return (VoiceServe(voice: () => v), sent);
  }

  test('a recording: started, the words as they come, then the final on stop', () async {
    final v = VoiceInput(finalWait: const Duration(seconds: 5))..engineName = 'xasr';
    addTearDown(v.dispose);
    final (s, sent) = serve(v);
    s.op({'op': 'start', 'id': 'v00aa11bb', 'max_ms': 60000}, sent.add);
    await settle();
    expect(calls.single.method, 'start');
    expect(calls.single.arguments, {'background': true}, reason: "rApp's window need not be in front");
    expect(sent, [
      {'id': 'v00aa11bb', 'ev': 'started', 'engine': 'xasr'}
    ]);
    expect(s.live, 'v00aa11bb');
    await v.handle(const MethodCall('partial', {'text': '今天'}));
    await v.handle(const MethodCall('level', {'value': 0.4}));
    await v.handle(const MethodCall('partial', {'text': '今天天气'}));
    expect(sent.skip(1), [
      {'id': 'v00aa11bb', 'ev': 'partial', 'text': '今天'},
      {'id': 'v00aa11bb', 'ev': 'partial', 'text': '今天天气'},
    ]);
    // Another number's stop is not this one's.
    s.op({'op': 'stop', 'id': 'v00000000'}, sent.add);
    await settle();
    expect(calls.map((c) => c.method), ['start']);
    s.op({'op': 'stop', 'id': 'v00aa11bb'}, sent.add);
    await settle();
    expect(calls.map((c) => c.method), ['start', 'stop']);
    await v.handle(const MethodCall('final', {'text': '今天天气不错'}));
    await settle();
    expect(sent.last, {'id': 'v00aa11bb', 'ev': 'final', 'text': '今天天气不错'});
    expect(sent.length, 4);
    expect(s.live, isNull);
    expect(v.onError, isNull);
    expect(v.onMaxLength, isNull);
  });

  test('refused: 内置语音输入 off, a hold already on, the system saying no', () async {
    final (off, sentOff) = serve(null);
    off.op({'op': 'start', 'id': 'v00000001'}, sentOff.add);
    await settle();
    expect(sentOff, [
      {'id': 'v00000001', 'ev': 'error', 'error': 'off'}
    ]);

    final v = VoiceInput();
    addTearDown(v.dispose);
    // The 按住说话 button holds it.
    expect(await v.start(), VoiceStart.ok);
    final (s, sent) = serve(v);
    s.op({'op': 'start', 'id': 'v00000002'}, sent.add);
    await settle();
    expect(sent, [
      {'id': 'v00000002', 'ev': 'error', 'error': 'busy'}
    ]);
    await v.cancel();

    for (final (reply, code) in [
      ('denied', 'denied'),
      ('asked', 'asked'),
      ('preparing', 'preparing'),
      ('unavailable', 'unavailable'),
      ('noresponse', 'no_response'),
    ]) {
      startReply = reply;
      sent.clear();
      s.op({'op': 'start', 'id': 'v00000003'}, sent.add);
      await settle();
      expect(sent, [
        {'id': 'v00000003', 'ev': 'error', 'error': code}
      ], reason: reply);
      expect(s.live, isNull);
    }
  });

  test('cancel drops it natively and says nothing more; so does losing the service', () async {
    final v = VoiceInput();
    addTearDown(v.dispose);
    final (s, sent) = serve(v);
    s.op({'op': 'start', 'id': 'v00aa11bb'}, sent.add);
    await settle();
    s.op({'op': 'cancel', 'id': 'v00aa11bb'}, sent.add);
    await settle();
    expect(calls.map((c) => c.method), ['start', 'cancel']);
    await v.handle(const MethodCall('partial', {'text': '晚了'}));
    expect(sent.length, 1, reason: 'only the started line');
    expect(v.phase, VoicePhase.idle);

    s.op({'op': 'start', 'id': 'v00aa11cc'}, sent.add);
    await settle();
    // Another connection's going is not this recording's.
    s.lost((_) {});
    expect(s.live, 'v00aa11cc');
    s.lost(sent.add);
    await settle();
    expect(s.live, isNull);
    expect(calls.map((c) => c.method), ['start', 'cancel', 'start', 'cancel']);
  });

  test('cut off natively: the error goes to the service', () async {
    final v = VoiceInput();
    addTearDown(v.dispose);
    final (s, sent) = serve(v);
    s.op({'op': 'start', 'id': 'v00aa11bb'}, sent.add);
    await settle();
    await v.handle(const MethodCall('partial', {'text': '一半'}));
    await v.handle(const MethodCall('error', {'code': 'interrupted'}));
    expect(sent.last, {'id': 'v00aa11bb', 'ev': 'error', 'error': 'interrupted'});
    expect(s.live, isNull);
    // Free for the next one.
    s.op({'op': 'start', 'id': 'v00aa11cc'}, sent.add);
    await settle();
    expect(sent.last['ev'], 'started');
  });

  test('a cancel while it starts: nothing records', () async {
    final gate = Completer<Object?>();
    messenger.setMockMethodCallHandler(channel, (c) async {
      calls.add(c);
      return c.method == 'start' ? gate.future : null;
    });
    final v = VoiceInput();
    addTearDown(v.dispose);
    final (s, sent) = serve(v);
    s.op({'op': 'start', 'id': 'v00aa11bb'}, sent.add);
    await settle();
    s.op({'op': 'cancel', 'id': 'v00aa11bb'}, sent.add);
    gate.complete('ok');
    await settle();
    await settle();
    expect(sent, isEmpty);
    expect(v.phase, VoicePhase.idle);
    expect(calls.map((c) => c.method), ['start', 'cancel']);
  });
}
