// The scope: which slice of the workspace the main window shows. Pure Dart.
import 'projects.dart';
import 'workspace_store.dart';

enum ScopeKind { all, project, freeZone }

class Scope {
  const Scope.all() : kind = ScopeKind.all, projectId = null;
  const Scope.project(String id) : kind = ScopeKind.project, projectId = id;
  const Scope.freeZone() : kind = ScopeKind.freeZone, projectId = null;
  final ScopeKind kind;
  final String? projectId;
  bool get filters => kind != ScopeKind.all;

  @override
  bool operator ==(Object other) => other is Scope && other.kind == kind && other.projectId == projectId;
  @override
  int get hashCode => Object.hash(kind, projectId);
}

/// The tag of a card that is in 自由区 beside its projects (a card in no project is in it without one). Never a
/// project's id: those are UUIDs. A layout keeps it among its project ids; a session as [Member.free].
const freeZoneTag = 'free-zone';

/// The ids of the projects whose members include [key], in [projects] order; then [freeZoneTag] when it is in
/// 自由区 too. A session in no project has no tags.
List<String> sessionTags(List<Project> projects, String key) {
  final ids = <String>[];
  var free = false;
  for (final p in projects) {
    for (final m in p.members) {
      if (m.key != key) continue;
      ids.add(p.id);
      free = free || m.free;
      break;
    }
  }
  if (free) ids.add(freeZoneTag);
  return ids;
}

/// Some existing project is among [tags].
bool hasProject(Iterable<String> tags, List<Project> projects) => tags.any((t) => projects.any((p) => p.id == t));

/// How many places the card's 「#」 counts: its existing projects, and 自由区 when it is there beside them.
int tagCount(Iterable<String> tags, List<Project> projects) {
  final n = tags.where((t) => projects.any((p) => p.id == t)).length;
  return n == 0 ? 0 : n + (tags.contains(freeZoneTag) ? 1 : 0);
}

/// Tags of a record that remembers its project: [project] alone when set (empty if it is gone), else the session's.
List<String> recordTags(List<Project> projects, {String? project, required String sessionKey}) {
  if (project == null) return sessionTags(projects, sessionKey);
  return projects.any((p) => p.id == project) ? [project] : const [];
}

/// [recordTags] with each session's tags read once: make one per pass over a list (a build), not per record.
List<String> Function(String? project, String sessionKey) recordTagger(List<Project> projects) {
  final ids = {for (final p in projects) p.id};
  final bySession = <String, List<String>>{};
  return (project, key) => project == null
      ? bySession.putIfAbsent(key, () => sessionTags(projects, key))
      : ids.contains(project)
          ? [project]
          : const [];
}

/// Only existing projects count: project P needs P in [tags]; free zone needs none of them, or [freeZoneTag];
/// all always.
bool inScope(Scope s, Iterable<String> tags, List<Project> projects) {
  switch (s.kind) {
    case ScopeKind.all:
      return true;
    case ScopeKind.project:
      return tags.contains(s.projectId);
    case ScopeKind.freeZone:
      return tags.contains(freeZoneTag) || !hasProject(tags, projects);
  }
}

/// Splits [items] by [s], keeping order; items where [always] holds stay inside.
({List<T> inside, List<T> outside}) splitScope<T>(
    Iterable<T> items, Scope s, List<Project> projects, Iterable<String> Function(T) tagsOf,
    {bool Function(T)? always}) {
  final inside = <T>[], outside = <T>[];
  for (final x in items) {
    ((always?.call(x) ?? false) || inScope(s, tagsOf(x), projects) ? inside : outside).add(x);
  }
  return (inside: inside, outside: outside);
}

/// Where the scope goes when something from "other" is opened: the first existing tagged project in display order, else the free zone.
Scope scopeFor(Iterable<String> tags, List<Project> projects) {
  for (final p in orderedProjects(projects)) {
    if (tags.contains(p.id)) return Scope.project(p.id);
  }
  return const Scope.freeZone();
}
