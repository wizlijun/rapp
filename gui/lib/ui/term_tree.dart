// Which terminal opened which (rapp term spec §7): a list shows a terminal a command opened under the one that opened
// it, or says in words who did.
import 'dart:math' as math;

import '../hub_client.dart' show TermBy, TermRow;
import '../l10n/ui_m/ui_m_words.dart';
import 'crew.dart' show hostWhoseOf;

/// How far in each level of [nestTerms] goes.
const termIndent = 16.0;

/// [by] when the card of a terminal on [device] may go under the one that opened it: on the same device, and not known
/// to be gone (its card can outlast it). What [nestTerms] is to ask.
TermBy? nestBy(TermBy? by, {required String device, required bool? parentLives}) =>
    by == null || by.dev != device || parentLives == false ? null : by;

/// [items] with each terminal right after the one that opened it, when that is in the list too; nothing else moves.
/// `depth` is how far in it goes, at most 2. Of those that point at each other in a ring, the first is on top.
List<({T item, int depth})> nestTerms<T>(
  List<T> items, {
  required String Function(T) keyOf,
  required TermBy? Function(T) byOf,
}) {
  final at = <String, int>{};
  for (final (i, x) in items.indexed) {
    at.putIfAbsent(keyOf(x), () => i);
  }
  final up = <int?>[for (final x in items) at[byOf(x)?.key]];
  for (var i = 0; i < up.length; i++) {
    var p = up[i];
    for (var n = 0; p != null && p != i && n < up.length; n++) {
      p = up[p];
    }
    if (p == i) up[i] = null;
  }
  final kids = <int, List<int>>{};
  for (final (i, p) in up.indexed) {
    if (p != null) (kids[p] ??= []).add(i);
  }
  final out = <({T item, int depth})>[];
  void put(int i, int depth) {
    out.add((item: items[i], depth: math.min(depth, 2)));
    for (final k in kids[i] ?? const <int>[]) {
      put(k, depth + 1);
    }
  }

  for (final (i, p) in up.indexed) {
    if (p == null) put(i, 0);
  }
  return out;
}

/// Whether terminal [term] on [device] goes under its Host's card (card-groups spec, adopt-term spec §2.1.3): the Host
/// opened it, or one it opened did, or it was handed to the Host, or one handed to it opened it ([hostWhoseOf], the one
/// rule of who is the Host's). [rows]: the device's listed terminals. Only openers on the same device count; a chain that
/// leaves it, breaks or goes round is no crew.
bool openedByHost(String term, {required String device, required List<TermRow> rows}) {
  final row = rows.where((r) => r.id == term).firstOrNull;
  return row != null && hostWhoseOf(row, rows, device) != null;
}

/// Who opened a terminal on [device], in words; null when no command did ([by]), or it is [nested] under that one.
/// [parentLives]: whether that one still runs, null when not known.
String? byWord(
  TermBy? by, {
  required String device,
  required bool nested,
  required bool? parentLives,
  required String Function(String) deviceName,
}) {
  if (by == null || nested) return null;
  final w = uiMNow;
  final who = by.dev == device ? by.name : w.termTreeWhoOnDevice(deviceName(by.dev), by.name);
  return parentLives == false ? w.termTreeOpenedByGone(who) : w.termTreeOpenedBy(who);
}
