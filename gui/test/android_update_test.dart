import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_channel.dart';
import 'package:rapp/android_update.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  // The test binding answers every HttpClient request with 400; these tests talk to a real local server.
  HttpOverrides.global = null;

  const channel = MethodChannel('test/android');
  final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  final apk = List<int>.generate(10000, (i) => i * 7 % 251);
  final apkSha = sha256.convert(apk).toString();

  late Directory tmp;
  late String cacheDir, stateFile;
  late HttpServer server;
  late int port;
  late DateTime clock;
  late bool canInstall;
  late int versionCode;
  late List<String> installCalls;
  late List<String?> stateAtInstall;
  late int openSettingsCalls;
  late Object? installError;
  late Completer<void>? installGate;

  // What the server answers.
  late int manifestHits, apkHits;
  late Future<void> Function(HttpResponse r) onManifest;
  late Future<void> Function(HttpResponse r) onApk;

  String manifest({String version = '0.0.2', bool android = true, String? sha, int? size}) => jsonEncode({
    'version': version,
    'published_at': '2026-11-28T00:00:00Z',
    'notes': '',
    'assets': {
      'macos-arm64': {'url': 'https://example.com/rapp-$version-macos-arm64.zip', 'sha256': 'a' * 64, 'size': 5},
      if (android)
        'android-arm64': {
          'url': 'http://127.0.0.1:$port/rapp-$version-android-arm64.apk',
          'sha256': sha ?? apkSha,
          'size': size ?? apk.length,
        },
    },
  });

  Future<void> Function(HttpResponse) body(String s, {int status = 200}) => (r) async {
    r.statusCode = status;
    r.write(s);
    await r.close();
  };

  Future<void> sendApk(HttpResponse r) async {
    r.contentLength = apk.length;
    r.add(apk);
    await r.close();
  }

  Future<void> emitInstall(int status) async {
    await m.handlePlatformMessage(
      channel.name,
      channel.codec.encodeMethodCall(MethodCall('installResult', {'status': status, 'message': ''})),
      (_) {},
    );
    await pumpEventQueue();
  }

  Future<void> until(bool Function() f) async {
    for (var i = 0; i < 300 && !f(); i++) {
      await Future<void>.delayed(const Duration(milliseconds: 10));
    }
    expect(f(), isTrue);
  }

  Directory updateDir() => Directory('$cacheDir/update');
  List<String> leftovers() =>
      updateDir().existsSync() ? [for (final e in updateDir().listSync()) e.uri.pathSegments.last] : const [];
  Map<String, Object?> stateJson() => jsonDecode(File(stateFile).readAsStringSync()) as Map<String, Object?>;

  late List<String> logged;

  AndroidUpdate updater({Duration stall = const Duration(seconds: 30)}) => AndroidUpdate(
    log: logged.add,
    channel: AndroidChannel(channel),
    cacheDir: cacheDir,
    stateFile: stateFile,
    now: () => clock,
    stallTimeout: stall,
  );

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('rapp-android-update-');
    cacheDir = '${tmp.path}/cache';
    stateFile = '${tmp.path}/data/local/android-update.json';
    clock = DateTime.utc(2026, 11, 28, 8);
    canInstall = true;
    versionCode = 9001;
    installCalls = [];
    logged = [];
    stateAtInstall = [];
    openSettingsCalls = 0;
    installError = null;
    installGate = null;
    manifestHits = 0;
    apkHits = 0;
    server = await HttpServer.bind('127.0.0.1', 0);
    port = server.port;
    onManifest = body(manifest());
    onApk = sendApk;
    server.listen((req) async {
      if (req.uri.path == '/latest.json') {
        manifestHits++;
        await onManifest(req.response);
      } else if (req.uri.path.endsWith('.apk')) {
        apkHits++;
        await onApk(req.response);
      } else {
        req.response.statusCode = 404;
        await req.response.close();
      }
    });
    m.setMockMethodCallHandler(channel, (c) async {
      switch (c.method) {
        case 'version':
          return '0.0.1';
        case 'versionCode':
          return versionCode;
        case 'canInstall':
          return canInstall;
        case 'updateTestUrl':
          return 'http://127.0.0.1:$port/latest.json';
        case 'openInstallSettings':
          openSettingsCalls++;
          return null;
        case 'installApk':
          installCalls.add((c.arguments as Map)['path'] as String);
          final f = File(stateFile);
          stateAtInstall.add(f.existsSync() ? f.readAsStringSync() : null);
          await installGate?.future;
          final e = installError;
          if (e != null) throw e;
          return null;
      }
      return null;
    });
  });

  tearDown(() async {
    m.setMockMethodCallHandler(channel, null);
    await server.close(force: true);
    tmp.deleteSync(recursive: true);
  });

  /// Started, checked, downloaded: ready (or needsPermission).
  Future<AndroidUpdate> downloaded() async {
    final u = updater();
    addTearDown(u.dispose);
    await u.start();
    expect(u.status.state, AndroidUpdateState.available);
    await u.run(AndroidUpdateAction.update);
    return u;
  }

  group('manifest', () {
    test('parseAndroidManifest reads the android-arm64 item', () {
      final r = parseAndroidManifest(
        jsonEncode({
          'version': '0.15.80',
          'assets': {
            'macos-arm64': {'url': 'https://a/m.zip', 'sha256': 'b' * 64, 'size': 1},
            'android-arm64': {'url': 'https://a/rapp-0.15.80-android-arm64.apk', 'sha256': 'c' * 64, 'size': 42},
          },
        }),
      )!;
      expect(r.version, '0.15.80');
      expect(r.url, 'https://a/rapp-0.15.80-android-arm64.apk');
      expect(r.sha256, 'c' * 64);
      expect(r.size, 42);
    });

    test('no android-arm64 item is null', () {
      expect(
        parseAndroidManifest(
          jsonEncode({
            'version': '0.15.80',
            'assets': {
              'macos-arm64': {'url': 'https://a/m.zip', 'sha256': 'b' * 64, 'size': 1},
            },
          }),
        ),
        isNull,
      );
    });

    String withUrl(String url) => jsonEncode({
      'version': '0.0.2',
      'assets': {
        'android-arm64': {'url': url, 'sha256': 'c' * 64, 'size': 1},
      },
    });

    test('http asset url is refused unless local http is allowed, and then only 127.0.0.1', () {
      expect(() => parseAndroidManifest(withUrl('http://127.0.0.1:1/a.apk')), throwsFormatException);
      expect(parseAndroidManifest(withUrl('http://127.0.0.1:1/a.apk'), allowLocalHttp: true)!.url, 'http://127.0.0.1:1/a.apk');
      expect(() => parseAndroidManifest(withUrl('http://10.0.2.2/a.apk'), allowLocalHttp: true), throwsFormatException);
    });

    test('bad sha256, zero size or a bad version is a FormatException', () {
      String m({String version = '0.0.2', String sha = '', int size = 1}) => jsonEncode({
        'version': version,
        'assets': {
          'android-arm64': {'url': 'https://a/a.apk', 'sha256': sha.isEmpty ? 'c' * 64 : sha, 'size': size},
        },
      });
      expect(parseAndroidManifest(m()), isNotNull);
      expect(() => parseAndroidManifest(m(sha: 'xyz')), throwsFormatException);
      expect(() => parseAndroidManifest(m(size: 0)), throwsFormatException);
      expect(() => parseAndroidManifest(m(version: '0.15')), throwsFormatException);
    });
  });

  group('view', () {
    const rel = AndroidRelease(version: '0.0.2', url: 'https://a/a.apk', sha256: '', size: 12345678);
    AndroidUpdateStatus s(AndroidUpdateState st, {AndroidUpdateFailure? f, int received = 0}) =>
        AndroidUpdateStatus(st, current: '0.0.1', latest: rel, received: received, failure: f);

    test('androidUpdateView: line and buttons for every state', () {
      void row(AndroidUpdateStatus st, String line, List<AndroidUpdateAction> actions) {
        final v = androidUpdateView(st);
        expect(v.line, line);
        expect(v.actions, actions);
      }

      row(const AndroidUpdateStatus(AndroidUpdateState.idle, current: '0.0.1'), '当前 0.0.1', [AndroidUpdateAction.check]);
      row(const AndroidUpdateStatus(AndroidUpdateState.upToDate, current: '0.0.1'), '当前 0.0.1 · 已是最新', [
        AndroidUpdateAction.check,
      ]);
      row(const AndroidUpdateStatus(AndroidUpdateState.checking, current: '0.0.1'), '当前 0.0.1 · 正在检查', []);
      row(s(AndroidUpdateState.available), '当前 0.0.1 · 有新版本 0.0.2（12.3 MB）', [AndroidUpdateAction.update]);
      row(s(AndroidUpdateState.downloading, received: 6172839), '正在下载 0.0.2 · 50%', [AndroidUpdateAction.cancel]);
      row(s(AndroidUpdateState.downloading, received: 5555556), '正在下载 0.0.2 · 45%', [AndroidUpdateAction.cancel]);
      row(s(AndroidUpdateState.needsPermission), '需要允许 rApp 安装应用', [AndroidUpdateAction.openSettings]);
      row(s(AndroidUpdateState.ready), '0.0.2 已下载', [AndroidUpdateAction.install]);
      row(s(AndroidUpdateState.installing), '正在安装 0.0.2', [AndroidUpdateAction.install]);
      row(s(AndroidUpdateState.failed, f: AndroidUpdateFailure.check), '检查失败', [AndroidUpdateAction.retry]);
      row(s(AndroidUpdateState.failed, f: AndroidUpdateFailure.download), '下载失败', [AndroidUpdateAction.retry]);
      row(s(AndroidUpdateState.failed, f: AndroidUpdateFailure.hash), '校验不对', [AndroidUpdateAction.retry]);
      row(s(AndroidUpdateState.failed, f: AndroidUpdateFailure.rejected), '被系统拒绝', [AndroidUpdateAction.retry]);
      for (final st in AndroidUpdateState.values) {
        final line = androidUpdateView(s(st, f: AndroidUpdateFailure.check)).line;
        expect(line.contains('自动安装'), isFalse);
      }
    });

    test('the install note goes with 更新, 去设置 and 安装 only', () {
      for (final st in [
        AndroidUpdateState.available,
        AndroidUpdateState.needsPermission,
        AndroidUpdateState.ready,
        AndroidUpdateState.installing,
      ]) {
        expect(androidUpdateView(s(st)).note, androidInstallNote, reason: '$st');
      }
      for (final st in [
        AndroidUpdateState.idle,
        AndroidUpdateState.upToDate,
        AndroidUpdateState.checking,
        AndroidUpdateState.downloading,
        AndroidUpdateState.failed,
      ]) {
        expect(androidUpdateView(s(st, f: AndroidUpdateFailure.download)).note, isNull, reason: '$st');
      }
    });
  });

  group('check', () {
    test('check with no android item: 已是最新', () async {
      onManifest = body(manifest(android: false));
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(u.status.state, AndroidUpdateState.upToDate);
      expect(androidUpdateView(u.status).line, '当前 0.0.1 · 已是最新');
      expect(u.badge, isFalse);
    });

    test('check finds a newer version: available, and badge is on', () async {
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(u.status.state, AndroidUpdateState.available);
      expect(u.status.latest!.version, '0.0.2');
      expect(u.status.latest!.sha256, apkSha);
      expect(u.badge, isTrue);
      expect(apkHits, 0, reason: 'nothing is downloaded until 更新 is tapped');
    });

    test('same version: 已是最新', () async {
      onManifest = body(manifest(version: '0.0.1'));
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(u.status.state, AndroidUpdateState.upToDate);
      expect(u.badge, isFalse);
    });

    test('check failure: 检查失败; 重试 checks again', () async {
      onManifest = body('no', status: 500);
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(u.status.state, AndroidUpdateState.failed);
      expect(u.status.failure, AndroidUpdateFailure.check);
      expect(androidUpdateView(u.status).line, '检查失败');
      onManifest = body(manifest());
      await u.run(AndroidUpdateAction.retry);
      expect(u.status.state, AndroidUpdateState.available);
      expect(manifestHits, 2);
      expect(apkHits, 0);
    });

    test('resumed checks again only after 20 hours', () async {
      onManifest = body(manifest(android: false));
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(manifestHits, 1);
      clock = clock.add(const Duration(hours: 19));
      await u.resumed();
      expect(manifestHits, 1);
      clock = clock.add(const Duration(hours: 1));
      await u.resumed();
      expect(manifestHits, 2);
    });

    test('start checks even when checked_at is recent', () async {
      File(stateFile)
        ..createSync(recursive: true)
        ..writeAsStringSync(jsonEncode({'checked_at': clock.subtract(const Duration(hours: 1)).toIso8601String()}));
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(manifestHits, 1);
      expect(u.status.state, AndroidUpdateState.available);
      expect(u.badge, isTrue);
    });

    test('resumed does nothing until start has finished, or while checking', () async {
      final release = Completer<void>();
      onManifest = (r) async {
        await release.future;
        r.write(manifest());
        await r.close();
      };
      final u = updater();
      addTearDown(u.dispose);
      final started = u.start();
      await u.resumed();
      await until(() => manifestHits == 1);
      expect(u.status.state, AndroidUpdateState.checking);
      await u.resumed();
      release.complete();
      await started;
      await pumpEventQueue();
      expect(manifestHits, 1);
      expect(u.status.state, AndroidUpdateState.available);
    });

    test('a server that never answers the manifest: 检查失败, and 重试 works again', () async {
      onManifest = (r) => Completer<void>().future; // accepts, never sends headers
      final u = updater(stall: const Duration(milliseconds: 200));
      addTearDown(u.dispose);
      await u.start();
      expect(u.status.state, AndroidUpdateState.failed);
      expect(u.status.failure, AndroidUpdateFailure.check);
      expect(File(stateFile).existsSync(), isFalse, reason: 'checked_at is not written');
      onManifest = body(manifest());
      await u.run(AndroidUpdateAction.retry);
      expect(u.status.state, AndroidUpdateState.available);
    }, timeout: const Timeout(Duration(seconds: 5)));

    test('a failed check does not move checked_at', () async {
      final at = clock.subtract(const Duration(hours: 30));
      File(stateFile)
        ..createSync(recursive: true)
        ..writeAsStringSync(jsonEncode({'checked_at': at.toIso8601String()}));
      onManifest = body('down', status: 503);
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(u.status.failure, AndroidUpdateFailure.check);
      expect(DateTime.parse(stateJson()['checked_at'] as String), at);
      onManifest = body(manifest());
      await u.run(AndroidUpdateAction.retry);
      expect(DateTime.parse(stateJson()['checked_at'] as String), clock);
    });

    test('retry after 校验不对 re-reads the manifest', () async {
      onManifest = body(manifest(sha: '0' * 64));
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      await u.run(AndroidUpdateAction.update);
      expect(u.status.state, AndroidUpdateState.failed);
      expect(u.status.failure, AndroidUpdateFailure.hash);
      final hits = manifestHits;
      onManifest = body(manifest());
      await u.run(AndroidUpdateAction.retry);
      expect(u.status.state, AndroidUpdateState.ready);
      expect(manifestHits, hits + 1);
    });

    test('update re-reads the manifest before downloading', () async {
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(u.status.state, AndroidUpdateState.available);
      onManifest = body(manifest(android: false));
      await u.run(AndroidUpdateAction.update);
      expect(u.status.state, AndroidUpdateState.upToDate);
      expect(manifestHits, 2);
      expect(apkHits, 0);
    });
  });

  group('download', () {
    test('download verifies and becomes ready; without permission it is needsPermission', () async {
      for (final allowed in [true, false]) {
        canInstall = allowed;
        final u = await downloaded();
        expect(u.status.state, allowed ? AndroidUpdateState.ready : AndroidUpdateState.needsPermission);
        expect(u.status.received, apk.length);
        expect(leftovers(), ['rapp-0.0.2.apk']);
        expect(File('$cacheDir/update/rapp-0.0.2.apk').readAsBytesSync(), apk);
        expect(installCalls, isEmpty);
      }
    });

    test('wrong sha256: 校验不对, the file is deleted and installApk is never called', () async {
      onManifest = body(manifest(sha: 'f' * 64));
      final u = await downloaded();
      expect(u.status.state, AndroidUpdateState.failed);
      expect(u.status.failure, AndroidUpdateFailure.hash);
      expect(androidUpdateView(u.status).line, '校验不对');
      expect(leftovers(), isEmpty);
      expect(installCalls, isEmpty);
    });

    test('server sends more bytes than the manifest: 校验不对, reading stops', () async {
      onApk = (r) async {
        r.add([...apk, 0]);
        await r.flush();
        await Completer<void>().future; // never ends
      };
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      await u.run(AndroidUpdateAction.update).timeout(const Duration(seconds: 2));
      expect(u.status.failure, AndroidUpdateFailure.hash);
      expect(leftovers(), isEmpty);
      expect(installCalls, isEmpty);
    }, timeout: const Timeout(Duration(seconds: 10)));

    test('a 404 or a dropped connection: 下载失败, nothing left (404)', () async {
      onApk = (r) async {
        r.statusCode = 404;
        await r.close();
      };
      final u = await downloaded();
      expect(u.status.state, AndroidUpdateState.failed);
      expect(u.status.failure, AndroidUpdateFailure.download);
      expect(androidUpdateView(u.status).line, '下载失败');
      expect(leftovers(), isEmpty);
      expect(installCalls, isEmpty);
    });

    test('a 404 or a dropped connection: 下载失败, nothing left (dropped)', () async {
      onApk = (r) async {
        r.contentLength = apk.length;
        final s = await r.detachSocket();
        s.add(apk.sublist(0, apk.length ~/ 2));
        await s.flush();
        s.destroy();
      };
      final u = await downloaded();
      expect(u.status.state, AndroidUpdateState.failed);
      expect(u.status.failure, AndroidUpdateFailure.download);
      expect(leftovers(), isEmpty);
      expect(installCalls, isEmpty);
    });

    test('a server that never answers the apk request: 下载失败, nothing left', () async {
      onApk = (r) => Completer<void>().future; // accepts, never sends headers
      final u = updater(stall: const Duration(milliseconds: 200));
      addTearDown(u.dispose);
      await u.start();
      await u.run(AndroidUpdateAction.update);
      expect(u.status.state, AndroidUpdateState.failed);
      expect(u.status.failure, AndroidUpdateFailure.download);
      expect(apkHits, 1);
      expect(leftovers(), isEmpty);
      expect(installCalls, isEmpty);
    }, timeout: const Timeout(Duration(seconds: 5)));

    test('cancel while downloading: back to available, nothing left', () async {
      onApk = (r) async {
        r.contentLength = apk.length;
        final s = await r.detachSocket();
        s.add(apk.sublist(0, apk.length ~/ 2));
        await s.flush();
        await Completer<void>().future; // half, then nothing more
      };
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      final running = u.run(AndroidUpdateAction.update);
      await until(() => u.status.state == AndroidUpdateState.downloading && u.status.received == apk.length ~/ 2);
      expect(androidUpdateView(u.status).line, '正在下载 0.0.2 · 50%');
      await u.run(AndroidUpdateAction.cancel);
      await running;
      expect(u.status.state, AndroidUpdateState.available);
      expect(u.status.latest!.version, '0.0.2');
      expect(leftovers(), isEmpty);
      expect(installCalls, isEmpty);
    });
  });

  group('install', () {
    test('install writes the pending record before installApk is called', () async {
      final u = await downloaded();
      await u.run(AndroidUpdateAction.install);
      expect(installCalls, ['$cacheDir/update/rapp-0.0.2.apk']);
      final at = jsonDecode(stateAtInstall.single!) as Map;
      expect(at['installing'], {'version': '0.0.2', 'from_code': 9001});
      expect(u.status.state, AndroidUpdateState.installing);
      expect(u.badge, isTrue);
    });

    test('installApk error: 被系统拒绝, apk and record removed', () async {
      installError = PlatformException(code: 'install_failed');
      final u = await downloaded();
      await u.run(AndroidUpdateAction.install);
      expect(u.status.state, AndroidUpdateState.failed);
      expect(u.status.failure, AndroidUpdateFailure.rejected);
      expect(androidUpdateView(u.status).line, '被系统拒绝');
      expect(leftovers(), isEmpty);
      expect(stateJson().containsKey('installing'), isFalse);
    });

    test('installResult cancelled goes back to ready and keeps the apk', () async {
      final u = await downloaded();
      await u.run(AndroidUpdateAction.install);
      await emitInstall(3);
      await until(() => u.status.state == AndroidUpdateState.ready);
      expect(u.status.state, AndroidUpdateState.ready);
      expect(leftovers(), ['rapp-0.0.2.apk']);
      expect(stateJson().containsKey('installing'), isFalse);
    });

    test('installResult failed: 被系统拒绝', () async {
      final u = await downloaded();
      await u.run(AndroidUpdateAction.install);
      await emitInstall(1);
      await until(() => u.status.state == AndroidUpdateState.failed);
      expect(u.status.state, AndroidUpdateState.failed);
      expect(u.status.failure, AndroidUpdateFailure.rejected);
      expect(leftovers(), isEmpty);
      expect(stateJson().containsKey('installing'), isFalse);
    });

    test('installResult success changes nothing: the next start decides', () async {
      final u = await downloaded();
      await u.run(AndroidUpdateAction.install);
      await emitInstall(0);
      expect(u.status.state, AndroidUpdateState.installing);
      expect(stateJson()['installing'], {'version': '0.0.2', 'from_code': 9001});
    });

    test('a result that arrives while installApk is still pending is ignored', () async {
      final u = await downloaded();
      installGate = Completer<void>();
      final installing = u.run(AndroidUpdateAction.install);
      await until(() => installCalls.isNotEmpty);
      // The receiver abandoning an earlier session answers cancelled before the new one is committed.
      await emitInstall(3);
      expect(u.status.state, AndroidUpdateState.installing);
      installGate!.complete();
      await installing;
      await pumpEventQueue();
      expect(u.status.state, AndroidUpdateState.installing);
      expect(stateJson()['installing'], {'version': '0.0.2', 'from_code': 9001});
    });

    test('two quick installs: a stale cancelled after the first one returned is not taken', () async {
      final u = await downloaded();
      final g1 = Completer<void>(), g2 = Completer<void>();
      installGate = g1;
      final first = u.run(AndroidUpdateAction.install);
      await until(() => installCalls.length == 1);
      installGate = g2;
      final second = u.run(AndroidUpdateAction.install);
      await until(() => installCalls.length == 2);
      g1.complete();
      await first;
      // The abandoned first session answers cancelled while the second installApk is still pending.
      await emitInstall(3);
      expect(u.status.state, AndroidUpdateState.installing);
      g2.complete();
      await second;
      await pumpEventQueue();
      expect(u.status.state, AndroidUpdateState.installing);
      // Results after the last installApk returned are taken again.
      await emitInstall(3);
      await until(() => u.status.state == AndroidUpdateState.ready);
      expect(u.status.state, AndroidUpdateState.ready);
    });

    test('resumed with permission now granted goes on to install', () async {
      canInstall = false;
      final u = await downloaded();
      expect(u.status.state, AndroidUpdateState.needsPermission);
      await u.run(AndroidUpdateAction.openSettings);
      expect(openSettingsCalls, 1);
      expect(u.status.state, AndroidUpdateState.needsPermission);
      canInstall = true;
      await u.resumed();
      expect(installCalls, ['$cacheDir/update/rapp-0.0.2.apk']);
      expect(u.status.state, AndroidUpdateState.installing);
    });

    test('resumed without permission stays at needsPermission and opens nothing', () async {
      canInstall = false;
      final u = await downloaded();
      await u.resumed();
      expect(u.status.state, AndroidUpdateState.needsPermission);
      expect(openSettingsCalls, 0);
      expect(installCalls, isEmpty);
    });
  });

  group('start', () {
    void pending() {
      File(stateFile)
        ..createSync(recursive: true)
        ..writeAsStringSync(
          jsonEncode({
            'checked_at': clock.toIso8601String(),
            'installing': {'version': '0.0.2', 'from_code': 9001},
          }),
        );
      File('$cacheDir/update/rapp-0.0.2.apk')
        ..createSync(recursive: true)
        ..writeAsBytesSync(apk);
    }

    test('start with a pending install and a higher versionCode clears the record and cacheDir/update', () async {
      pending();
      versionCode = 9002;
      onManifest = body(manifest(version: '0.0.1'));
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(stateJson().containsKey('installing'), isFalse);
      expect(updateDir().existsSync(), isFalse);
      expect(u.status.state, AndroidUpdateState.upToDate);
    });

    test('start with a pending install but the same versionCode also clears', () async {
      pending();
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(stateJson().containsKey('installing'), isFalse);
      expect(updateDir().existsSync(), isFalse);
      expect(u.status.state, AndroidUpdateState.available);
    });

    test('start logs whether the last install took', () async {
      pending();
      versionCode = 9002;
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(logged, contains('更新：上次安装 0.0.2 装上了（9001 → 9002）'));
    });

    test('start logs when the last install did not take', () async {
      pending();
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(logged, contains('更新：上次安装 0.0.2 没装上（9001 → 9001）'));
    });

    test('a failing record cleanup leaves the section usable', () async {
      pending();
      void setReadOnly(bool ro) {
        if (Platform.isWindows) {
          Process.runSync('attrib', [ro ? '+R' : '-R', stateFile]);
        } else {
          Process.runSync('chmod', [ro ? '444' : '644', stateFile]);
        }
      }

      setReadOnly(true);
      addTearDown(() => setReadOnly(false));
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(u.status.current, '0.0.1');
      expect(u.status.state, isNot(AndroidUpdateState.checking));
      expect(logged.any((l) => l.contains('could not clear the install record')), isTrue);
      // The install-results listener is attached: a result is routed (ignored here, not an error).
      await emitInstall(3);
      setReadOnly(false);
      await u.run(AndroidUpdateAction.retry);
      expect(u.status.state, AndroidUpdateState.available);
    });

    test('start without a pending install deletes leftovers', () async {
      File('$cacheDir/update/rapp-0.0.2.apk.part')
        ..createSync(recursive: true)
        ..writeAsBytesSync([1, 2, 3]);
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(updateDir().existsSync(), isFalse);
      expect(u.status.state, AndroidUpdateState.available);
    });

    test('an unreadable state file counts as empty', () async {
      File(stateFile)
        ..createSync(recursive: true)
        ..writeAsStringSync('{oops');
      final u = updater();
      addTearDown(u.dispose);
      await u.start();
      expect(manifestHits, 1);
      expect(u.status.state, AndroidUpdateState.available);
      expect(DateTime.parse(stateJson()['checked_at'] as String), clock);
    });
  });
}
