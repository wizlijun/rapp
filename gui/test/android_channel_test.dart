import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_channel.dart';
import 'package:rapp/mobile_channel.dart';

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

  test('hardwareKeyboardAttached: the answer, or false without a plugin', () async {
    m.setMockMethodCallHandler(channel, null);
    expect(await ch.hardwareKeyboardAttached(), isFalse);
    m.setMockMethodCallHandler(channel, (c) async => c.method == 'hardwareKeyboard' ? true : null);
    expect(await ch.hardwareKeyboardAttached(), isTrue);
  });

  test('net asks the platform, parses blocked state, and falls back to ok without a handler', () async {
    // Default setUp mock returns null -> falls back to ok=true, blocked=false.
    final fallback = await ch.net();
    expect(fallback.ok, isTrue);
    expect(fallback.blocked, isFalse);
    expect(calls.map((c) => c.$1), ['net']);

    // MissingPluginException -> falls back to ok=true, blocked=false.
    m.setMockMethodCallHandler(channel, null);
    final missing = await ch.net();
    expect(missing.ok, isTrue);
    expect(missing.blocked, isFalse);

    // OEM firewall / revoked per-app network -> blocked=true.
    m.setMockMethodCallHandler(
      channel,
      (c) async => c.method == 'net'
          ? {'ok': false, 'status': 0, 'error': 'SocketException: Permission denied', 'blocked': true}
          : null,
    );
    final blocked = await ch.net();
    expect(blocked.ok, isFalse);
    expect(blocked.blocked, isTrue);
    expect(blocked.error, contains('Permission denied'));

    // Timeout on LAN-only Wi-Fi -> ok=false, blocked=false (lets hub try LAN/relay).
    m.setMockMethodCallHandler(
      channel,
      (c) async => c.method == 'net'
          ? {'ok': false, 'status': 0, 'error': 'SocketTimeoutException: timeout', 'blocked': false}
          : null,
    );
    final timeout = await ch.net();
    expect(timeout.ok, isFalse);
    expect(timeout.blocked, isFalse);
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

  test('sessionActive goes over the channel (edge gestures); the background calls stay on the Dart side', () async {
    await ch.sessionActive(true);
    await ch.beginBackground();
    await ch.endBackground();
    expect(calls.map((c) => [c.$1, c.$2]), [
      ['sessionActive', {'on': true}],
    ]);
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

  test('web page calls go over the channel; shareUrl is a system screen; webState is a page event', () async {
    final events = <String>[];
    final pages = <PageEvent>[];
    ch.events.listen(events.add);
    ch.pageEvents.listen(pages.add);
    await ch.pageBack('w1');
    await ch.pageForward('w1');
    expect(ch.systemUiActive, isFalse);
    await ch.shareUrl('https://e.test');
    await ch.clearWebData();
    expect(calls.map((c) => [c.$1, c.$2]), [
      ['pageBack', {'id': 'w1'}],
      ['pageForward', {'id': 'w1'}],
      ['shareUrl', {'url': 'https://e.test'}],
      ['clearWebData', null],
    ]);
    expect(ch.systemUiActive, isTrue);
    await m.handlePlatformMessage(
      channel.name,
      channel.codec.encodeMethodCall(const MethodCall('webState', {'id': 'w1', 'url': 'https://e.test/', 'canBack': true, 'canForward': false})),
      (_) {},
    );
    await pumpEventQueue();
    expect(pages.single, isA<WebState>());
    expect(events, isEmpty);
  });

  test('webKeepsLogin: the answer; false when null or without a plugin', () async {
    expect(await ch.webKeepsLogin(), isFalse);
    m.setMockMethodCallHandler(channel, (c) async => c.method == 'webKeepsLogin' ? true : null);
    expect(await ch.webKeepsLogin(), isTrue);
    m.setMockMethodCallHandler(channel, null);
    expect(await ch.webKeepsLogin(), isFalse);
  });

  test('a web page is a part of the app; what it opens is not', () async {
    final events = <String>[];
    ch.events.listen(events.add);
    await ch.openHtml('/data/f/rapp/files/from/1/w/a.html');
    await ch.openHtml('/b.html', note: '以前取的');
    expect(calls.map((c) => [c.$1, c.$2]), [
      ['openHtml', {'path': '/data/f/rapp/files/from/1/w/a.html'}],
      ['openHtml', {'path': '/b.html', 'note': '以前取的'}],
    ]);
    expect(ch.systemUiActive, isFalse);
    await m.handlePlatformMessage(channel.name, channel.codec.encodeMethodCall(const MethodCall('systemUi')), (_) {});
    await pumpEventQueue();
    expect(ch.systemUiActive, isTrue, reason: 'the share sheet or the browser is up: the sessions are kept');
    expect(events, isEmpty);
  });

  test('pickFiles goes over the channel; null from the platform is []', () async {
    expect(await ch.pickFiles(), isEmpty);
    expect(calls.map((c) => c.$1), ['pickFiles']);
  });

  group('install', () {
    // Runs after the file's own setUp (which resets `calls` and builds `ch`); only the answers change.
    setUp(() => m.setMockMethodCallHandler(channel, (c) async {
          calls.add((c.method, c.arguments));
          return switch (c.method) { 'canInstall' => true, 'versionCode' => 9001, _ => null };
        }));

    test('canInstall, versionCode and updateTestUrl ask the platform', () async {
      expect(await ch.canInstall(), isTrue);
      expect(await ch.versionCode(), 9001);
      expect(await ch.updateTestUrl(), isNull);
      expect(calls.map((c) => c.$1), ['canInstall', 'versionCode', 'updateTestUrl']);
    });

    test('installApk sends the path and holds the system UI', () async {
      expect(ch.systemUiActive, isFalse);
      await ch.installApk('/c/update/rapp-0.0.2.apk');
      expect(calls.map((c) => [c.$1, c.$2]), [
        ['installApk', {'path': '/c/update/rapp-0.0.2.apk'}],
      ]);
      expect(ch.systemUiActive, isTrue, reason: 'held for 2 minutes after the call returns');
    });

    test('openInstallSettings goes over the channel and holds the system UI', () async {
      expect(ch.systemUiActive, isFalse);
      await ch.openInstallSettings();
      expect(calls.map((c) => [c.$1, c.$2]), [
        ['openInstallSettings', null],
      ]);
      expect(ch.systemUiActive, isTrue);
    });
  });

  test('installResult from the platform arrives on installResults, not on events', () async {
    final results = <InstallResult>[], events = <String>[];
    ch.installResults.listen(results.add);
    ch.events.listen(events.add);
    await m.handlePlatformMessage(
      channel.name,
      channel.codec.encodeMethodCall(const MethodCall('installResult', {'status': 3, 'message': 'INSTALL_FAILED_ABORTED'})),
      (_) {},
    );
    await m.handlePlatformMessage(channel.name, channel.codec.encodeMethodCall(const MethodCall('pathChanged')), (_) {});
    await pumpEventQueue();
    expect(results.single.outcome, InstallOutcome.cancelled);
    expect(results.single.message, 'INSTALL_FAILED_ABORTED');
    expect(events, ['pathChanged']);
  });

  test('InstallResult.fromMap: 0 success, 3 cancelled, anything else failed', () {
    expect(InstallResult.fromMap({'status': 0}).outcome, InstallOutcome.success);
    expect(InstallResult.fromMap({'status': 3}).outcome, InstallOutcome.cancelled);
    expect(InstallResult.fromMap({'status': 4, 'message': 'x'}).outcome, InstallOutcome.failed);
    expect(InstallResult.fromMap({}).outcome, InstallOutcome.failed);
  });
}
