// What the push leaves out (push spec §7): the sessions muted (这类以后不提醒) in 需要你, by device. A ✕ is not: that
// question was seen with the app in front, and the session's next question is news.

/// [mutedKeys] as NeedsQuietDoc keeps them (`term\n<device>\n<session>` for a terminal).
Map<String, List<String>> pushMutedOf(Iterable<String> mutedKeys) {
  final out = <String, Set<String>>{};
  for (final k in mutedKeys) {
    final p = k.split('\n');
    if (p.length == 3 && p[0] == 'term' && p[1].isNotEmpty && p[2].isNotEmpty) (out[p[1]] ??= {}).add(p[2]);
  }
  return {for (final e in out.entries) e.key: [...e.value]..sort()};
}
