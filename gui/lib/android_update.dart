// 全局设置 › 版本与升级 on Android (spec §13.2): there is no rapp-service here, so checking, downloading,
// verifying and handing the package to the system installer all happen in Dart.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:flutter/foundation.dart';

import 'android_channel.dart';
import 'l10n/root/root_now.dart';
import 'update.dart' show isNewerVersion;

const androidManifestUrl = 'https://github.com/wizlijun/rapp/releases/latest/download/latest.json';
String get androidInstallNote => rootNow.androidUpdateInstallNote;

class AndroidRelease {
  const AndroidRelease({required this.version, required this.url, required this.sha256, required this.size});
  final String version, url, sha256;
  final int size;
}

final _versionRe = RegExp(r'^\d+\.\d+\.\d+$');
final _shaRe = RegExp(r'^[0-9a-fA-F]{64}$');

/// null when the manifest has no `android-arm64`. FormatException when it is unreadable:
/// not JSON, no X.Y.Z version, url not https (http only with [allowLocalHttp] and host 127.0.0.1),
/// sha256 not 64 hex, size not a positive int.
AndroidRelease? parseAndroidManifest(String body, {bool allowLocalHttp = false}) {
  final Object? j;
  try {
    j = jsonDecode(body);
  } on FormatException {
    throw const FormatException('manifest is not JSON');
  }
  if (j is! Map) throw const FormatException('manifest is not an object');
  final version = j['version'];
  if (version is! String || !_versionRe.hasMatch(version)) throw const FormatException('no X.Y.Z version');
  final assets = j['assets'];
  if (assets != null && assets is! Map) throw const FormatException('assets is not an object');
  final item = assets is Map ? assets['android-arm64'] : null;
  if (item == null) return null;
  if (item is! Map) throw const FormatException('android-arm64 is not an object');
  final url = item['url'], sha = item['sha256'], size = item['size'];
  final uri = url is String ? Uri.tryParse(url) : null;
  final okUrl =
      uri != null &&
      uri.host.isNotEmpty &&
      (uri.scheme == 'https' || allowLocalHttp && uri.scheme == 'http' && uri.host == '127.0.0.1');
  if (!okUrl) throw FormatException('bad asset url', url);
  if (sha is! String || !_shaRe.hasMatch(sha)) throw const FormatException('sha256 is not 64 hex');
  if (size is! int || size <= 0) throw const FormatException('size is not a positive int');
  return AndroidRelease(version: version, url: url as String, sha256: sha.toLowerCase(), size: size);
}

enum AndroidUpdateState { idle, checking, upToDate, available, downloading, needsPermission, ready, installing, failed }

enum AndroidUpdateFailure { check, download, hash, rejected }

class AndroidUpdateStatus {
  const AndroidUpdateStatus(this.state, {required this.current, this.latest, this.received = 0, this.failure});
  final AndroidUpdateState state;

  /// versionName.
  final String current;
  final AndroidRelease? latest;

  /// Bytes, while downloading.
  final int received;
  final AndroidUpdateFailure? failure;
}

enum AndroidUpdateAction { check, update, cancel, openSettings, install, retry }

/// The one line under 版本与升级, the buttons beside it, and the small print that goes with 更新, 去设置 and 安装.
({String line, List<AndroidUpdateAction> actions, String? note}) androidUpdateView(AndroidUpdateStatus s) {
  final w = rootNow;
  final cur = w.androidUpdateCurrent(s.current);
  final y = s.latest?.version ?? '';
  final size = s.latest?.size ?? 0;
  final (String line, List<AndroidUpdateAction> actions) = switch (s.state) {
    AndroidUpdateState.idle => (cur, const [AndroidUpdateAction.check]),
    AndroidUpdateState.upToDate => ('$cur · ${w.androidUpdateUpToDate}', const [AndroidUpdateAction.check]),
    AndroidUpdateState.checking => ('$cur · ${w.androidUpdateChecking}', const <AndroidUpdateAction>[]),
    AndroidUpdateState.available => (
      '$cur · ${w.androidUpdateAvailable(y, (size / 1e6).toStringAsFixed(1))}',
      const [AndroidUpdateAction.update],
    ),
    AndroidUpdateState.downloading => (
      w.androidUpdateDownloading(y, size > 0 ? s.received * 100 ~/ size : 0),
      const [AndroidUpdateAction.cancel],
    ),
    AndroidUpdateState.needsPermission => (w.androidUpdateNeedsPermission, const [AndroidUpdateAction.openSettings]),
    AndroidUpdateState.ready => (w.androidUpdateReady(y), const [AndroidUpdateAction.install]),
    AndroidUpdateState.installing => (w.androidUpdateInstalling(y), const [AndroidUpdateAction.install]),
    AndroidUpdateState.failed => (
      switch (s.failure) {
        AndroidUpdateFailure.download => w.androidUpdateDownloadFailed,
        AndroidUpdateFailure.hash => w.androidUpdateHashMismatch,
        AndroidUpdateFailure.rejected => w.androidUpdateRejected,
        AndroidUpdateFailure.check || null => w.androidUpdateCheckFailed,
      },
      const [AndroidUpdateAction.retry],
    ),
  };
  final noted = actions.any(
    (a) => a == AndroidUpdateAction.update || a == AndroidUpdateAction.openSettings || a == AndroidUpdateAction.install,
  );
  return (line: line, actions: actions, note: noted ? androidInstallNote : null);
}

/// Thrown inside a download to say which failure it is.
class _DownloadFailed implements Exception {
  const _DownloadFailed(this.failure);
  final AndroidUpdateFailure failure;
}

/// Keeps the one digest `sha256.startChunkedConversion` gives at the end.
class _DigestSink implements Sink<Digest> {
  Digest? value;

  @override
  void add(Digest data) => value = data;

  @override
  void close() {}
}

class AndroidUpdate extends ChangeNotifier {
  /// `stallTimeout`: how long a response may go quiet (headers or body) before it counts as failed; tests shorten it.
  AndroidUpdate({
    required this._channel,
    required this._cacheDir,
    required String stateFile,
    DateTime Function()? now,
    void Function(String)? log,
    @visibleForTesting this._stallTimeout = const Duration(seconds: 30),
  }) : _stateFile = File(stateFile),
       _now = now ?? DateTime.now,
       _log = log ?? ((s) => debugPrint(s));

  final AndroidChannel _channel;
  final String _cacheDir;
  final File _stateFile;
  final DateTime Function() _now;
  final void Function(String) _log;
  final Duration _stallTimeout;

  static const _checkEvery = Duration(hours: 20);
  static const _connectTimeout = Duration(seconds: 10);
  static const _manifestMax = 64 * 1024;

  AndroidUpdateStatus _status = const AndroidUpdateStatus(AndroidUpdateState.idle, current: '');
  int _versionCode = 0;
  bool _startCalled = false, _started = false, _disposed = false;
  StreamSubscription<InstallResult>? _results;

  /// Results are only taken once our own installApk call has returned (see [_install]).
  bool _takeResults = false;
  int _installGen = 0;

  HttpClient? _download;
  bool _cancelled = false;
  Future<void>? _downloading;

  AndroidUpdateStatus get status => _status;

  bool get badge => const {
    AndroidUpdateState.available,
    AndroidUpdateState.downloading,
    AndroidUpdateState.needsPermission,
    AndroidUpdateState.ready,
    AndroidUpdateState.installing,
  }.contains(_status.state);

  Directory get _updateDir => Directory('$_cacheDir/update');

  /// Once, at launch: settle the last install, then check, whatever `checked_at` says.
  Future<void> start() async {
    if (_startCalled) return;
    _startCalled = true;
    final current = await _channel.version();
    _set(AndroidUpdateStatus(AndroidUpdateState.idle, current: current));
    _versionCode = await _channel.versionCode();
    _results = _channel.installResults.listen(_onInstallResult);
    // Whether the pending install took (a higher versionCode) or not, the record and the package are done with;
    // without a record, whatever is in update/ is left over from a process that was killed.
    try {
      final state = await _readState();
      final pending = state.remove('installing');
      if (pending != null) {
        final v = pending is Map ? pending['version'] : null;
        final from = pending is Map ? pending['from_code'] : null;
        final took = from is int && _versionCode > from;
        _log('更新：上次安装 $v ${took ? '装上了' : '没装上'}（$from → $_versionCode）');
        await _writeState(state);
      }
    } catch (e) {
      _log('更新: could not clear the install record: $e');
    }
    await _deleteUpdateDir();
    await _check();
    _started = true;
  }

  /// Every return to the foreground.
  Future<void> resumed() async {
    if (!_started) return;
    switch (_status.state) {
      case AndroidUpdateState.needsPermission:
        if (await _channel.canInstall() && _status.state == AndroidUpdateState.needsPermission) await _install();
      case AndroidUpdateState.idle || AndroidUpdateState.upToDate:
        if (await _due()) await _check();
      case AndroidUpdateState.failed when _status.failure == AndroidUpdateFailure.check:
        if (await _due()) await _check();
      default:
    }
  }

  /// What the section's buttons call.
  Future<void> run(AndroidUpdateAction a) async {
    final s = _status;
    switch (a) {
      case AndroidUpdateAction.check:
        if (const {AndroidUpdateState.idle, AndroidUpdateState.upToDate, AndroidUpdateState.failed}.contains(s.state)) {
          await _check();
        }
      case AndroidUpdateAction.update:
        if (s.state == AndroidUpdateState.available || _failedWithRelease(s)) await _update();
      case AndroidUpdateAction.cancel:
        if (s.state == AndroidUpdateState.downloading) {
          _cancelled = true;
          _download?.close(force: true);
          await _downloading;
        }
      case AndroidUpdateAction.openSettings:
        await _channel.openInstallSettings();
      case AndroidUpdateAction.install:
        if (s.state == AndroidUpdateState.ready || s.state == AndroidUpdateState.installing) await _install();
      case AndroidUpdateAction.retry:
        if (s.state != AndroidUpdateState.failed) return;
        if (_failedWithRelease(s)) {
          await _update();
        } else {
          await _check();
        }
    }
  }

  @visibleForTesting
  void debugSetStatus(AndroidUpdateStatus s) => _set(s);

  @override
  void dispose() {
    _disposed = true;
    _results?.cancel();
    _cancelled = true;
    _download?.close(force: true);
    super.dispose();
  }

  bool _failedWithRelease(AndroidUpdateStatus s) =>
      s.state == AndroidUpdateState.failed && s.failure != AndroidUpdateFailure.check && s.latest != null;

  void _set(AndroidUpdateStatus s) {
    _status = s;
    if (!_disposed) notifyListeners();
  }

  AndroidUpdateStatus _with(AndroidUpdateState state, {AndroidRelease? latest, int received = 0, AndroidUpdateFailure? failure}) =>
      AndroidUpdateStatus(state, current: _status.current, latest: latest, received: received, failure: failure);

  // ---- check ----

  Future<bool> _due() async {
    final at = DateTime.tryParse('${(await _readState())['checked_at'] ?? ''}');
    return at == null || _now().difference(at) >= _checkEvery;
  }

  Future<void> _check() async {
    _set(_with(AndroidUpdateState.checking));
    try {
      final testUrl = kReleaseMode ? null : await _channel.updateTestUrl();
      final body = await _fetchManifest(Uri.parse(testUrl ?? androidManifestUrl));
      final r = parseAndroidManifest(body, allowLocalHttp: testUrl != null);
      final state = await _readState();
      state['checked_at'] = _now().toUtc().toIso8601String();
      await _writeState(state);
      _set(
        r != null && isNewerVersion(r.version, _status.current)
            ? _with(AndroidUpdateState.available, latest: r)
            : _with(AndroidUpdateState.upToDate),
      );
    } catch (e) {
      _log('更新: check failed: $e');
      _set(_with(AndroidUpdateState.failed, failure: AndroidUpdateFailure.check));
    }
  }

  Future<String> _fetchManifest(Uri uri) async {
    final client = HttpClient()..connectionTimeout = _connectTimeout;
    try {
      final resp = await (await client.getUrl(uri)).close().timeout(_stallTimeout);
      if (resp.statusCode != 200) throw HttpException('status ${resp.statusCode}', uri: uri);
      final bytes = BytesBuilder(copy: false);
      await for (final chunk in resp.timeout(_stallTimeout)) {
        bytes.add(chunk);
        if (bytes.length > _manifestMax) throw const FormatException('manifest is over 64 KiB');
      }
      return utf8.decode(bytes.takeBytes());
    } finally {
      client.close(force: true);
    }
  }

  // ---- download ----

  /// Re-reads the manifest first: the asset may have been uploaded again, or the last manifest was wrong.
  Future<void> _update() async {
    await _check();
    final r = _status.latest;
    if (_status.state != AndroidUpdateState.available || r == null) return;
    final done = Completer<void>();
    _downloading = done.future;
    try {
      await _fetchApk(r);
    } finally {
      done.complete();
      _downloading = null;
    }
  }

  Future<void> _fetchApk(AndroidRelease r) async {
    final part = File('${_updateDir.path}/rapp-${r.version}.apk.part');
    final apk = File('${_updateDir.path}/rapp-${r.version}.apk');
    _cancelled = false;
    _set(_with(AndroidUpdateState.downloading, latest: r));
    final client = _download = HttpClient()..connectionTimeout = _connectTimeout;
    IOSink? sink;
    try {
      await _updateDir.create(recursive: true);
      final resp = await (await client.getUrl(Uri.parse(r.url))).close().timeout(_stallTimeout);
      if (resp.statusCode != 200) throw const _DownloadFailed(AndroidUpdateFailure.download);
      sink = part.openWrite();
      final digest = _DigestSink();
      final hash = sha256.startChunkedConversion(digest);
      var received = 0, percent = 0;
      await for (final chunk in resp.timeout(_stallTimeout)) {
        received += chunk.length;
        if (received > r.size) throw const _DownloadFailed(AndroidUpdateFailure.hash);
        hash.add(chunk);
        sink.add(chunk);
        final p = received * 100 ~/ r.size;
        if (p != percent) {
          percent = p;
          _set(_with(AndroidUpdateState.downloading, latest: r, received: received));
        }
      }
      hash.close();
      await sink.close();
      sink = null;
      if (received != r.size || digest.value.toString() != r.sha256) {
        throw const _DownloadFailed(AndroidUpdateFailure.hash);
      }
      await part.rename(apk.path);
      final ok = await _channel.canInstall();
      _set(_with(ok ? AndroidUpdateState.ready : AndroidUpdateState.needsPermission, latest: r, received: received));
    } catch (e) {
      try {
        await sink?.close();
      } catch (_) {}
      await _deleteQuietly(part);
      if (_cancelled) {
        _set(_with(AndroidUpdateState.available, latest: r));
      } else {
        final failure = e is _DownloadFailed ? e.failure : AndroidUpdateFailure.download;
        _log('更新: download failed: ${failure.name} $e');
        _set(_with(AndroidUpdateState.failed, latest: r, failure: failure));
      }
    } finally {
      client.close(force: true);
      if (identical(_download, client)) _download = null;
    }
  }

  // ---- install ----

  Future<void> _install() async {
    final r = _status.latest;
    if (r == null) return;
    final apk = File('${_updateDir.path}/rapp-${r.version}.apk');
    // Before any await: a second tap during the file work must see `installing` and a closed gate too.
    final gen = ++_installGen;
    _takeResults = false;
    _set(_with(AndroidUpdateState.installing, latest: r));
    final state = await _readState();
    state['installing'] = {'version': r.version, 'from_code': _versionCode};
    await _writeState(state);
    try {
      await _channel.installApk(apk.path);
    } catch (e) {
      _log('更新: installApk failed: $e');
      await _deleteQuietly(apk);
      await _clearInstalling();
      _set(_with(AndroidUpdateState.failed, latest: r, failure: AndroidUpdateFailure.rejected));
      return;
    }
    // installApk abandons an earlier session before it makes this one, and that can answer `cancelled` first;
    // the receiver carries no session id, so only results after this point are ours, and only if no newer
    // _install has started since.
    if (gen == _installGen) _takeResults = true;
  }

  Future<void> _onInstallResult(InstallResult res) async {
    if (!_takeResults || _status.state != AndroidUpdateState.installing) return;
    final r = _status.latest;
    _log('更新: install result ${res.outcome.name} ${res.message}');
    switch (res.outcome) {
      case InstallOutcome.success:
        // The process is about to be killed; the next start decides.
        return;
      case InstallOutcome.cancelled:
        _takeResults = false;
        await _clearInstalling();
        _set(_with(AndroidUpdateState.ready, latest: r));
      case InstallOutcome.failed:
        _takeResults = false;
        if (r != null) await _deleteQuietly(File('${_updateDir.path}/rapp-${r.version}.apk'));
        await _clearInstalling();
        _set(_with(AndroidUpdateState.failed, latest: r, failure: AndroidUpdateFailure.rejected));
    }
  }

  // ---- files ----

  /// `{"checked_at": ISO-8601, "installing": {"version": y, "from_code": N}}`; unreadable counts as empty.
  Future<Map<String, Object?>> _readState() async {
    try {
      final j = jsonDecode(await _stateFile.readAsString());
      if (j is Map) return Map<String, Object?>.from(j);
    } catch (_) {}
    return {};
  }

  Future<void> _writeState(Map<String, Object?> state) async {
    await _stateFile.parent.create(recursive: true);
    await _stateFile.writeAsString(jsonEncode(state), flush: true);
  }

  Future<void> _clearInstalling() async {
    final state = await _readState();
    if (state.remove('installing') != null) await _writeState(state);
  }

  Future<void> _deleteUpdateDir() async {
    try {
      if (await _updateDir.exists()) await _updateDir.delete(recursive: true);
    } catch (e) {
      _log('更新: could not clear ${_updateDir.path}: $e');
    }
  }

  Future<void> _deleteQuietly(File f) async {
    try {
      if (await f.exists()) await f.delete();
    } catch (_) {}
  }
}
