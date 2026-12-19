// The Host's place in a device's column on 全景 (host-card spec §4.1): its card first, above the default cards and
// the terminals, never under 「还有 N 个」 or 「其他 N」.
import 'package:flutter/widgets.dart';

import '../host_presence.dart';
import '../host_profile_model.dart' show HostProfilesScope;
import '../hub_client.dart' show TermRow;
import '../l10n/words.dart';
import '../term/term_id.dart' show isTermApp, termDisplayName;
import 'adopt_drag.dart' show AdoptDropKind, AdoptDropTarget;
import 'card_reveal.dart';
import 'host_card_menu.dart';
import 'card_menu.dart' show CardMenuAction;
import 'local_terms.dart' show termRowCard;
import 'main_state.dart';
import 'risk_mark.dart' show riskAction;
import 'session_block.dart';
import 'session_model.dart';
import 'working_line.dart' show Strain;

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

/// The Host look of device [deviceId]'s card for its presence [p]: the name it says, the avatar from the profile.
HostLook hostLookOf(BuildContext context, HostPresence p, String deviceId, {String? deviceName}) {
  final profiles = HostProfilesScope.maybeOf(context);
  profiles?.touch(deviceId);
  return HostLook(deviceId: deviceId, name: p.named || deviceName == null ? p.name : deviceName, avatar: profiles?.avatarOf(deviceId));
}

/// How 本机's column wires its terminal rows, which its Host card's row takes too: [onFront] brings a terminal's window
/// to the front (null where that cannot be done), [onAnswer] answers the card of rapp on one, [onReset] is a row's
/// 复位窗口 (SF-261211-03).
typedef LocalRowWiring = ({
  void Function(String term)? onFront,
  void Function(TermRow row, List<String> keys)? onAnswer,
  void Function(String term)? onReset,
  CardMenuAction Function(TermRow row)? onQuit,
  CardMenuAction? Function(TermRow row)? onRisk,
  CardMenuAction? Function(TermRow row)? onAdopt,
});

/// Device [deviceId]'s Host card for the top of its column, keyed `host-slot-<deviceId>` and shown when asked
/// ([CardReveal]); null unless its Host is on. With [entry] (its terminal is open in this window, or standing) the
/// session's card, tapped as one in the scope even when it is not there: the Host belongs to no project, and opening it
/// puts it in none. Else the terminal's row at [strain]: on this machine ([local], the column's own wiring) a tap
/// brings its window to the front, elsewhere it opens it.
Widget? hostSlot(
  BuildContext context,
  MainState state,
  String deviceId, {
  required Strain strain,
  SessionEntry? entry,
  LocalRowWiring? local,
}) {
  final p = state.hostPresenceOf(deviceId);
  if (p == null || p.kind != HostKind.on) return null;
  final look = hostLookOf(context, p, deviceId, deviceName: state.deviceName(deviceId));
  final Widget card;
  if (entry != null) {
    card = SessionBlock(state: state, entry: entry, host: look);
  } else {
    final row = state.hostRowOf(deviceId);
    if (row == null) return null;
    final canOpen = state.hubUsable && !state.deviceOffline(deviceId);
    final front = local?.onFront, answer = local?.onAnswer;
    card = termRowCard(
      context,
      row,
      frameKey: Key('host-card-$deviceId'),
      host: look,
      onTap: local != null
          ? (front == null ? null : () => front(row.id))
          : (canOpen
              // It belongs to no project: opening it puts it in none.
              ? () => state.openOrSwitch(deviceId, row.id, termDisplayName(row.shown, row.host), tagCurrentProject: false)
              : null),
      strain: strain,
      now: state.now(),
      policy: state.modelPolicyOf(deviceId),
      onAnswer: local != null
          ? (answer == null ? null : (keys) => answer(row, keys))
          : (keys) => state.hub?.replyTerm(deviceId, row.id, seq: row.ps?.seq, keys: keys),
      menu: (d) => hostCardMenu(state, deviceId,
          detail: d,
          labels: hostLabels(state, deviceId, row),
          onReset: switch (local?.onReset) { final r? => () => r(row.id), _ => null },
          risk: riskAction(state, deviceId, row, offOnly: true),
          words: context.uiAWords),
    );
  }
  final key = 'host-slot-$deviceId';
  // Where a text terminal of this device is dragged to hand it to the Host (adopt-term spec §2.2.1).
  final target = AdoptDropTarget(state: state, device: deviceId, kind: AdoptDropKind.host, child: card);
  return CardReveal(cardKey: key, revealing: state.revealing, child: KeyedSubtree(key: Key(key), child: target));
}
