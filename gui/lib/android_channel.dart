// The `rapp/android` channel (RappApplication.kt). Native-to-Dart events arrive as method calls (`pathChanged`,
// `memoryWarning`, `installResult`, `systemUi`).
import 'dart:async';
import 'dart:convert';

import 'package:flutter/services.dart';

import 'embed/session_copy.dart';
import 'mobile_channel.dart';
import 'term/attach_channel.dart';
import 'term/attach_source.dart';

/// `files` is the app's private files folder, `cache` its cache folder.
class AndroidPaths implements MobilePaths {
  const AndroidPaths(this.files, this.cache);
  final String files, cache;

  @override
  String get dataRoot => '$files/rapp';
}

class AndroidChannel with SystemUiScope implements MobileChannel {
  AndroidChannel([MethodChannel? channel]) : _channel = channel ?? const MethodChannel('rapp/android');

  final MethodChannel _channel;

  /// These calls return as soon as the system screen is launched, while it stays up: keep counting them
  /// as long as BackgroundWatch's cap (2 minutes).
  static const _held = Duration(minutes: 2);
  StreamController<String>? _events;
  StreamController<InstallResult>? _installResults;
  StreamController<PageEvent>? _readers;
  StreamController<Map<String, Object?>>? _taps;

  @override
  Future<MobilePaths> paths() async {
    final m = await _channel.invokeMapMethod<String, Object?>('paths') ?? const {};
    return AndroidPaths('${m['files'] ?? ''}', '${m['cache'] ?? ''}');
  }

  @override
  Future<String> deviceName() async => await _channel.invokeMethod<String>('deviceName') ?? '';

  /// versionName: `x.y.z`, no build number.
  @override
  Future<String> version() async => await _channel.invokeMethod<String>('version') ?? '';

  /// One system HTTP probe plus ConnectivityManager state (matches iOS `net`, catches Huawei/Honor/Xiaomi per-app
  /// network blocks). Missing or null platform answer falls back to ok so headless/test setups are not blocked.
  @override
  Future<MobileNet> net() async {
    try {
      final m = await _channel.invokeMapMethod<String, Object?>('net');
      if (m == null) return const MobileNet(ok: true);
      final status = m['status'];
      final blocked = m['blocked'];
      return MobileNet(
        ok: m['ok'] == true,
        status: status is int ? status : 0,
        error: '${m['error'] ?? ''}',
        blocked: blocked is bool ? blocked : null,
      );
    } on MissingPluginException {
      return const MobileNet(ok: true);
    }
  }

  @override
  Future<void> openSettings() => _channel.invokeMethod<void>('openSettings');

  @override
  Future<void> keepAwake(bool on) => _channel.invokeMethod<void>('keepAwake', {'on': on});

  /// A session on stage: the Activity keeps a band of each side edge from the system back gesture.
  @override
  Future<void> sessionActive(bool on) => _channel.invokeMethod<void>('sessionActive', {'on': on});

  @override
  Future<void> fullscreen(bool on) => _channel.invokeMethod<void>('fullscreen', {'on': on});

  @override
  Future<void> beginBackground() async {}

  @override
  Future<void> endBackground() async {}

  @override
  Future<void> openUrl(String url) =>
      withSystemUi(() => _channel.invokeMethod<void>('openUrl', {'url': url}), hold: _held);

  /// The share sheet for [path]; a folder goes as a zip.
  @override
  Future<void> share(String path) =>
      withSystemUi(() => _channel.invokeMethod<void>('share', {'path': path}), hold: _held);

  /// [path] in an app that can open it; none: PlatformException(code: 'no_app').
  @override
  Future<void> openFile(String path) =>
      withSystemUi(() => _channel.invokeMethod<void>('openFile', {'path': path}), hold: _held);

  /// In the app's own window: not a system screen.
  @override
  Future<void> readerBeside(String id, String state) => _channel.invokeMethod<void>('readerBeside', {'id': id, 'state': state});

  @override
  Future<void> readerPanel(String id, String? panel) =>
      _channel.invokeMethod<void>('readerPanel', {'id': id, 'panel': panel});

  @override
  Future<void> readerUpdate(String id, String doc, String words) =>
      _channel.invokeMethod<void>('readerUpdate', {'id': id, 'doc': doc, 'words': words});

  @override
  Future<void> readerMenu(String id, List<({String act, String label})> items) => _channel.invokeMethod<void>('readerMenu', {
    'id': id,
    'items': [
      for (final i in items) {'act': i.act, 'label': i.label},
    ],
  });

  @override
  Future<void> readerNotes(String id, String notes, String words) =>
      _channel.invokeMethod<void>('readerNotes', {'id': id, 'notes': notes, 'words': words});

  @override
  Future<bool> readerGoTo(String id, String key) async =>
      await _channel.invokeMethod<bool>('readerGoTo', {'id': id, 'key': key}) ?? false;

  @override
  Future<Map<String, dynamic>?> readerSection(String id, {bool whole = false}) async {
    final json = await _channel.invokeMethod<String>('readerSection', {'id': id, 'whole': whole});
    final v = json == null ? null : jsonDecode(json);
    return v is Map ? v.cast<String, dynamic>() : null;
  }

  @override
  Stream<PageEvent> get pageEvents {
    _listen();
    return _readers!.stream;
  }

  @override
  Future<void> pageBack(String id) => _channel.invokeMethod<void>('pageBack', {'id': id});

  @override
  Future<void> pageForward(String id) => _channel.invokeMethod<void>('pageForward', {'id': id});

  /// The share sheet for the address [url].
  @override
  Future<void> shareUrl(String url) =>
      withSystemUi(() => _channel.invokeMethod<void>('shareUrl', {'url': url}), hold: _held);

  @override
  Future<void> clearWebData() => _channel.invokeMethod<void>('clearWebData');

  /// Only where the system has more than one web profile do logins stay apart; an old shell says nothing: false.
  @override
  Future<bool> webKeepsLogin() async {
    try {
      return await _channel.invokeMethod<bool>('webKeepsLogin') ?? false;
    } on MissingPluginException {
      return false;
    }
  }

  /// The system Downloads list.
  Future<void> showDownloads() => withSystemUi(() => _channel.invokeMethod<void>('showDownloads'), hold: _held);

  /// [path] (in the app's transfers folder) into Download/rApp/ through MediaStore; the app's copy is deleted.
  /// Gives the published path, named as MediaStore named it. Failure: PlatformException(code: 'publish_failed').
  Future<String> publishDownload(String path) async {
    final out = await _channel.invokeMethod<String>('publishDownload', {'path': path});
    if (out == null) throw StateError('publishDownload answered null');
    return out;
  }

  /// The image on the system clipboard as PNG, read now (only when the user pastes); no image: null.
  Future<SessionCopy?> clipboardRead() async =>
      SessionCopy.fromMap(await _channel.invokeMethod<Object?>('clipboardRead'));

  /// [png] becomes the one image on the system clipboard; the platform answering null counts as false.
  Future<bool> clipboardWrite(Uint8List png) async =>
      await _channel.invokeMethod<bool>('clipboardWrite', {'bytes': png}) ?? false;

  /// The system file picker (several files); each is copied to the cache folder, these are the copies.
  /// Cancelled, or the platform answering null: []. A second picker while one is open: PlatformException(code: 'busy').
  Future<List<String>> pickFiles() => withSystemUi(
    () async => List<String>.from(await _channel.invokeMethod<List<Object?>>('pickFiles') ?? const []),
  );

  @override
  Future<List<String>> pickAttachments(AttachKind kind) => withSystemUi(() => askAttachments(_channel, kind));

  @override
  Future<bool> hasCamera() async => await _channel.invokeMethod<bool>('hasCamera') ?? false;

  @override
  Future<SessionCopy?> readClipboardCopy() => readForTerminal(clipboardRead, clipboardText);

  /// Whether a hardware keyboard is attached now.
  @override
  Future<bool> hardwareKeyboardAttached() async {
    try {
      return await _channel.invokeMethod<bool>('hardwareKeyboard') ?? false;
    } on MissingPluginException {
      return false;
    }
  }

  @override
  Future<void> moveToBack() => _channel.invokeMethod<void>('moveToBack');

  /// Whether the user let this app install packages (the "install unknown apps" switch).
  Future<bool> canInstall() async => await _channel.invokeMethod<bool>('canInstall') ?? false;

  /// This app's "install unknown apps" page in the system settings.
  Future<void> openInstallSettings() =>
      withSystemUi(() => _channel.invokeMethod<void>('openInstallSettings'), hold: _held);

  /// Hands [path] (under the cache folder's `update/`) to the system installer; returns once the session is
  /// committed. The outcome comes later on [installResults]. Not under `update/`: PlatformException(code: 'bad_path');
  /// the copy failing: PlatformException(code: 'install_failed').
  Future<void> installApk(String path) =>
      withSystemUi(() => _channel.invokeMethod<void>('installApk', {'path': path}), hold: _held);

  /// This package's versionCode.
  Future<int> versionCode() async => await _channel.invokeMethod<int>('versionCode') ?? 0;

  /// Debug builds only: the first line of `files/rapp-update-test`, if that file is there; otherwise null.
  Future<String?> updateTestUrl() => _channel.invokeMethod<String>('updateTestUrl');

  /// `pathChanged` and `memoryWarning`, as RappApplication calls them.
  @override
  Stream<String> get events {
    _listen();
    return _events!.stream;
  }

  /// The installer's answers (`installResult`), and only those.
  Stream<InstallResult> get installResults {
    _listen();
    return _installResults!.stream;
  }

  /// A tapped 后台提醒 notification (`alertsTap {id, term}`, push spec §5). One nobody heard (answered false) is kept
  /// for `alertsTaken`.
  Stream<Map<String, Object?>> get pushTaps {
    _listen();
    return _taps!.stream;
  }

  /// One handler for every stream, set on the first listen to any.
  void _listen() {
    if (_events != null) return;
    final events = _events = StreamController<String>.broadcast();
    final installs = _installResults = StreamController<InstallResult>.broadcast();
    final readers = _readers = StreamController<PageEvent>.broadcast();
    final taps = _taps = StreamController<Map<String, Object?>>.broadcast();
    _channel.setMethodCallHandler((call) async {
      if (call.method == 'alertsTap') return tapHeard(taps, call.arguments);
      if (RegExp(r'^(reader|page|web)[A-Z]').hasMatch(call.method)) {
        if (PageEvent.of(call.method, call.arguments) case final e?) readers.add(e);
      } else if (call.method == 'installResult') {
        final args = call.arguments;
        installs.add(InstallResult.fromMap(args is Map ? Map<Object?, Object?>.from(args) : const {}));
      } else if (call.method == 'systemUi') {
        // A page of the browser (a copy page or a web page) opens the share sheet or a browser.
        await withSystemUi(() async {}, hold: _held);
      } else {
        events.add(call.method);
      }
      return null;
    });
  }
}

enum InstallOutcome { success, cancelled, failed }

/// One answer from the system installer: PackageInstaller's status 0 is success, 3 (aborted) is the user
/// cancelling, anything else failed. [message] is the installer's status message ('' when none).
class InstallResult {
  const InstallResult(this.outcome, this.message);

  factory InstallResult.fromMap(Map<Object?, Object?> m) => InstallResult(
    switch (m['status']) {
      0 => InstallOutcome.success,
      3 => InstallOutcome.cancelled,
      _ => InstallOutcome.failed,
    },
    '${m['message'] ?? ''}',
  );

  final InstallOutcome outcome;
  final String message;
}
