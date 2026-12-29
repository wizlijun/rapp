// The `rapp/ios` channel (gui/ios/Runner/IosPlugin.swift): paths, device facts, the network, background time,
// the share sheet and links. Native-to-Dart events arrive as method calls (`memoryWarning`, `pathChanged`).
import 'dart:async';
import 'dart:convert';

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
  StreamController<PageEvent>? _readers;
  StreamController<Map<String, Object?>>? _taps;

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

  /// Keeps [path] (a file or a folder, and what is in it) out of iCloud and computer backups (`isExcludedFromBackup`):
  /// what can be fetched again, such as the character round table's pictures.
  Future<void> excludeFromBackup(String path) => _channel.invokeMethod<void>('excludeFromBackup', {'path': path});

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

  @override
  Future<void> shareUrl(String url) => _channel.invokeMethod<void>('shareUrl', {'url': url});

  @override
  Future<void> clearWebData() => _channel.invokeMethod<void>('clearWebData');

  /// iOS keeps a store of its own for web pages: logins stay.
  @override
  Future<bool> webKeepsLogin() async {
    try {
      return await _channel.invokeMethod<bool>('webKeepsLogin') ?? true;
    } on MissingPluginException {
      return true;
    }
  }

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
    _listen();
    return _events!.stream;
  }

  /// A tapped push (`pushTap {r}`, push spec §9). The runner keeps a tap nobody heard (answered false) for `pushTaken`.
  Stream<Map<String, Object?>> get pushTaps {
    _listen();
    return _taps!.stream;
  }

  /// One handler for every stream, set on the first listen to any (or the first reader).
  void _listen() {
    if (_events != null) return;
    final events = _events = StreamController<String>.broadcast();
    final readers = _readers = StreamController<PageEvent>.broadcast();
    final taps = _taps = StreamController<Map<String, Object?>>.broadcast();
    _channel.setMethodCallHandler((call) async {
      if (call.method == 'pushTap') return tapHeard(taps, call.arguments);
      if (RegExp(r'^(reader|page|web)[A-Z]').hasMatch(call.method)) {
        if (PageEvent.of(call.method, call.arguments) case final e?) readers.add(e);
      } else {
        events.add(call.method);
      }
      return null;
    });
  }
}

/// The app's one channel object.
final iosChannel = IosChannel();
