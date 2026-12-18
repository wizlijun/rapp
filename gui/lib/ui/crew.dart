import '../hub_client.dart';

/// How a terminal is the Host's (adopt-term spec §2.1.3).
enum HostWhose {
  /// The Host opened it, or one that it opened did: its 小弟.
  host,

  /// It was handed to the Host, or one handed to it opened it: a question in it goes to the owner.
  adopted,
}

/// The most steps up the chain of who opened a terminal.
const maxCrewDepth = 8;

/// Who is the Host's (adopt-term spec §2.1.3), the one rule of `rust/patrol/src/people.rs` (`host_people`), with the same
/// cases (`rust/patrol/testdata/host_people.json`): on device [dev], the terminal T is the Host's when [rows] have a Host
/// terminal H (`hostAgent`, not dead), T is not H, and from T up the chain of who opened it (each step on [dev], at most
/// [maxCrewDepth] steps, never round in a circle) a row [TermRow.adopted] is met on the way (T itself too), or H is reached.
/// Which came first says how. [old]: rows of an earlier look, which still count when gone. Parents are looked for in [rows]
/// first. Empty without a live Host terminal. With no [dev], the device of a step is not looked at.
Map<String, HostWhose> hostPeople(String? dev, List<TermRow> rows, {List<TermRow> old = const []}) {
  final hosts = {for (final r in rows) if (r.hostAgent && !r.dead) r.id};
  final out = <String, HostWhose>{};
  if (hosts.isEmpty) return out;
  final ids = {for (final r in rows) r.id};
  final all = [...rows, for (final o in old) if (!ids.contains(o.id)) o];
  final byId = <String, TermRow>{};
  for (final r in all) {
    byId.putIfAbsent(r.id, () => r);
  }
  for (final t in all) {
    if (hosts.contains(t.id) || t.hostAgent) continue;
    final w = _whose(dev, hosts, t, byId);
    if (w != null) out[t.id] = w;
  }
  return out;
}

/// How [row] on [device] is the Host's among [rows] ([hostPeople] for one row); null when it is not.
HostWhose? hostWhoseOf(TermRow row, List<TermRow> rows, String device) {
  if (row.hostAgent) return null;
  final hosts = {for (final r in rows) if (r.hostAgent && !r.dead) r.id};
  if (hosts.isEmpty || hosts.contains(row.id)) return null;
  final byId = <String, TermRow>{};
  for (final r in rows) {
    byId.putIfAbsent(r.id, () => r);
  }
  return _whose(device, hosts, row, byId);
}

HostWhose? _whose(String? dev, Set<String> hosts, TermRow t, Map<String, TermRow> byId) {
  final seen = <String>{};
  var cur = t;
  for (var step = 0;; step++) {
    if (cur.adopted) return HostWhose.adopted;
    if (step == maxCrewDepth || !seen.add(cur.id)) return null;
    final by = cur.by;
    if (by == null) return null;
    if (dev != null && dev != by.dev) return null;
    if (hosts.contains(by.term)) return HostWhose.host;
    final parent = byId[by.term];
    if (parent == null) return null;
    cur = parent;
  }
}

/// Whether [row] is one of [device]'s Host's people ([hostWhoseOf]): its 小弟, or handed to it. A Host's own terminal is
/// not one. With no live Host there, nobody is (小弟 spec).
bool isCrew(TermRow row, List<TermRow> rows, String device) => hostWhoseOf(row, rows, device) != null;

/// A confirmation that goes to the owner whoever asks: a card of rapp, one with an [TermPs.ask], or a kind that is a
/// permission, a question or an auth.
bool isAskLike(TermPs ps) =>
    ps.app == 'rapp' || ps.ask != null || ps.kind == 'permission' || ps.kind == 'question' || ps.kind == 'auth';
