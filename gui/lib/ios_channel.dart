// The `rapp/ios` channel (gui/ios/Runner/IosPlugin.swift): paths, device facts, the network, background time,
// the share sheet and links. Native-to-Dart events arrive as method calls (`memoryWarning`, `pathChanged`).
import 'dart:async';

import 'package:flutter/services.dart';

import 'embed/session_copy.dart';
import 'mobile_channel.dart';
import 'term/attach_channel.dart';
import 'term/attach_source.dart';

/// The app's folders: `support` is Application Support (not backed up), `documents` is what the Files app shows.
class IosPaths implements MobilePaths {
  const IosPaths(this.support, this.documents);
  final String support, documents;

  /// rApp's data root.
  @override
  String get dataRoot => '$support/rapp';
}

class IosChannel with SystemUiScope implements MobileChannel {
  IosChannel([MethodChannel? channel]) : _channel = channel ?? const MethodChannel('rapp/ios');

  final MethodChannel _channel;
  StreamController<String>? _events;

  @override
  Future<IosPaths> paths() async {
    final m = await _channel.invokeMapMethod<String, Object?>('paths') ?? const {};
    return IosPaths('${m['support'] ?? ''}', '${m['documents'] ?? ''}');
  }

  @override
  Future<String> deviceName() async => await _channel.invokeMethod<String>('deviceName') ?? '';

  /// `pad` on an iPad, `phone` on an iPhone; '' when the channel says nothing.
  Future<String> idiom() async => await _channel.invokeMethod<String>('idiom') ?? '';

  /// CFBundleShortVersionString.
  @override
  Future<String> version() async => await _channel.invokeMethod<String>('version') ?? '';

  @override
  Future<MobileNet> net() async {
    final m = await _channel.invokeMapMethod<String, Object?>('net') ?? const {};
    final status = m['status'];
    return MobileNet(ok: m['ok'] == true, status: status is int ? status : 0, error: '${m['error'] ?? ''}');
  }

  @override
  Future<void> openSettings() => _channel.invokeMethod<void>('openSettings');
  @override
  Future<void> keepAwake(bool on) => _channel.invokeMethod<void>('keepAwake', {'on': on});
  @override
  Future<void> sessionActive(bool on) => _channel.invokeMethod<void>('sessionActive', {'on': on});

  /// The status bar hidden and the home indicator fading out (RappViewController.fullscreen).
  @override
  Future<void> fullscreen(bool on) => _channel.invokeMethod<void>('fullscreen', {'on': on});
  @override
  Future<void> beginBackground() => _channel.invokeMethod<void>('beginBackground');
  @override
  Future<void> endBackground() => _channel.invokeMethod<void>('endBackground');

  /// The share sheet for [path] (a file or a folder).
  @override
  Future<void> share(String path) => _channel.invokeMethod<void>('share', {'path': path});

  /// [path], a file got from another device, in the system's preview; one it cannot show goes to the share sheet.
  @override
  Future<void> openFile(String path) => _channel.invokeMethod<void>('openFile', {'path': path});
  @override
  Future<void> openHtml(String path, {String? note}) =>
      _channel.invokeMethod<void>('openHtml', {'path': path, 'note': ?note});
  @override
  Future<void> openUrl(String url) => _channel.invokeMethod<void>('openUrl', {'url': url});

  @override
  Future<List<String>> pickAttachments(AttachKind kind) => askAttachments(_channel, kind);

  @override
  Future<bool> hasCamera() async => await _channel.invokeMethod<bool>('hasCamera') ?? false;

  @override
  Future<SessionCopy?> readClipboardCopy() async {
    final m = await _channel.invokeMethod<Object?>('clipboard');
    if (m is Map && m['kind'] == 'files') gotFiles(m['files'], m); // throws when there were more
    // An image comes with the text beside it.
    return readForTerminal(() async => SessionCopy.fromMap(m), () async => m is Map ? m['text'] as String? : null);
  }

  /// Whether a hardware keyboard is attached now.
  @override
  Future<bool> hardwareKeyboardAttached() async {
    try {
      return await _channel.invokeMethod<bool>('hardwareKeyboard') ?? false;
    } on MissingPluginException {
      return false;
    }
  }

  /// Android only; nothing to do here.
  @override
  Future<void> moveToBack() async {}

  /// `memoryWarning` and `pathChanged`, as the runner calls them.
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

/// The app's one channel object.
final iosChannel = IosChannel();
