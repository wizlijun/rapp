// The Host's place in a device's column on 全景 (host-card spec §4.1): its card first, above the default cards and
// the terminals, never under 「还有 N 个」 or 「其他 N」.
import 'package:flutter/foundation.dart' show TargetPlatform, defaultTargetPlatform;
import 'package:flutter/widgets.dart';

import '../host_presence.dart';
import '../host_profile_model.dart' show HostProfilesScope;
import '../term/term_id.dart' show isTermApp, termDisplayName;
import 'host_card_menu.dart';
import 'local_terms.dart' show termRowCard;
import 'main_state.dart';
import 'session_block.dart';
import 'session_model.dart';

/// [items] with the first one that [isHost] taken out, which comes back on its own; the rest keep their order. The
/// one place a column's Host card is picked out (spec §6), for every kind of column.
({T? host, List<T> rest}) pickHost<T>(List<T> items, bool Function(T) isHost) {
  final i = items.indexWhere(isHost);
  if (i < 0) return (host: null, rest: items);
  return (host: items[i], rest: [...items.take(i), ...items.skip(i + 1)]);
}

/// The terminal of device [deviceId]'s Host while it is on (its card then has the slot); null otherwise.
String? hostTermOf(MainState state, String deviceId) {
  final p = state.hostPresenceOf(deviceId);
  return p != null && p.kind == HostKind.on ? p.termId : null;
}

/// Whether [e] is the session of device [deviceId]'s Host terminal [hostTerm] (a text terminal).
bool isHostEntry(SessionEntry e, String? hostTerm) => hostTerm != null && isTermApp(e.app) && e.app == hostTerm;

/// Device [deviceId]'s Host card for the top of its column, keyed `host-slot-<deviceId>`; null unless its Host is on.
/// With [entry] (its terminal is open in this window, [outside] the scope) the session's card; else the terminal's
/// row, whose tap opens it (this machine's: brings its window to the front, where that can be done).
Widget? hostSlot(BuildContext context, MainState state, String deviceId, {SessionEntry? entry, bool outside = false}) {
  final p = state.hostPresenceOf(deviceId);
  if (p == null || p.kind != HostKind.on) return null;
  final profiles = HostProfilesScope.maybeOf(context);
  profiles?.touch(deviceId);
  final look = HostLook(deviceId: deviceId, name: p.name, model: p.model, avatar: profiles?.avatarOf(deviceId));
  final Widget card;
  if (entry != null) {
    card = SessionBlock(state: state, entry: entry, host: look, outside: outside);
  } else {
    final row = state.hostRowOf(deviceId);
    if (row == null) return null;
    final local = deviceId == state.localLoadId;
    final front = defaultTargetPlatform == TargetPlatform.macOS || defaultTargetPlatform == TargetPlatform.windows;
    final canOpen = state.hubUsable && !state.deviceOffline(deviceId);
    card = termRowCard(
      context,
      row,
      frameKey: Key('host-card-$deviceId'),
      host: look,
      onTap: local
          ? (front ? () => state.frontLocalTerm(row.id) : null)
          : (canOpen ? () => state.openOrSwitch(deviceId, row.id, termDisplayName(row.shown, row.host)) : null),
      strain: state.deviceStrain(deviceId),
      now: state.now(),
      onAnswer: (keys) => state.hub?.replyTerm(deviceId, row.id, seq: row.ps?.seq, keys: keys),
      onMenu: (c, at) => showHostCardMenu(c, state, deviceId, at),
      detailActions: hostDetailActions(state, deviceId),
    );
  }
  return KeyedSubtree(key: Key('host-slot-$deviceId'), child: card);
}
