// Which terminal opened which (rapp term spec §7): a list shows a terminal a command opened under the one that opened
// it, or says in words who did.
import 'dart:math' as math;

import '../hub_client.dart' show TermBy;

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
  if (by.dev != device) return '由 ${deviceName(by.dev)} 的 ${by.name} 开的';
  return parentLives == false ? '原来由 ${by.name} 开的' : '由 ${by.name} 开的';
}
