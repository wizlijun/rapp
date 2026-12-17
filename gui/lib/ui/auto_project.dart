// Which project a terminal a program opened goes into (SF-261217-04): one `rapp term open` made, the Host's own and its
// 小弟's, on this device or another (`--on`). Its device tells which projects' context repos hold the directory it works in
// ([TermRow.projects]: ids only, the directory never leaves the device). One such project: it goes in. Several (they
// share that directory): the one of them the terminal that opened it is in, if just one. Else it goes nowhere: no
// project and not 自由区 either, only 全部 ([unplacedTag]). A person's own placing is never undone: a card already in a
// project, in 「所有项目」, or one a person has ticked since ([Workspace.byHand]) is left as it is. Pure Dart.
import '../hub_client.dart' show TermRow;
import 'scope.dart' show sessionTags;
import 'workspace_store.dart';

/// Whether the rule places [row]: a live terminal a program opened with a command, not the Host's own terminal.
bool placedByRule(TermRow row) => row.by != null && !row.hostAgent && !row.dead;

/// The project [candidates] (ids, as the device listed them) settle on: the one that still exists, or of several the
/// one alone among [openerTags] (the tags of the terminal that opened it); null when that does not settle it.
String? ruleProject(List<String> candidates, List<Project> projects, {Iterable<String> openerTags = const []}) {
  final known = [for (final c in candidates) if (projects.any((p) => p.id == c)) c];
  if (known.length == 1) return known.single;
  final opener = [for (final c in known) if (openerTags.contains(c)) c];
  return opener.length == 1 ? opener.single : null;
}

/// What the rule may still decide of [key]'s session: it is in no project, not in 「所有项目」, and no person has placed it.
bool openToRule(Workspace w, String key) =>
    sessionTags(w.projects, key, everywhere: {for (final a in w.everywhere) a.key}).isEmpty &&
    !w.byHand.any((a) => a.key == key);

/// One terminal the rule puts into a project.
typedef RulePlacement = ({String projectId, AppRef app});

/// The terminals of [lists] (device id → its rows) the rule puts into a project now, each once. [nameOf] is the name
/// a member keeps of it.
List<RulePlacement> rulePlacements(Workspace w, Map<String, List<TermRow>> lists, {required String Function(TermRow) nameOf}) {
  final out = <RulePlacement>[];
  for (final MapEntry(key: device, value: rows) in lists.entries) {
    for (final r in rows) {
      if (!placedByRule(r) || r.projects.isEmpty) continue;
      final key = '$device/${r.id}';
      if (!openToRule(w, key) || out.any((p) => p.app.key == key)) continue;
      final by = r.by!;
      final opener = sessionTags(w.projects, '${by.dev}/${by.term}');
      final p = ruleProject(r.projects, w.projects, openerTags: opener);
      if (p != null) out.add((projectId: p, app: AppRef(device, r.id, oneLine(nameOf(r)))));
    }
  }
  return out;
}
