// The character table's web view as Dart sees it (iOS spec §6; the native side is gui/ios/Runner/CharTable.swift, whose
// top comment is the contract, and on Android gui/android/app/src/main/kotlin/com/rapphub/rapp/CharTable.kt, the same
// contract): an abstract [CharTablePane] the controller talks to, and [ChannelCharTablePane] over the channel
// `rapp/char-table`.
import 'dart:async';
import 'dart:convert';
import 'dart:io' show Platform;

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../l10n/language.dart';
import '../ui/fullscreen.dart' show foldedShortSide;
import 'bridge.dart' show CharRtRefused;
import 'power.dart';
import 'speak.dart' show CharSpeakSound;

/// The character table's native side is Android's (CharTable.kt), not iOS's: an `AndroidView`, and the page's own
/// address is [charTableAndroidBase]. Tests set it.
@visibleForTesting
bool charTableOnAndroid = Platform.isAndroid;

/// Where the page and its files are on iOS: the scheme CharTable.swift answers.
const charTableIosBase = 'rapp-chars://table/';

/// Where they are on Android: a web view cannot have a scheme of its own there (`fetch` refuses one), so CharTable.kt
/// answers this made-up address itself and nothing of it goes out (`.invalid` never resolves). http, not https: the TV may
/// play from `http://127.0.0.1:<port>`, which an https page would not be let load.
const charTableAndroidBase = 'http://table.rapp-chars.invalid/';

/// The page's own address on this phone, ending in `/`: a file the page loads is under it (the TV's, tv.dart).
String get charTableBase => charTableOnAndroid ? charTableAndroidBase : charTableIosBase;

/// Whether a window of [size] (logical pixels) is a tablet's for the table: its shortest side is 600 or more, as the
/// phone form has it. A tablet's chat comes over half the table, and the table is not turned sideways.
bool charTablePadOf(Size size) => size.shortestSide >= foldedShortSide;

/// What the shell says about the page.
sealed class CharTableEvent {
  const CharTableEvent();
}

/// The table's page has loaded and has `window.rt` (the first time, or made again): it is sent everything.
final class CharTableReady extends CharTableEvent {
  const CharTableReady();

  @override
  bool operator ==(Object other) => other is CharTableReady;

  @override
  int get hashCode => 1;
}

/// The person tapped [key] (`seat:<device>` or `summary`), from `rapp-do:open?key=…`.
final class CharTableOpen extends CharTableEvent {
  const CharTableOpen(this.key);
  final String key;

  @override
  bool operator ==(Object other) => other is CharTableOpen && other.key == key;

  @override
  int get hashCode => key.hashCode;

  @override
  String toString() => 'CharTableOpen($key)';
}

/// The page's process ended again too soon after it was made again: the shell does not load it once more.
final class CharTableFailed extends CharTableEvent {
  const CharTableFailed();

  @override
  bool operator ==(Object other) => other is CharTableFailed;

  @override
  int get hashCode => 2;
}

/// Low power mode and how hot the phone is ([thermal]: `nominal`, `fair`, `serious`, `critical`): when the view is made
/// and on every change.
final class CharTablePowerChanged extends CharTableEvent {
  const CharTablePowerChanged({required this.lowPower, required this.thermal});
  final bool lowPower;
  final String thermal;

  @override
  bool operator ==(Object other) => other is CharTablePowerChanged && other.lowPower == lowPower && other.thermal == thermal;

  @override
  int get hashCode => Object.hash(lowPower, thermal);

  @override
  String toString() => 'CharTablePowerChanged($lowPower, $thermal)';
}

/// One `event {id, what, …}` of the shell; null for anything else (a `do` that is not `rapp-do:open?key=…` with a key).
CharTableEvent? charTableEventOf(Map<Object?, Object?> args) {
  switch (args['what']) {
    case 'ready':
      return const CharTableReady();
    case 'failed':
      return const CharTableFailed();
    case 'power':
      final thermal = args['thermal'];
      return CharTablePowerChanged(lowPower: args['lowPower'] == true, thermal: thermal is String ? thermal : 'nominal');
    case 'do':
      final url = args['url'];
      if (url is! String || !url.startsWith('rapp-do:open?')) return null;
      final String? key;
      try {
        key = Uri.parse(url).queryParameters['key'];
      } on FormatException {
        return null;
      }
      return key == null || key.isEmpty ? null : CharTableOpen(key);
  }
  return null;
}

/// The page's `rt` bridge call [op] with [args] (bridge.dart): its reply; [CharRtRefused] rejects it.
typedef CharRtHandler = Future<Object?> Function(String op, Map<Object?, Object?> args);

/// The native web view of the character table.
abstract class CharTablePane {
  /// Answers the page's `rt` bridge (rt-ios-parity §2); null: the page's calls are rejected.
  abstract CharRtHandler? rt;

  /// `rt.voice(v)`: what the recogniser heard on the way (`{partial}`), or what went wrong (`{error, message}`).
  Future<void> voice(Map<String, Object?> v);

  /// `rt.speak(v)`: a Host's line as it is said (`{token, sampleRate}`, `{token, pcm}`, `{token, end}`; speak.dart).
  Future<void> speak(Map<String, Object?> v);

  /// The sound of the page plays now (iOS: the audio session for playback, whatever the ring switch says).
  Future<void> audio();

  /// Where a Host's line plays when the page asks the app to play it (`play: native`); null: nowhere here.
  CharSpeakSound? get sound;

  /// The TV plays from [origin] (`scheme://host[:port]`): the page may load it, and nothing else outside the app; null:
  /// nothing. Done once the web view lets it through.
  Future<void> tvAllow(String? origin);

  /// The web view, for the place the table takes.
  Widget view();

  /// What the shell says, from the time the pane is made until [close].
  Stream<CharTableEvent> get events;

  /// `rt.feed(s)`: [s] as [charTableFeed] makes it.
  Future<void> feed(Map<String, Object?> s);

  /// `rt.packs()`: the pictures changed.
  Future<void> packs();

  /// `rt.focus(d)`: [device]'s chat is open, the others dim; null: none.
  Future<void> focus(String? device);

  /// `rt.power(p)`.
  Future<void> power(CharPower p);

  /// `rt.visible(b)`: false stops the loop and the breathing.
  Future<void> visible(bool on);

  /// The title in the top left corner reaches [right] and [bottom] (logical pixels from the view's top left, which are
  /// the page's CSS pixels): the page's banner keeps clear of it.
  Future<void> bar(double right, double bottom);

  /// The same view loads `probe.html?<query>` (debug builds, spec §9.3).
  Future<void> probe(String query);

  /// Drops the page and makes the view again the next time [view] is built (a page that broke, or the probe page left).
  Future<void> reopen();

  /// Drops the web view; [events] ends.
  Future<void> close();
}

/// Makes the pane for a table that opens. Tests put their own in.
CharTablePane Function() newCharTablePane = ChannelCharTablePane.new;

/// The channel every [ChannelCharTablePane] talks over; the native side answers with `event`.
const charTableChannel = MethodChannel('rapp/char-table');

/// The web view the shell knows by [id]: a `UiKitView` (iOS) or an `AndroidView` (Android) of type `rapp/char-table`.
class ChannelCharTablePane implements CharTablePane {
  ChannelCharTablePane() : id = 'char-table-${++_made}' {
    _open[id] = this;
    charTableChannel.setMethodCallHandler(_heard);
  }

  final String id;
  final _events = StreamController<CharTableEvent>.broadcast();

  /// Bumped by [reopen]: a new key, so a new platform view, which the shell makes afresh since [close] dropped the old.
  int _round = 0;

  static int _made = 0;
  static final _open = <String, ChannelCharTablePane>{};

  static Future<Object?> _heard(MethodCall call) async {
    final args = call.arguments;
    if (args is! Map) return null;
    if (call.method == 'rt') return _rt(args);
    if (call.method != 'event') return null;
    final pane = _open[args['id']];
    final event = charTableEventOf(args);
    if (pane != null && event != null && !pane._events.isClosed) pane._events.add(event);
    return null;
  }

  /// The page's `rt` call `{id, op, args}`, checked natively already: the bridge's reply, or a [PlatformException] the page's
  /// call rejects with.
  static Future<Object?> _rt(Map<Object?, Object?> m) async {
    final handler = _open[m['id']]?.rt, op = m['op'], args = m['args'];
    if (handler == null || op is! String) throw PlatformException(code: 'none', message: 'no bridge');
    try {
      return await handler(op, args is Map ? args : const {});
    } on CharRtRefused catch (e) {
      throw PlatformException(code: 'usage', message: e.why);
    }
  }

  @override
  CharRtHandler? rt;

  @override
  Future<void> voice(Map<String, Object?> v) => _call('voice', {'voice': jsonEncode(v)});

  @override
  Future<void> speak(Map<String, Object?> v) => _call('speak', {'speak': jsonEncode(v)});

  @override
  Future<void> audio() => _call('audio');

  @override
  late final CharSpeakSound sound = _ChannelSound(id);

  @override
  Future<void> tvAllow(String? origin) => _call('tv', {'allow': origin});

  Future<void> _call(String method, [Map<String, Object?> more = const {}]) async {
    try {
      await charTableChannel.invokeMethod<void>(method, {'id': id, ...more});
    } on MissingPluginException {
      // No native side (not iOS): nothing to do.
    }
  }

  static final _gestures = <Factory<OneSequenceGestureRecognizer>>{
    Factory<OneSequenceGestureRecognizer>(EagerGestureRecognizer.new),
  };

  @override
  Widget view() {
    final key = ValueKey(('char-table', id, _round));
    final params = {'id': id, 'lang': currentLanguage.name};
    if (charTableOnAndroid) {
      return AndroidView(
        key: key,
        viewType: 'rapp/char-table',
        creationParams: params,
        creationParamsCodec: const StandardMessageCodec(),
        gestureRecognizers: _gestures,
      );
    }
    return UiKitView(
      key: key,
      viewType: 'rapp/char-table',
      creationParams: params,
      creationParamsCodec: const StandardMessageCodec(),
      gestureRecognizers: _gestures,
    );
  }

  @override
  Stream<CharTableEvent> get events => _events.stream;

  @override
  Future<void> feed(Map<String, Object?> s) => _call('feed', {'feed': jsonEncode(s)});

  @override
  Future<void> packs() => _call('packs');

  @override
  Future<void> focus(String? device) => _call('focus', {'device': device});

  @override
  Future<void> power(CharPower p) => _call('power', {'power': jsonEncode(charPowerJson(p))});

  @override
  Future<void> visible(bool on) => _call('visible', {'on': on});

  @override
  Future<void> bar(double right, double bottom) => _call('bar', {'right': right, 'bottom': bottom});

  @override
  Future<void> probe(String query) => _call('probe', {'query': query});

  @override
  Future<void> reopen() async {
    // The new key first: the page may be built again before the shell answers; the close goes out before it is.
    _round++;
    await _call('close');
  }

  @override
  Future<void> close() async {
    _open.remove(id);
    await _events.close();
    await _call('close');
  }
}

/// [CharSpeakSound] by the native side (`sound {id, token, action, rate?, pcm?}`, CharTable.swift's [CharTableSound]): the PCM
/// as bytes, no base64.
class _ChannelSound implements CharSpeakSound {
  _ChannelSound(this.id);
  final String id;

  Future<Object?> _sound(String action, String token, [Map<String, Object?> more = const {}]) =>
      charTableChannel.invokeMethod<Object?>('sound', {'id': id, 'token': token, 'action': action, ...more});

  @override
  Future<void> begin(String token, int rate) => _sound('begin', token, {'rate': rate});

  @override
  Future<void> feed(String token, Uint8List pcm) => _sound('feed', token, {'pcm': pcm});

  @override
  Future<Map<String, Object?>> end(String token) async {
    final r = await _sound('end', token);
    return r is Map ? {for (final e in r.entries) '${e.key}': e.value} : const {};
  }

  @override
  Future<void> stop(String token) => _sound('stop', token);
}
