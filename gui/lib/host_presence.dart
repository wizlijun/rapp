// How a device's Host is now (Host card spec §2): decided in one place, read by the device menu, the card and the
// phone home.
import 'components_model.dart';
import 'hub_client.dart' show TermRow;
import 'name_line.dart';

/// none: never set up here; off: set up but off (下岗); starting: on, its terminal not yet there; failed: on, and the
/// component says it did not come up; on: its terminal is there.
enum HostKind { none, off, starting, failed, on }

class HostPresence {
  const HostPresence(this.kind, this.name, {this.termId, this.reason, this.named = true});
  final HostKind kind;
  final String name;

  /// Whether [name] is the Host's own (profile or config); false when it is only the stand-in 「Host」, so the card
  /// title shows the device's name instead.
  final bool named;
  final String? termId, reason;
}

/// Null: show nothing for this device (unsupported, offline, list or answer not here yet).
HostPresence? decideHostPresence({
  required ComponentItem? host,
  required bool online,
  required bool? hasConfig,
  required bool oldService,
  required String? configuredDir,
  required TermRow? hostRow,
  String? profileName,
}) {
  if (!online || host == null || !host.supported || host.status == 'unsupported') return null;
  final configName = host.config?['name'];
  // On one line ([oneLineName]): a name saved before names were cleaned can have a line break in it.
  final own = [
    if (profileName != null) oneLineName(profileName),
    if (configName is String) oneLineName(configName),
  ].firstWhere((s) => s.isNotEmpty, orElse: () => '');
  final name = own.isEmpty ? 'Host' : own;
  final named = own.isNotEmpty;
  if (!host.on) {
    final bool? has = oldService ? configuredDir != null : hasConfig;
    if (has == null) return null;
    return HostPresence(has ? HostKind.off : HostKind.none, name, named: named);
  }
  if (hostRow != null) return HostPresence(HostKind.on, name, termId: hostRow.id, named: named);
  if (host.status == 'error' || host.status == 'degraded') {
    return HostPresence(HostKind.failed, name, reason: host.reason, named: named);
  }
  return HostPresence(HostKind.starting, name, named: named);
}
