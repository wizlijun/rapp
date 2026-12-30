// 推送通知 (iOS) and 后台提醒 (Android) on the phone (push spec §3, §3.1, §5, §8, §9).
//
// Nothing happens until the person turns the switch on: no permission prompt, no token, no gateway, no `push_reg`.
// iOS on: permission → APNs token → the gateway's ticket → a new push key → `push_reg` to every online device, and to each
// one as it comes online; again when the quiet hours, the muted sessions or the ticket change. Off: `push_reg {off}` to
// those online, the others once they are (kept in the file), APNs let go, key and ticket deleted. A ticket older than 7
// days is got again at start. Android on: permission → the foreground service → the hub's `alerts`, told whether the app
// is in front; a `push_due` is a local notification, and so is a `sec_due` (the security check's 高 count, its own one).
// A tap opens the app lock first, then goes to that session, or to 需要你 when it cannot be told which; one of the
// security check's (Android's own, or an iOS push of thread `sec`) to the 安全巡检 page.
import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';

import '../hub_client.dart';
import 'push_gateway.dart';
import 'push_native.dart';
import 'push_settings.dart';

/// What the hub does for the push.
abstract class PushHub {
  /// `push_reg` to device [id]; throws when it did not take it.
  Future<void> reg(String id, Map<String, Object?> body);

  /// `push_open`: `{ok, device, term, seq}`.
  Future<Map<String, dynamic>> open(String key, String r);

  /// `alerts` (Android).
  Future<void> alerts(Map<String, Object?> body);

  /// `push_due` and `sec_due` as the hub says them (Android).
  Stream<Map<String, dynamic>> get due;
}

/// [PushHub] over the app's hub, whichever it is now.
class HubPushLink implements PushHub {
  HubPushLink(this.hub);
  final HubClient? Function() hub;

  HubClient get _h => switch (hub()) { final h? when h.alive => h, _ => throw HubException('rapp-hub is not running') };

  @override
  Future<void> reg(String id, Map<String, Object?> body) => _h.pushReg(id, body);

  @override
  Future<Map<String, dynamic>> open(String key, String r) => _h.pushOpen(key, r);

  @override
  Future<void> alerts(Map<String, Object?> body) => _h.alerts(body);

  @override
  Stream<Map<String, dynamic>> get due => hub()?.pushDue ?? const Stream.empty();
}

enum PushStatus { off, on, working, denied, noEntitlement, notSetUp, failed }

/// A ticket older than this is got again when the app starts (spec §3.1).
const pushTicketRenew = Duration(days: 7);

class PushCoordinator extends ChangeNotifier {
  PushCoordinator({
    required this.ios,
    required this.file,
    required this.native,
    required this.gateway,
    required this.hub,
    required this.online,
    required this.muted,
    required this.go,
    required this.needsList,
    this.secPage,
    this.unlocked,
    DateTime Function()? clock,
    void Function(String)? log,
    this.retryAfter = const Duration(seconds: 30),
    bool front = true,
  })  : _clock = clock ?? DateTime.now,
        _front = front, // ignore: prefer_initializing_formals
        _log = log ?? ((_) {}),
        settings = PushSettings.load(file) {
    if (settings.on) status = PushStatus.on;
  }

  /// iOS (APNs through the gateway); false: Android's background alerts.
  final bool ios;
  final String file;
  final PushNative native;
  final PushGatewayApi gateway;
  final PushHub hub;

  /// The devices online now.
  final Iterable<String> Function() online;

  /// The sessions muted or ignored in 需要你, by device id.
  final Map<String, List<String>> Function() muted;

  /// To that session's card.
  final Future<void> Function(String device, String term) go;

  /// To 需要你.
  final void Function() needsList;

  /// To the 安全巡检 page; null: 需要你 instead.
  final void Function()? secPage;

  /// Completes once the app lock is open (at once when there is none or it is open).
  final Future<void> Function()? unlocked;

  final Duration retryAfter;
  final DateTime Function() _clock;
  final void Function(String) _log;

  PushSettings settings;
  PushStatus status = PushStatus.off;

  bool _front, _disposed = false, _again = false;
  Future<void>? _running;
  StreamSubscription<Map<String, Object?>>? _taps;
  StreamSubscription<Map<String, dynamic>>? _due;

  /// What each device was last sent this run (iOS), and when one last did not take it.
  final _sent = <String, String>{};
  final _failedAt = <String, DateTime>{};
  String? _alertsSent;
  int? _count;

  bool get busy => status == PushStatus.working;

  /// The app is ready (the hub up, the lock known): taps are heard, a tap that started the app is taken.
  Future<void> start() async {
    _taps ??= native.taps.listen((m) => unawaited(tap(m)));
    _due ??= hub.due.listen(_onDue);
    if (settings.on) {
      if (ios && (settings.issued == null || _clock().difference(settings.issued!) > pushTicketRenew)) await _renew();
      final pending = await native.taken();
      if (pending != null) unawaited(tap(pending));
    }
    await sync();
  }

  /// The switch.
  Future<void> setOn(bool on) async {
    if (on == settings.on || busy) return;
    if (on) return ios ? _onIos() : _onAndroid();
    settings.on = false;
    _sent.clear();
    _alertsSent = null;
    _count = null;
    if (ios) {
      settings.offPending.addAll({...settings.registered, ...online()});
      settings.registered.clear();
      settings
        ..key = null
        ..ticket = null
        ..issued = null;
      _save();
      await _try('push off', native.off);
    } else {
      _save();
      await _try('alerts off', () => hub.alerts({'on': false}));
      await _try('alerts stop', native.stop);
    }
    await _try('push clear', native.clear);
    _set(PushStatus.off);
    await sync();
  }

  Future<void> _onIos() async {
    _set(PushStatus.working);
    if (!await native.allow()) return _set(PushStatus.denied);
    final PushToken t;
    try {
      t = await native.token();
    } on PushNativeError catch (e) {
      return _set(e.code == 'no_entitlement' ? PushStatus.noEntitlement : PushStatus.failed);
    }
    final String ticket;
    try {
      ticket = await gateway.ticket(token: t.token, env: t.env);
    } on PushGatewayError catch (e) {
      await _try('push off', native.off);
      return _set(e.code == 'push_not_set_up' ? PushStatus.notSetUp : PushStatus.failed);
    }
    settings
      ..on = true
      ..ticket = ticket
      ..issued = _clock()
      ..key = newPushKey();
    _save();
    _sent.clear();
    _set(PushStatus.on);
    await sync();
  }

  Future<void> _onAndroid() async {
    _set(PushStatus.working);
    if (!await native.allow()) return _set(PushStatus.denied);
    settings.on = true;
    _save();
    _set(PushStatus.on);
    await sync();
  }

  /// A new ticket for the same phone; the old one stays when this fails (the gateway takes it for 30 days).
  Future<void> _renew() async {
    try {
      final t = await native.token();
      settings
        ..ticket = await gateway.ticket(token: t.token, env: t.env)
        ..issued = _clock();
      _save();
      _sent.clear();
    } catch (e) {
      _log('推送票没续上: $e');
    }
  }

  /// 安静时段 changed.
  Future<void> setQuiet({bool? on, int? from, int? to}) async {
    settings
      ..quietOn = on ?? settings.quietOn
      ..quietFrom = from ?? settings.quietFrom
      ..quietTo = to ?? settings.quietTo;
    _save();
    notifyListeners();
    await sync();
  }

  /// The app came to the front or went behind it.
  void front(bool inFront) {
    _front = inFront;
    if (!settings.on) return;
    if (inFront) unawaited(_try('push clear', native.clear));
    if (!ios) unawaited(sync());
  }

  /// Devices, muted sessions or the time zone may have changed: what each device should have, sent where it differs.
  Future<void> sync() {
    if (_running case final r?) {
      _again = true;
      return r;
    }
    return _running = _loop();
  }

  Future<void> _loop() async {
    try {
      do {
        _again = false;
        await _syncOnce();
      } while (_again && !_disposed);
    } finally {
      _running = null;
    }
  }

  bool _waiting(String id) {
    final at = _failedAt[id];
    return at != null && _clock().difference(at) < retryAfter;
  }

  Future<void> _syncOnce() async {
    if (_disposed) return;
    final up = online().toSet();
    final reg = ios && settings.on && settings.ticket != null && settings.key != null;
    for (final id in [...settings.offPending]) {
      if (!up.contains(id) || _waiting(id) || reg) continue;
      try {
        await hub.reg(id, {'on': false});
        settings.offPending.remove(id);
        _failedAt.remove(id);
        _save();
      } catch (e) {
        _failedAt[id] = _clock();
        _log('推送登记没删掉 ($id): $e');
      }
    }
    if (!settings.on) return;
    final tz = _clock().timeZoneOffset.inMinutes;
    final quiet = settings.quietOn ? [settings.quietFrom, settings.quietTo] : null;
    final mutedNow = muted();
    if (!ios) {
      if (up.length != _count) {
        _count = up.length;
        await _try('alerts start', () => native.start(up.length));
      }
      final body = {'on': true, 'fg': _front, 'quiet': quiet, 'tz': tz, 'muted': {for (final e in mutedNow.entries) e.key: ([...e.value]..sort())}};
      final sig = jsonEncode(body);
      if (sig == _alertsSent) return;
      try {
        await hub.alerts(body);
        _alertsSent = sig;
      } catch (e) {
        _log('后台提醒没告诉 hub: $e');
      }
      return;
    }
    if (!reg) return;
    for (final id in up) {
      final body = <String, Object?>{
        'on': true,
        'ticket': settings.ticket,
        'key': settings.key,
        'quiet': ?quiet,
        'tz': tz,
        'muted': [...?mutedNow[id]]..sort(),
      };
      final sig = jsonEncode(body);
      if (_sent[id] == sig || _waiting(id)) continue;
      try {
        await hub.reg(id, body);
        _sent[id] = sig;
        _failedAt.remove(id);
        final fresh = settings.registered.add(id);
        if (settings.offPending.remove(id) || fresh) _save();
      } catch (e) {
        _failedAt[id] = _clock();
        _log('推送登记没送到 ($id): $e');
      }
      if (_disposed || !settings.on) return;
    }
  }

  void _onDue(Map<String, dynamic> m) {
    if (ios || !settings.on) return;
    if (m['event'] == 'sec_due') {
      if (m['n'] case final int n when n > 0) unawaited(_try('alerts notify sec', () => native.notifySec(n)));
      return;
    }
    final id = m['id'], n = m['n'], term = m['term'], seq = m['seq'];
    if (id is! String || n is! int || term is! String) return;
    unawaited(_try('alerts notify', () => native.notify(id, n, term, seq is int ? seq : 0)));
  }

  /// A tapped notification: `{r, k?}` (iOS) or `{id, term}` (Android).
  Future<void> tap(Map<String, Object?> m) async {
    if (!settings.on || _disposed) return;
    await unlocked?.call();
    if (_disposed) return;
    if (ios ? m['k'] == pushSecKind : m['id'] == pushSecTap) return (secPage ?? needsList)();
    if (!ios) {
      final id = m['id'], term = m['term'];
      if (id is String && term is String && id.isNotEmpty && term.isNotEmpty) return go(id, term);
      return needsList();
    }
    final r = m['r'], key = settings.key;
    if (r is! String || r.isEmpty || key == null) return needsList();
    Map<String, dynamic> res;
    try {
      res = await hub.open(key, r);
    } catch (e) {
      _log('推送没解开: $e');
      return needsList();
    }
    final device = res['device'], term = res['term'];
    if (res['ok'] == true && device is String && term is String) return go(device, term);
    needsList();
  }

  /// Android: the vendor's background settings.
  Future<bool> openVendor() => native.vendor();

  void _set(PushStatus s) {
    status = s;
    if (!_disposed) notifyListeners();
  }

  void _save() {
    try {
      settings.save(file);
    } catch (e) {
      _log('push-phone.json 没写上: $e');
    }
  }

  Future<void> _try(String what, Future<void> Function() f) async {
    try {
      await f();
    } catch (e) {
      _log('$what: $e');
    }
  }

  @override
  void dispose() {
    _disposed = true;
    unawaited(_taps?.cancel());
    unawaited(_due?.cancel());
    super.dispose();
  }
}
