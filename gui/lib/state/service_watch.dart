// 公共服务连不上的提示条（spec 2026-12-18-rapp-service-down-banner）: for the relay, the center service and the share
// link service, whether to show the bar (needed, and down 30 s on end), why, since when, and 「中继恢复了」 after.
// The bar itself is ui/service_bar.dart; MainState feeds the readings.
import 'dart:async';

import 'package:flutter/foundation.dart';

import '../l10n/root/root_now.dart';
import 'state_link.dart' show StateLinkError;

enum PublicService { relay, center, shareLink }

/// Down this long on end, while it is needed, before the bar shows (§3.2).
const serviceDownAfter = Duration(seconds: 30);

/// How long 「中继恢复了」 stays where the bar was.
const recoveredShownFor = Duration(seconds: 8);

/// The share link service is only used now and then: with no link tried for this long, nothing is known of it.
const shareLinkForgetAfter = Duration(minutes: 10);

String serviceName(PublicService s) => switch (s) {
      PublicService.relay => rootNow.serviceWatchRelay,
      PublicService.center => rootNow.serviceWatchCenter,
      PublicService.shareLink => rootNow.serviceWatchShareLink,
    };

/// What the outage stops, after the address and the cause.
String _serviceEffect(PublicService s) => switch (s) {
      PublicService.relay => rootNow.serviceWatchRelayEffect,
      PublicService.center => rootNow.serviceWatchCenterEffect,
      PublicService.shareLink => rootNow.serviceWatchShareLinkEffect,
    };

String get causeTimeout => rootNow.serviceWatchCauseTimeout;
String get causeRefused => rootNow.serviceWatchCauseRefused;
String get causeKey => rootNow.serviceWatchCauseKey;
String get causeDns => rootNow.serviceWatchCauseDns;
String get causeUnknown => rootNow.serviceWatchCauseUnknown;

/// The cause of [raw] in a few words (§3.3): one of the four kinds, else [raw] itself without its prefixes.
String serviceCause(Object? raw) {
  if (raw == null) return causeUnknown;
  if (raw is StateLinkError) return raw.status == 0 ? causeTimeout : rootNow.serviceWatchHttpStatus(raw.status);
  var s = '$raw'.trim();
  // An exception's own name goes, the words stay.
  s = s.replaceFirst(RegExp(r'^(SocketException|HttpException|HandshakeException|TlsException|ClientException|TimeoutException):\s*'), '');
  final l = s.toLowerCase();
  bool has(List<String> words) => words.any(l.contains);
  final raw0 = '$raw'.toLowerCase();
  if (raw0.startsWith('handshakeexception') || raw0.startsWith('tlsexception')) return causeKey;
  if (has(['identity mismatch', 'bad key', 'key changed', 'certificate', 'handshake', 'crypto', 'tls'])) return causeKey;
  if (has(['failed host lookup', 'failed to lookup', 'lookup', 'nodename nor servname', 'name or service not known',
      'no address associated', 'invalid dns', 'dns'])) {
    return causeDns;
  }
  if (has(['refused', 'os error 61', 'os error 111', 'os error 10061', 'errno = 61', 'errno = 111'])) return causeRefused;
  if (raw0.startsWith('timeoutexception') || has(['timed out', 'timeout', 'no reply'])) return causeTimeout;
  if (l.isEmpty) return causeUnknown;
  for (final p in ['relay unreachable: ', 'rapp-client: ', 'rapp-hub: ', 'host says: ', 'relay: ']) {
    if (s.toLowerCase().startsWith(p)) s = s.substring(p.length);
  }
  if (s == 'no worker') return rootNow.serviceWatchNoAnswer;
  return s.length > 80 ? '${s.substring(0, 80)}…' : s;
}

/// The bar's line (§3.4): 「中继连不上（<地址>，<原因>），走中继的设备暂时连不上；同一局域网的照常用」.
String serviceDownLine(PublicService s, {String? addr, Object? error, String? effect}) {
  final cause = serviceCause(error);
  final where = addr != null && addr.isNotEmpty ? rootNow.serviceWatchWhere(addr, cause) : cause;
  return effect == null
      ? rootNow.serviceWatchDown(serviceName(s), where, _serviceEffect(s))
      : rootNow.serviceWatchLocalDown(where, effect);
}

String serviceRecoveredLine(PublicService s) => rootNow.serviceWatchRecovered(serviceName(s));

/// 14:02:10.
String clockWords(DateTime t) => [t.hour, t.minute, t.second].map((n) => n.toString().padLeft(2, '0')).join(':');

/// What the bar's details say, line by line (§3.4).
List<String> serviceDetailLines(PublicService s, ServiceOutage o, DateTime now) {
  final since = o.downSince;
  final next = o.nextTry;
  final affected = switch (s) {
    PublicService.relay => o.affected.isEmpty
        ? rootNow.serviceWatchAffectedNone
        : rootNow.serviceWatchAffectedDevices(o.affected.join(rootNow.serviceWatchListSep)),
    PublicService.center => rootNow.serviceWatchAffectedCenter,
    PublicService.shareLink => rootNow.serviceWatchAffectedShareLink,
  };
  final String retry;
  if (s == PublicService.shareLink) {
    retry = rootNow.serviceWatchRetryShareLink;
  } else if (next != null && next.isAfter(now)) {
    retry = rootNow.serviceWatchRetryAt(clockWords(next), (next.difference(now).inMilliseconds + 999) ~/ 1000);
  } else {
    retry = rootNow.serviceWatchRetrying;
  }
  return [
    if (since != null) rootNow.serviceWatchDownSince(clockWords(since)),
    o.lastOk == null ? rootNow.serviceWatchNeverConnected : rootNow.serviceWatchLastOk(clockWords(o.lastOk!)),
    affected,
    retry,
  ];
}

/// One look at a service: whether anything needs it now, and whether it got through (null: cannot tell, keep what
/// was known).
class ServiceReading {
  const ServiceReading({required this.needed, this.ok, this.error, this.addr, this.nextTry, this.affected = const [], this.effect});
  final bool needed;
  final bool? ok;
  final Object? error;
  final String? addr;
  final DateTime? nextTry;

  /// Devices it keeps away (the relay's), by name.
  final List<String> affected;

  /// What the outage stops, when not the service's usual words (only this computer's way out to the relay).
  final String? effect;
}

/// What is known of one service's outage.
class ServiceOutage {
  /// The first failure of this run of failures; null while it works.
  DateTime? downSince;
  DateTime? lastOk;
  Object? error;
  String? addr;
  DateTime? nextTry;
  List<String> affected = const [];
  String? effect;

  /// The bar is up (down long enough while needed).
  bool shown = false;

  /// The user put it away for this outage: only the small mark stays.
  bool collapsed = false;

  /// The details are open.
  bool expanded = false;

  /// It came back after the bar was up: 「…恢复了」 until [recoveredShownFor] after.
  DateTime? recoveredAt;

  /// Last fed with [ServiceReading.needed] (the share link service is forgotten [shareLinkForgetAfter] after).
  DateTime? neededAt;

  String get _sig => '$downSince|$lastOk|$error|$addr|$nextTry|${affected.join(',')}|$effect|$shown|$collapsed|$expanded|$recoveredAt';
}

class ServiceWatch extends ChangeNotifier {
  ServiceWatch({DateTime Function()? clock, this.downAfter = serviceDownAfter}) : _clock = clock ?? DateTime.now;

  final DateTime Function() _clock;
  final Duration downAfter;
  final Map<PublicService, ServiceOutage> _all = {for (final s in PublicService.values) s: ServiceOutage()};

  /// What 「重试」 does for each service (set by MainState).
  final Map<PublicService, Future<void> Function()> retries = {};

  Timer? _timer;
  bool _disposed = false;

  ServiceOutage of(PublicService s) => _all[s]!;

  /// The services whose bar is up and not put away, in [PublicService] order.
  List<PublicService> get bars => [for (final s in PublicService.values) if (of(s).shown && !of(s).collapsed) s];

  /// The services put away while still down: the small mark.
  List<PublicService> get marks => [for (final s in PublicService.values) if (of(s).shown && of(s).collapsed) s];

  /// The services that just came back.
  List<PublicService> get recovered => [for (final s in PublicService.values) if (of(s).recoveredAt != null) s];

  /// Down long enough to tell (bar up, or put away).
  bool down(PublicService s) => of(s).shown;

  void feed(PublicService s, ServiceReading r) {
    final o = of(s);
    final before = o._sig;
    final now = _clock();
    if (r.ok == true) o.lastOk = now;
    if (r.needed) o.neededAt = now;
    if (!r.needed && s != PublicService.shareLink) {
      // Nothing needs it (any more): no bar, and nothing to say came back.
      _reset(o);
    } else if (r.ok == false) {
      o.downSince ??= now;
      o.error = r.error ?? o.error;
      o.addr = r.addr ?? o.addr;
      o.nextTry = r.nextTry;
      o.affected = r.affected;
      o.effect = r.effect;
      o.recoveredAt = null;
    } else if (r.ok == true) {
      if (o.shown) o.recoveredAt = now;
      _reset(o);
    } else {
      o.addr = r.addr ?? o.addr;
      o.affected = r.affected;
    }
    _evaluate(now);
    if (o._sig != before) _changed();
  }

  void _reset(ServiceOutage o) {
    o.downSince = null;
    o.shown = false;
    o.collapsed = false;
    o.expanded = false;
    o.nextTry = null;
    o.affected = const [];
  }

  /// Looks at the clock again (the bar's time to show, 「恢复了」 to go).
  void tick() => _tick(_clock());

  /// [at]: when the timer that calls it was set to go off; the clock may say a little less (a test's own clock), and
  /// the timer going off is what says that time has come.
  void _tick(DateTime at) {
    final c = _clock();
    final now = c.isAfter(at) ? c : at;
    final before = [for (final o in _all.values) o._sig].join(';');
    _evaluate(now);
    // Open details count down to the next try.
    final counting = _all.values.any((o) => o.shown && o.expanded && o.nextTry != null && o.nextTry!.isAfter(now));
    if (counting || [for (final o in _all.values) o._sig].join(';') != before) _changed();
  }

  /// The clock the watch reads (the bar's details count from it).
  DateTime now() => _clock();

  void collapse(PublicService s) {
    of(s)
      ..collapsed = true
      ..expanded = false;
    _changed();
  }

  void expand(PublicService s, [bool open = true]) {
    of(s)
      ..collapsed = false
      ..expanded = open;
    _changed();
  }

  Future<void> retry(PublicService s) async {
    final f = retries[s];
    if (f != null) await f();
  }

  void _evaluate(DateTime now) {
    DateTime? wake;
    void at(DateTime t) => wake = wake == null || t.isBefore(wake!) ? t : wake;
    for (final e in _all.entries) {
      final o = e.value;
      if (e.key == PublicService.shareLink && o.neededAt != null) {
        final forget = o.neededAt!.add(shareLinkForgetAfter);
        if (!now.isBefore(forget)) {
          _reset(o);
          o.neededAt = null;
        } else if (o.downSince != null) {
          at(forget);
        }
      }
      final since = o.downSince;
      if (since != null && !o.shown) {
        final due = since.add(downAfter);
        if (!now.isBefore(due)) {
          o.shown = true;
        } else {
          at(due);
        }
      }
      final back = o.recoveredAt;
      if (back != null) {
        final gone = back.add(recoveredShownFor);
        if (!now.isBefore(gone)) {
          o.recoveredAt = null;
        } else {
          at(gone);
        }
      }
      // The retry countdown in the details moves with the clock.
      if (o.shown && o.expanded && o.nextTry != null && o.nextTry!.isAfter(now)) at(now.add(const Duration(seconds: 1)));
    }
    _timer?.cancel();
    _timer = null;
    final w = wake;
    if (w != null && !_disposed) {
      final d = w.difference(now);
      // In the root zone: a widget test's fake clock does not hold it as pending work (tests call [tick] themselves),
      // and in the app it is the same timer.
      _timer = Zone.root.createTimer(d.isNegative ? Duration.zero : d + const Duration(milliseconds: 1), () => _tick(w));
    }
  }

  void _changed() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _timer?.cancel();
    super.dispose();
  }
}
