// What the push leaves out (push spec §7): the sessions muted (这类以后不提醒) or ignored (✕) in 需要你, by device.

/// [mutedKeys] as NeedsQuietDoc keeps them (`term\n<device>\n<session>` for a terminal); [quiet]: the terminal rows
/// that are in 「已忽略」 now.
Map<String, List<String>> pushMutedOf(Iterable<String> mutedKeys, Iterable<({String device, String term})> quiet) {
  final out = <String, Set<String>>{};
  for (final k in mutedKeys) {
    final p = k.split('\n');
    if (p.length == 3 && p[0] == 'term' && p[1].isNotEmpty && p[2].isNotEmpty) (out[p[1]] ??= {}).add(p[2]);
  }
  for (final q in quiet) {
    (out[q.device] ??= {}).add(q.term);
  }
  return {for (final e in out.entries) e.key: [...e.value]..sort()};
}
