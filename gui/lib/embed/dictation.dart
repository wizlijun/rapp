// 豆包说完直接发到远端 (dictation-clip design 2026-12-07), the Dart side of `rapp/dictation`
// (gui/macos/Runner/DictationPlugin.swift): 豆包输入法 has nowhere to type on a streamed picture and leaves its words on
// the clipboard; native says which text that was, and it goes to the session that had the keys when the user spoke.
import 'dart:async';

import 'package:flutter/services.dart';

class Dictation {
  Dictation({MethodChannel? channel}) : _channel = channel ?? const MethodChannel('rapp/dictation') {
    _channel.setMethodCallHandler(handle);
  }

  final MethodChannel _channel;

  /// The session with the keys now; null: none.
  Object? Function() target = () => null;

  /// 豆包 started listening for [sid].
  void Function(Object sid) onStart = (_) {};
  void Function(Object sid, String text) onText = (_, _) {};

  /// [a] and [b] are the same session, maybe either side of a reconnect's new sid.
  bool Function(Object a, Object b) same = (a, b) => a == b;

  /// The link of [sid] is down: its words go to [onKept], which puts them in its draft (voice-keep).
  bool Function(Object sid) linkDown = (_) => false;
  void Function(Object sid, String text) onKept = (_, _) {};

  /// macOS asks before each read of the clipboard, or refuses it ([denied]).
  void Function(bool denied) onPasteAccess = (_) {};

  /// Never words: who was found, and what became of each recording.
  void Function(String line) log = (_) {};

  /// 豆包 is listening now.
  bool get recording => _recording;
  bool _recording = false;

  /// Who had the keys when each recording started.
  final _from = <int, Object?>{};

  void setEnabled(bool on) {
    if (!on) _recording = false;
    unawaited(_channel.invokeMethod<void>('enable', on).catchError((Object e) => log('enable failed: $e')));
  }

  void dispose() => _channel.setMethodCallHandler(null);

  Future<void> handle(MethodCall call) async {
    final a = call.arguments;
    final id = a is Map && a['id'] is int ? a['id'] as int : null;
    switch (call.method) {
      case 'start' when id != null:
        _recording = true;
        final sid = _from[id] = target();
        log('#$id start${sid == null ? ', no session has the keys' : ''}');
        if (sid != null) onStart(sid);
      case 'stop':
        _recording = false;
      case 'text' when id != null:
        final text = a['text'];
        final from = _from[id];
        _from.removeWhere((n, _) => n <= id);
        if (text is! String) return;
        final now = target();
        if (from != null && now != null && same(now, from)) {
          log('#$id text, ${text.runes.length} chars');
          onText(now, text); // a reconnect may have given the session a new sid meanwhile
          return;
        }
        // The link went while 豆包 listened (the picture lost the keys with it): into the session's draft.
        if (from != null && linkDown(from)) {
          log('#$id kept: the link is down');
          onKept(from, text);
          return;
        }
        // The user went elsewhere meanwhile: the words stay on the clipboard.
        log('#$id not sent: the keys are elsewhere');
      case 'drop' when id != null:
        _from.removeWhere((n, _) => n <= id);
        log('#$id nothing: ${a['why']}');
      case 'paste_access':
        onPasteAccess(a is Map && a['denied'] == true);
      case 'log':
        if (a is Map) log('${a['line']}');
    }
  }
}
