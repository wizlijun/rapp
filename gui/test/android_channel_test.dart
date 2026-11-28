import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_channel.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('test/android');
  final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  late List<(String, Object?)> calls;
  late AndroidChannel ch;
  setUp(() {
    calls = [];
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add((c.method, c.arguments));
      return c.method == 'paths' ? {'files': '/data/f', 'cache': '/data/c'} : null;
    });
    ch = AndroidChannel(channel);
  });
  tearDown(() => m.setMockMethodCallHandler(channel, null));

  test('paths gives the data root under filesDir', () async {
    expect((await ch.paths()).dataRoot, '/data/f/rapp');
  });

  test('net is always ok and never asks the platform', () async {
    expect((await ch.net()).ok, isTrue);
    expect(calls, isEmpty);
  });

  test('share, openFile and showDownloads go over the channel', () async {
    await ch.share('/data/f/rapp/logs');
    await ch.openFile('/data/f/rapp/files/transfers/a.txt');
    await ch.showDownloads();
    expect(calls.map((c) => [c.$1, c.$2]), [
      ['share', {'path': '/data/f/rapp/logs'}],
      ['openFile', {'path': '/data/f/rapp/files/transfers/a.txt'}],
      ['showDownloads', null],
    ]);
  });

  test('clipboardRead and clipboardWrite go over the channel', () async {
    final png = Uint8List.fromList([1, 2]);
    expect(await ch.clipboardRead(), isNull);
    expect(await ch.clipboardWrite(png), isFalse, reason: 'null from the platform is false');
    expect(calls.map((c) => c.$1), ['clipboardRead', 'clipboardWrite']);
    expect((calls[1].$2 as Map)['bytes'], png);
  });

  test('keepAwake, fullscreen, openUrl and moveToBack go over the channel', () async {
    await ch.keepAwake(true);
    await ch.fullscreen(false);
    await ch.openUrl('https://a');
    await ch.moveToBack();
    expect(calls.map((c) => [c.$1, c.$2]), [
      ['keepAwake', {'on': true}],
      ['fullscreen', {'on': false}],
      ['openUrl', {'url': 'https://a'}],
      ['moveToBack', null],
    ]);
  });

  test('sessionActive and the background calls stay on the Dart side', () async {
    await ch.sessionActive(true);
    await ch.beginBackground();
    await ch.endBackground();
    expect(calls, isEmpty);
  });

  test('pathChanged from the platform arrives on events', () async {
    final first = ch.events.first;
    await m.handlePlatformMessage(
      channel.name,
      channel.codec.encodeMethodCall(const MethodCall('pathChanged')),
      (_) {},
    );
    expect(await first, 'pathChanged');
  });

  test('pickFiles goes over the channel; null from the platform is []', () async {
    expect(await ch.pickFiles(), isEmpty);
    expect(calls.map((c) => c.$1), ['pickFiles']);
  });
}
