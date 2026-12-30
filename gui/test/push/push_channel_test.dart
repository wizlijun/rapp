import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_channel.dart';
import 'package:rapp/ios_channel.dart';
import 'package:rapp/push/push_native.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  const codec = StandardMethodCodec();

  /// The runner calling [method] on [channel]: what Dart answered.
  Future<Object?> fromNative(MethodChannel channel, String method, Object? args) {
    final done = Completer<Object?>();
    m.handlePlatformMessage(channel.name, codec.encodeMethodCall(MethodCall(method, args)), (reply) {
      done.complete(reply == null ? null : codec.decodeEnvelope(reply));
    });
    return done.future;
  }

  test('iOS: a tap reaches pushTaps and is answered true; nobody listening yet: false, the runner keeps it', () async {
    const channel = MethodChannel('test/ios-push');
    final ios = IosChannel(channel);
    ios.events; // the handler is set, as BackgroundWatch does at start
    expect(await fromNative(channel, 'pushTap', {'r': 'R1'}), false);
    final got = <Map<String, Object?>>[];
    final sub = ios.pushTaps.listen(got.add);
    addTearDown(sub.cancel);
    expect(await fromNative(channel, 'pushTap', {'r': 'R2'}), true);
    await Future<void>.delayed(Duration.zero);
    expect(got, [
      {'r': 'R2'},
    ]);
  });

  test('Android: alertsTap the same way', () async {
    const channel = MethodChannel('test/android-push');
    final a = AndroidChannel(channel);
    final got = <Map<String, Object?>>[];
    final sub = a.pushTaps.listen(got.add);
    addTearDown(sub.cancel);
    expect(await fromNative(channel, 'alertsTap', {'id': '111', 'term': 't-1'}), true);
    await Future<void>.delayed(Duration.zero);
    expect(got, [
      {'id': '111', 'term': 't-1'},
    ]);
  });

  group('ChannelPushNative', () {
    const channel = MethodChannel('test/push-native');
    final calls = <MethodCall>[];
    late Object? Function(MethodCall c) answer;
    setUp(() {
      calls.clear();
      answer = (_) => null;
      m.setMockMethodCallHandler(channel, (c) async {
        calls.add(c);
        return answer(c);
      });
    });
    tearDown(() => m.setMockMethodCallHandler(channel, null));

    test('iOS: the token and its environment; no entitlement is said so', () async {
      final n = ChannelPushNative(ios: true, channel: channel, taps: const Stream.empty());
      answer = (c) => c.method == 'pushAllow' ? true : {'token': 'ab01', 'env': 'prod'};
      expect(await n.allow(), isTrue);
      final t = await n.token();
      expect((t.token, t.env), ('ab01', 'prod'));
      answer = (c) => throw PlatformException(code: 'no_entitlement');
      await expectLater(n.token(), throwsA(isA<PushNativeError>().having((e) => e.code, 'code', 'no_entitlement')));
      answer = (c) => throw PlatformException(code: 'other');
      await expectLater(n.token(), throwsA(isA<PushNativeError>().having((e) => e.code, 'code', 'failed')));
      answer = (c) => {'r': 'R0'};
      expect(await n.taken(), {'r': 'R0'});
      expect(calls.map((c) => c.method), ['pushAllow', 'pushToken', 'pushToken', 'pushToken', 'pushTaken']);
    });

    test('iOS: APNs saying nothing is a failure, not a wait forever', () async {
      final n = ChannelPushNative(ios: true, channel: channel, taps: const Stream.empty(), tokenWait: const Duration(milliseconds: 20));
      answer = (c) => Completer<Object?>().future;
      await expectLater(n.token(), throwsA(isA<PushNativeError>().having((e) => e.code, 'code', 'failed')));
    });

    test('Android: the words go with the service and each notification', () async {
      final n = ChannelPushNative(
        ios: false,
        channel: channel,
        taps: const Stream.empty(),
        words: () => AlertWords(
            title: 'rApp',
            watching: (c) => 'watching $c',
            needs: (k) => '$k need you',
            sec: (k) => 'Security check: $k',
            alertsChannel: 'Needs',
            watchChannel: 'Watch',
            secChannel: 'Security check'),
      );
      await n.start(2);
      await n.notify('111', 3, 't-1', 4);
      await n.notifySec(2);
      await n.stop();
      expect(calls.map((c) => [c.method, c.arguments]), [
        ['alertsStart', {'count': 2, 'title': 'rApp', 'text': 'watching 2', 'alertsChannel': 'Needs', 'watchChannel': 'Watch', 'secChannel': 'Security check'}],
        ['alertsNotify', {'id': '111', 'n': 3, 'term': 't-1', 'seq': 4, 'title': 'rApp', 'text': '3 need you', 'alertsChannel': 'Needs'}],
        // Its own notification (not a device's) on its own channel, the count only; a tap gives back `sec`.
        ['alertsNotify', {'id': 'sec', 'n': 2, 'term': 'sec', 'seq': 0, 'title': 'rApp', 'text': 'Security check: 2', 'secChannel': 'Security check'}],
        ['alertsStop', null],
      ]);
    });
  });
}
