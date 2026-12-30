// What the push needs of the phone itself (push spec §4, §5, §9): iOS on `rapp/ios` (gui/ios/Runner/IosPlugin.swift),
// Android on `rapp/android` (Alerts.kt). A tap comes as `pushTap {r, k?}` (iOS; `k: sec` for the security check's) or
// `alertsTap {id, term}` (Android; [pushSecTap] for both for the security check's); one made before Dart listened is
// kept by the native side and given by [PushNative.taken].
import 'dart:async';

import 'package:flutter/services.dart';

/// The APNs device token (hex) and its environment (`prod` or `dev`).
class PushToken {
  const PushToken(this.token, this.env);
  final String token, env;
}

/// No token: `no_entitlement` (this build has no push entitlement), `failed`.
class PushNativeError implements Exception {
  const PushNativeError(this.code);
  final String code;

  @override
  String toString() => 'push: $code';
}

/// The security check's notification on Android (plan 「安卓」): its `id` and `term`, given back by a tap. Never a device's
/// (those are digits).
const pushSecTap = 'sec';

/// What an iOS tap carries for a push of the security check (`k`: its `thread-id`).
const pushSecKind = 'sec';

abstract class PushNative {
  /// Asks for notifications (the system's prompt the first time); whether they are allowed.
  Future<bool> allow();

  /// iOS: registers with APNs and gives the device token, or a [PushNativeError].
  Future<PushToken> token();

  /// iOS: unregisters from APNs (the token stops working).
  Future<void> off();

  /// The tap that came before Dart listened (a cold start), once; null when none.
  Future<Map<String, Object?>?> taken();

  /// Removes rApp's delivered notifications.
  Future<void> clear();

  /// Taps as they happen.
  Stream<Map<String, Object?>> get taps;

  /// Android: the foreground service, its ongoing notification saying [count] devices are watched.
  Future<void> start(int count);
  Future<void> stop();

  /// Android: one notification for [n] needs on device [id]; a tap gives back [id] and [term].
  Future<void> notify(String id, int n, String term, int seq);

  /// Android: the security check's own notification, [n] 高 to look at (the count only); a tap gives back [pushSecTap].
  Future<void> notifySec(int n);

  /// Android: the vendor's background settings for this app (auto start, battery); whether one opened.
  Future<bool> vendor();
}

/// The words Android shows itself (the channels, the ongoing notification, a due one); from the ARB files.
class AlertWords {
  const AlertWords(
      {required this.title,
      required this.watching,
      required this.needs,
      required this.sec,
      required this.alertsChannel,
      required this.watchChannel,
      required this.secChannel});
  final String title;
  final String Function(int count) watching;
  final String Function(int n) needs;

  /// 「安全巡检：有 N 件要你看」.
  final String Function(int n) sec;
  final String alertsChannel, watchChannel;

  /// The security check's own channel (Android `sec`), to be turned off on its own in the system settings.
  final String secChannel;
}

Map<String, Object?> _map(Object? v) => v is Map ? {for (final e in v.entries) if (e.key is String) e.key as String: e.value} : const {};

class ChannelPushNative implements PushNative {
  ChannelPushNative({required this.ios, required MethodChannel channel, required this.taps, this.words, this.tokenWait = const Duration(seconds: 30)})
      : _ch = channel;

  /// How long APNs may take to give a token (no network: it never says).
  final Duration tokenWait;

  final bool ios;
  final MethodChannel _ch;
  @override
  final Stream<Map<String, Object?>> taps;

  /// Android only.
  final AlertWords Function()? words;

  @override
  Future<bool> allow() async {
    try {
      return await _ch.invokeMethod<bool>(ios ? 'pushAllow' : 'alertsAllow') ?? false;
    } on MissingPluginException {
      return false;
    }
  }

  @override
  Future<PushToken> token() async {
    try {
      final m = _map(await _ch.invokeMethod<Object?>('pushToken').timeout(tokenWait));
      final token = m['token'], env = m['env'];
      if (token is String && token.isNotEmpty && (env == 'prod' || env == 'dev')) return PushToken(token, env as String);
    } on PlatformException catch (e) {
      throw PushNativeError(e.code == 'no_entitlement' ? 'no_entitlement' : 'failed');
    } on MissingPluginException {
      throw const PushNativeError('failed');
    } on TimeoutException {
      throw const PushNativeError('failed');
    }
    throw const PushNativeError('failed');
  }

  @override
  Future<void> off() => _quiet('pushOff');

  @override
  Future<Map<String, Object?>?> taken() async {
    try {
      final v = await _ch.invokeMethod<Object?>(ios ? 'pushTaken' : 'alertsTaken');
      return v is Map ? _map(v) : null;
    } catch (_) {
      return null;
    }
  }

  @override
  Future<void> clear() => _quiet('pushClear');

  @override
  Future<void> start(int count) {
    final w = words?.call();
    return _quiet('alertsStart', {
      'count': count,
      if (w != null) ...{
        'title': w.title,
        'text': w.watching(count),
        'alertsChannel': w.alertsChannel,
        'watchChannel': w.watchChannel,
        'secChannel': w.secChannel,
      },
    });
  }

  @override
  Future<void> stop() => _quiet('alertsStop');

  @override
  Future<void> notify(String id, int n, String term, int seq) {
    final w = words?.call();
    return _quiet('alertsNotify', {
      'id': id,
      'n': n,
      'term': term,
      'seq': seq,
      if (w != null) ...{'title': w.title, 'text': w.needs(n), 'alertsChannel': w.alertsChannel},
    });
  }

  @override
  Future<void> notifySec(int n) {
    final w = words?.call();
    return _quiet('alertsNotify', {
      'id': pushSecTap,
      'n': n,
      'term': pushSecTap,
      'seq': 0,
      if (w != null) ...{'title': w.title, 'text': w.sec(n), 'secChannel': w.secChannel},
    });
  }

  @override
  Future<bool> vendor() async {
    try {
      return await _ch.invokeMethod<bool>('alertsVendor') ?? false;
    } catch (_) {
      return false;
    }
  }

  Future<void> _quiet(String method, [Object? args]) async {
    try {
      await _ch.invokeMethod<Object?>(method, args);
    } on MissingPluginException {
      // An older shell: nothing to do.
    }
  }
}
