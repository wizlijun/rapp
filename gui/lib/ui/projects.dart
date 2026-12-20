// 全部打开 / 全部结束 for a project (S5 K11, K12): the plan and the hint words. Pure Dart.
import '../l10n/ui_m/ui_m_words.dart';
import 'lamp.dart';
import 'session_model.dart';
import 'workspace_store.dart';

/// What 「全部打开」 does with a project's members.
class OpenPlan {
  const OpenPlan(this.open, this.first, this.skipped, [this.folded = const {}]);

  /// Members to open or reconnect, in member order.
  final List<Member> open;

  /// The key of the first member not skipped (open already or about to be): where it stops.
  final String? first;

  /// Device id → members skipped on it, in the order the devices first appear.
  final Map<String, int> skipped;

  /// The same for the devices the user folded on 全景 (SF-261212-11): not opened by a bulk action.
  final Map<String, int> folded;
}

/// Connecting or live members count as open; the rest open (or reconnect) unless their device
/// is [offline] or [folded], when they are skipped (K11).
OpenPlan planOpenAll(
  Project p, {
  required Lamp? Function(String key) lampOf,
  required bool Function(String device) offline,
  bool Function(String device)? folded,
}) {
  final open = <Member>[];
  String? first;
  final skipped = <String, int>{};
  final foldedOnes = <String, int>{};
  for (final m in p.members) {
    final l = lampOf(m.key);
    if (l != null && l != Lamp.disconnected && l != Lamp.notOpened) {
      first ??= m.key;
    } else if (folded?.call(m.app.device) ?? false) {
      foldedOnes.update(m.app.device, (n) => n + 1, ifAbsent: () => 1);
    } else if (offline(m.app.device)) {
      skipped.update(m.app.device, (n) => n + 1, ifAbsent: () => 1);
    } else {
      first ??= m.key;
      open.add(m);
    }
  }
  return OpenPlan(open, first, skipped, foldedOnes);
}

String openAllHint(Project p, OpenPlan plan, String Function(String id) deviceName) {
  final w = uiMNow;
  if (p.members.isEmpty) return w.projectsNoMembers(p.name);
  final parts = [
    if (plan.open.isNotEmpty) w.projectsOpening(plan.open.length),
    for (final e in plan.skipped.entries) w.projectsSkippedOffline(deviceName(e.key), e.value),
    for (final e in plan.folded.entries) w.projectsSkippedFolded(deviceName(e.key), e.value),
  ];
  return w.projectsHint(p.name, parts.isEmpty ? w.projectsAllOpen : parts.join(w.projectsHintSep));
}

/// [shared] of the [ended] sessions are also members of another project.
String endAllHint(String name, int ended, int shared) {
  final w = uiMNow;
  if (ended == 0) return w.projectsEndNone(name);
  return shared > 0 ? w.projectsEndingShared(name, ended, shared) : w.projectsEnding(name, ended);
}

/// The top bar's second line for a session that is in a project (K16); null when it is in none.
/// The [current] project comes first when the session is in it, and then only its note shows (scope spec §5.4):
/// none when that is empty. Otherwise the first note there is.
String? projectSubtitle(SessionEntry e, List<Project> projects, {String? current}) {
  final mine = [for (final p in projects) if (p.members.any((m) => m.key == e.key)) p];
  final i = mine.indexWhere((p) => p.id == current);
  if (i > 0) mine.insert(0, mine.removeAt(i));
  if (mine.isEmpty) return null;
  String task = '';
  for (final p in i >= 0 ? mine.take(1) : mine) {
    task = p.members.firstWhere((m) => m.key == e.key).task;
    if (task.isNotEmpty) break;
  }
  final name = mine.length > 1 ? uiMNow.projectsAndOthers(mine.first.name) : mine.first.name;
  return '${e.device} · $name${task.isEmpty ? '' : ' · $task'}';
}

/// Where to stop on switching to [p]: [last] if it is still a member and open, else the first open
/// member; null when none is open.
String? resumeKey(Project p, String? last, bool Function(String key) isOpen) {
  if (last != null && p.members.any((m) => m.key == last) && isOpen(last)) return last;
  for (final m in p.members) {
    if (isOpen(m.key)) return m.key;
  }
  return null;
}

/// The cue shown on coming back to a project; null when it should not show.
String? returnCue({required DateTime? leftAt, required DateTime now, required int needs, required int disconnected}) {
  if (leftAt == null) return null;
  final ago = now.difference(leftAt);
  if (ago < const Duration(seconds: 60)) return null;
  final w = uiMNow;
  final time = ago.inMinutes < 60
      ? w.projectsLeftMinutes(ago.inMinutes)
      : ago.inHours < 24
          ? w.projectsLeftHours(ago.inHours)
          : w.projectsLeftDays(ago.inDays);
  final changes = [if (needs > 0) w.projectsCueNeeds(needs), if (disconnected > 0) w.projectsCueDisconnected(disconnected)];
  return changes.isEmpty ? time : w.projectsCueSince(time, changes.join(w.projectsListSep));
}

/// Pinned projects first, the rest after; each keeps its own order.
List<Project> orderedProjects(List<Project> all) =>
    [for (final p in all) if (p.pinned) p, for (final p in all) if (!p.pinned) p];

/// The keys of [p]'s members, in member order.
List<String> projectKeys(Project p) => [for (final m in p.members) m.key];
