// 推送通知 (iOS) / 后台提醒 (Android) on this phone (push spec §3.1, §8): kept in `local/push-phone.json` (0600). Off by
// default: until the switch is on nothing is asked of the system, the gateway or any device.
import 'dart:convert';
import 'dart:io';
import 'dart:math';

import '../data_dir.dart' show writePrivate;

/// The file in the phone's local folder.
const pushPhoneFile = 'push-phone.json';

class PushSettings {
  /// The switch.
  bool on = false;

  /// 安静时段: off by default; [quietFrom] to [quietTo] in minutes after midnight, phone time (may cross midnight).
  bool quietOn = false;
  int quietFrom = 23 * 60;
  int quietTo = 8 * 60;

  /// iOS: this phone's push key (32 random bytes, base64url without padding) and the gateway's ticket, with when it was
  /// given. Gone when the switch goes off.
  String? key;
  String? ticket;
  DateTime? issued;

  /// Devices that may still hold this phone's registration: each gets `push_reg {off}` once it is online.
  Set<String> offPending = {};

  /// Devices that took this phone's registration (iOS).
  Set<String> registered = {};

  Map<String, Object?> toJson() => {
        'on': on,
        'quiet_on': quietOn,
        'quiet_from': quietFrom,
        'quiet_to': quietTo,
        'key': ?key,
        'ticket': ?ticket,
        if (issued case final i?) 'issued': i.millisecondsSinceEpoch,
        'off_pending': [...offPending]..sort(),
        'registered': [...registered]..sort(),
      };

  /// What [path] holds; the defaults when it is missing or unreadable.
  static PushSettings load(String path) {
    final s = PushSettings();
    Object? j;
    try {
      j = jsonDecode(File(path).readAsStringSync());
    } catch (_) {
      return s;
    }
    if (j is! Map) return s;
    final Map m = j;
    bool flag(String k) => m[k] == true;
    int? minute(String k) => switch (m[k]) { final int v when v >= 0 && v < 1440 => v, _ => null };
    String? word(String k) => switch (m[k]) { final String v when v.isNotEmpty => v, _ => null };
    Set<String> ids(String k) => {for (final v in (m[k] is List ? m[k] as List : const [])) if (v is String) v};
    s
      ..on = flag('on')
      ..quietOn = flag('quiet_on')
      ..quietFrom = minute('quiet_from') ?? s.quietFrom
      ..quietTo = minute('quiet_to') ?? s.quietTo
      ..key = word('key')
      ..ticket = word('ticket')
      ..issued = m['issued'] is int ? DateTime.fromMillisecondsSinceEpoch(m['issued'] as int) : null
      ..offPending = ids('off_pending')
      ..registered = ids('registered');
    return s;
  }

  void save(String path) => writePrivate(path, utf8.encode(jsonEncode(toJson())));
}

/// A new push key: 32 random bytes, base64url without padding (what `rapp_push::key_of` reads).
String newPushKey([Random? random]) {
  final r = random ?? Random.secure();
  return base64Url.encode([for (var i = 0; i < 32; i++) r.nextInt(256)]).replaceAll('=', '');
}
