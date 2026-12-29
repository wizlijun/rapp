import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ios_channel.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/ui/fullscreen.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('MobileFullscreen: the channel first, then the state and a change; and back', () async {
    const channel = MethodChannel('test/ios');
    final calls = <MethodCall>[];
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(channel, (c) async {
      calls.add(c);
      return true;
    });
    addTearDown(
        () => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(channel, null));
    final fs = MobileFullscreen(IosChannel(channel));
    final seen = <bool>[];
    final sub = fs.changes.listen(seen.add);
    addTearDown(sub.cancel);
    expect(await fs.isFullScreen(), isFalse);

    await fs.setFullScreen(true);
    await Future<void>.delayed(Duration.zero);
    expect(calls.map((c) => [c.method, c.arguments]), [
      ['fullscreen', {'on': true}],
    ]);
    expect(seen, [true]);
    expect(await fs.isFullScreen(), isTrue);

    await fs.setFullScreen(false);
    await Future<void>.delayed(Duration.zero);
    expect(calls.last.arguments, {'on': false});
    expect(seen, [true, false]);
    expect(await fs.isFullScreen(), isFalse);
  });

  test('hardwareKeyboardAttached: the answer, or false without a plugin', () async {
    const channel = MethodChannel('test/ios-kb');
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    addTearDown(() => m.setMockMethodCallHandler(channel, null));
    expect(await IosChannel(channel).hardwareKeyboardAttached(), isFalse);
    m.setMockMethodCallHandler(channel, (c) async => c.method == 'hardwareKeyboard' ? true : null);
    expect(await IosChannel(channel).hardwareKeyboardAttached(), isTrue);
  });

  test('only "not connected" or explicit blocked=true blocks the boot; a timeout or an HTTP error lets the hub try', () {
    expect(const MobileNet(ok: true, status: 200).blocked, isFalse);
    expect(const MobileNet(ok: false, error: 'Error Domain=NSURLErrorDomain Code=-1009 "offline"').blocked, isTrue);
    expect(const MobileNet(ok: false, error: 'Error Domain=NSURLErrorDomain Code=-1001 "timed out"').blocked, isFalse);
    expect(const MobileNet(ok: false, status: 503).blocked, isFalse);
    expect(const MobileNet(ok: false, error: 'SocketException: EPERM', blocked: true).blocked, isTrue);
    expect(const MobileNet(ok: false, error: 'SocketTimeoutException', blocked: false).blocked, isFalse);
  });

  test('the data root is Application Support/rapp', () {
    expect(const IosPaths('/a/Library/Application Support', '/a/Documents').dataRoot,
        '/a/Library/Application Support/rapp');
  });

  test('open_file_asks_ios_to_preview', () async {
    const channel = MethodChannel('test/ios-open');
    final calls = <(String, Object?)>[];
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add((c.method, (c.arguments as Map)['path']));
      return true;
    });
    addTearDown(() => m.setMockMethodCallHandler(channel, null));
    final ios = IosChannel(channel);
    await ios.openFile('/s/rapp/files/from/1/w/a.md');
    await ios.share('/s/rapp/files/from/1/w/a.sh');
    expect(calls, [
      ('openFile', '/s/rapp/files/from/1/w/a.md'),
      ('share', '/s/rapp/files/from/1/w/a.sh'),
    ]);
  });

  test('web page calls go over the channel; webState is a page event; webKeepsLogin defaults true', () async {
    const channel = MethodChannel('test/ios-web');
    final calls = <(String, Object?)>[];
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add((c.method, c.arguments));
      return null;
    });
    addTearDown(() => m.setMockMethodCallHandler(channel, null));
    final ch = IosChannel(channel);
    final events = <String>[];
    final pages = <PageEvent>[];
    ch.events.listen(events.add);
    ch.pageEvents.listen(pages.add);
    await ch.pageBack('w1');
    await ch.pageForward('w1');
    await ch.shareUrl('https://e.test');
    await ch.clearWebData();
    expect(calls.map((c) => [c.$1, c.$2]), [
      ['pageBack', {'id': 'w1'}],
      ['pageForward', {'id': 'w1'}],
      ['shareUrl', {'url': 'https://e.test'}],
      ['clearWebData', null],
    ]);
    await m.handlePlatformMessage(
      channel.name,
      channel.codec.encodeMethodCall(const MethodCall('webState', {'id': 'w1', 'url': 'https://e.test/', 'canBack': true, 'canForward': false})),
      (_) {},
    );
    await pumpEventQueue();
    expect(pages.single, isA<WebState>());
    expect(events, isEmpty);
    expect(await ch.webKeepsLogin(), isTrue);
  });

  test('idiom: pad or phone from the channel, empty when it says nothing', () async {
    const channel = MethodChannel('test/ios-idiom');
    Object? answer = 'pad';
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    m.setMockMethodCallHandler(channel, (c) async => c.method == 'idiom' ? answer : null);
    addTearDown(() => m.setMockMethodCallHandler(channel, null));
    final ios = IosChannel(channel);
    expect(await ios.idiom(), 'pad');
    answer = null;
    expect(await ios.idiom(), '');
  });

  test('excludeFromBackup sends the path', () async {
    const channel = MethodChannel('test/ios-backup');
    final calls = <MethodCall>[];
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    m.setMockMethodCallHandler(channel, (c) async => calls.add(c));
    addTearDown(() => m.setMockMethodCallHandler(channel, null));
    await IosChannel(channel).excludeFromBackup('/x/char-table');
    expect(calls.map((c) => [c.method, c.arguments]), [
      ['excludeFromBackup', {'path': '/x/char-table'}],
    ]);
  });
}
