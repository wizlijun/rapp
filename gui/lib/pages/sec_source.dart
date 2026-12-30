// Where the 安全巡检 page reads and asks (security patrol spec §5.2): this computer's service, or, on a phone, a device the
// hub knows (the one that sums up). The page and its detail ask a [SecSource] the same way for both, so a test or a
// shot hands it a fake.
import '../hub_client.dart';
import '../platform_caps.dart';
import '../service_client.dart';
import '../ui/main_state.dart';
import 'sec_model.dart';

abstract class SecSource {
  /// 定时巡检 can be switched here: a computer with its own service. A phone only reads and asks (spec §5.2).
  bool get canSwitch;

  /// The findings of the last [days], the allow list and the status. Findings live on the device that sums up.
  Future<SecList> list({int days = 7});

  /// 现在查一次, on the device that sums up.
  Future<SecScan> scan();

  /// 定时巡检 on ([take]: from the device that holds it) or off here.
  Future<SecSwitch> setOn(bool on, {bool take = false});

  /// A button of finding [id] ([act]: `ok`, `quiet`, `mine`, `seen`); the finding after it, when the reply has it.
  Future<SecFinding?> act(String id, String act, {int? days});

  /// 交给 Host (spec §5.3「谁开」): [text] to this computer's Host; throws when it did not take it. Only where
  /// [canSwitch]: a phone has no Host of its own.
  Future<void> handToHost(String text);

  /// 吊销这台 (P4 plan design 3): revokes [target] (a fingerprint, its start, or an ID) on the relay. Always from this
  /// computer's own service, wherever the findings are summed up; only where [canSwitch]: a phone cannot.
  Future<SecRevoke> revoke(String target);
}

/// This computer, through its service. When another device sums up, the findings and the allow list are read from
/// there (`sec_ls` with `device`), and 现在查一次 and the buttons go there; the status stays this one's. When this one
/// sums up (or nobody does), nothing names a device.
class LocalSecSource implements SecSource {
  LocalSecSource(this.monitor, {this.onRevoked});
  final ServiceMonitor monitor;

  /// After a device was revoked here: the device list reads the hosts and the relay's list again.
  final Future<void> Function()? onRevoked;

  /// The other device that summed up when last read; null when this one does, or nobody.
  String? _elsewhere;

  static String? _elsewhereOf(SecStatus s) {
    final d = s.summarizer?.device;
    return s.elsewhere && d != null && d.isNotEmpty ? d : null;
  }

  @override
  bool get canSwitch => true;

  @override
  Future<SecList> list({int days = 7}) async {
    final here = await monitor.secLs(days: days);
    final s = _elsewhere = _elsewhereOf(here.status);
    if (s == null) return here;
    try {
      final there = await monitor.secLs(days: days, device: s);
      return SecList(findings: there.findings, allow: there.allow, status: here.status);
    } catch (_) {
      // That device is off or too old: this one's status still says who checks.
      return here;
    }
  }

  @override
  Future<SecScan> scan() async {
    if (_elsewhere case final s?) return monitor.secScan(device: s);
    final r = await monitor.secScan();
    final st = r.status;
    if (r.error != null || st == null || st.me) return r;
    // Not summed up here (the relay-only answer): not a run of this one. Run where it sums up, if anywhere.
    final s = _elsewhere = _elsewhereOf(st);
    if (s != null) return monitor.secScan(device: s);
    return SecScan(elsewhere: st.summarizer ?? const SecWho('', ''), error: 'not_summarizer');
  }

  @override
  Future<SecSwitch> setOn(bool on, {bool take = false}) async =>
      on ? monitor.secOn(take: take) : SecSwitch(status: await monitor.secOff());

  @override
  Future<SecFinding?> act(String id, String act, {int? days}) =>
      monitor.secAct(device: _elsewhere, id: id, act: act, days: days);

  @override
  Future<void> handToHost(String text) => monitor.hostSend(text);

  @override
  Future<SecRevoke> revoke(String target) async {
    final r = await monitor.secRevoke(target);
    if (r.ok) await onRevoked?.call();
    return r;
  }
}

/// A phone's (or a computer without a service of its own): asks the devices [devices] names, in order, until one
/// answers; when it names another as the one that sums up, that one is asked, and 现在查一次 and the buttons go there.
class HubSecSource implements SecSource {
  HubSecSource(this.hub, {required this.devices});
  final HubClient hub;
  final List<String> Function() devices;

  /// The device that answered last, and the one that sums up as it said.
  String? _asked, _summarizer;

  @override
  bool get canSwitch => false;

  @override
  Future<SecList> list({int days = 7}) async {
    final ids = devices();
    final order = [if (_summarizer case final s? when ids.contains(s)) s, for (final id in ids) if (id != _summarizer) id];
    Object? last;
    for (final id in order) {
      try {
        var l = await hub.secLs(id, days: days);
        _asked = id;
        final s = l.status.summarizer?.device;
        _summarizer = s != null && s.isNotEmpty ? s : null;
        if (_summarizer != null && _summarizer != id && ids.contains(_summarizer)) {
          try {
            l = await hub.secLs(_summarizer!, days: days);
            _asked = _summarizer;
          } catch (_) {}
        }
        return l;
      } catch (e) {
        last = e;
      }
    }
    if (last != null) throw last;
    return const SecList();
  }

  String? get _to => _summarizer ?? _asked;

  @override
  Future<SecScan> scan() async {
    final to = _to;
    return to == null ? const SecScan(elsewhere: SecWho('', ''), error: 'not_summarizer') : hub.secScan(to);
  }

  @override
  Future<SecSwitch> setOn(bool on, {bool take = false}) => throw UnsupportedError('a phone does not sum up');

  @override
  Future<SecFinding?> act(String id, String act, {int? days}) async {
    final to = _to;
    return to == null ? null : hub.secAct(to, id, act, days: days);
  }

  @override
  Future<void> handToHost(String text) => throw UnsupportedError('a phone has no Host of its own');

  @override
  Future<SecRevoke> revoke(String target) => throw UnsupportedError('a phone does not revoke');
}

/// The page's source for [state]: this computer's service where it has one, else the devices the hub knows (online
/// first); null with neither.
SecSource? secSourceOf(MainState state) {
  final m = state.monitor;
  if (m != null && caps.hasService) return LocalSecSource(m, onRevoked: state.afterRevoke);
  final hub = state.hub;
  if (hub == null) return null;
  return HubSecSource(hub, devices: () {
    final ids = [for (final h in hub.hosts) if (h.id != state.localLoadId) h.id];
    return [...ids.where((id) => !state.deviceOffline(id)), ...ids.where(state.deviceOffline)];
  });
}
