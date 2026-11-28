// The `rapp/android` channel (MainActivity.kt). Native-to-Dart events arrive as method calls (`pathChanged`).
import 'dart:async';

import 'package:flutter/services.dart';

import 'embed/session_copy.dart';
import 'mobile_channel.dart';

/// `files` is the app's private files folder, `cache` its cache folder.
class AndroidPaths implements MobilePaths {
  const AndroidPaths(this.files, this.cache);
  final String files, cache;

  @override
  String get dataRoot => '$files/rapp';
}

class AndroidChannel implements MobileChannel {
  AndroidChannel([MethodChannel? channel]) : _channel = channel ?? const MethodChannel('rapp/android');

  final MethodChannel _channel;
  StreamController<String>? _events;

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

  /// Android has no per-app network prompt: never blocked, nothing to ask.
  @override
  Future<MobileNet> net() async => const MobileNet(ok: true);

  @override
  Future<void> openSettings() => _channel.invokeMethod<void>('openSettings');

  @override
  Future<void> keepAwake(bool on) => _channel.invokeMethod<void>('keepAwake', {'on': on});

  @override
  Future<void> sessionActive(bool on) async {}

  @override
  Future<void> fullscreen(bool on) => _channel.invokeMethod<void>('fullscreen', {'on': on});

  @override
  Future<void> beginBackground() async {}

  @override
  Future<void> endBackground() async {}

  @override
  Future<void> openUrl(String url) => _channel.invokeMethod<void>('openUrl', {'url': url});

  /// The share sheet for [path]; a folder goes as a zip.
  @override
  Future<void> share(String path) => _channel.invokeMethod<void>('share', {'path': path});

  /// [path] in an app that can open it; none: PlatformException(code: 'no_app').
  @override
  Future<void> openFile(String path) => _channel.invokeMethod<void>('openFile', {'path': path});

  /// The system Downloads list.
  Future<void> showDownloads() => _channel.invokeMethod<void>('showDownloads');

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
  Future<List<String>> pickFiles() async =>
      List<String>.from(await _channel.invokeMethod<List<Object?>>('pickFiles') ?? const []);

  @override
  Future<void> moveToBack() => _channel.invokeMethod<void>('moveToBack');

  /// `pathChanged`, as MainActivity calls it.
  @override
  Stream<String> get events {
    var c = _events;
    if (c == null) {
      final made = c = _events = StreamController<String>.broadcast();
      _channel.setMethodCallHandler((call) async {
        made.add(call.method);
        return null;
      });
    }
    return c.stream;
  }
}
