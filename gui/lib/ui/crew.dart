import '../hub_client.dart';

/// Whether [row] is a 小弟 of [device]'s Host: the chain of who opened it, [maxCrewDepth] steps at most, reaches a Host's
/// terminal that is not dead. A Host's own terminal is not one. With no live Host there, nobody is (小弟 spec).
bool isCrew(TermRow row, List<TermRow> rows, String device) {
  if (row.hostAgent) return false;
  final seen = <String>{row.id};
  var cur = row;
  for (var i = 0; i < maxCrewDepth; i++) {
    final by = cur.by;
    if (by == null || by.dev != device) return false;
    final parent = rows.where((r) => r.id == by.term).firstOrNull;
    if (parent == null || !seen.add(parent.id)) return false;
    if (parent.hostAgent) return !parent.dead;
    cur = parent;
  }
  return false;
}

const maxCrewDepth = 8;

/// A confirmation that goes to the owner whoever asks: a card of rapp, one with an [TermPs.ask], or a kind that is a
/// permission, a question or an auth.
bool isAskLike(TermPs ps) =>
    ps.app == 'rapp' || ps.ask != null || ps.kind == 'permission' || ps.kind == 'question' || ps.kind == 'auth';
