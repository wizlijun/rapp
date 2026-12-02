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

/// The ids of the projects whose members include [key], in [projects] order.
List<String> sessionTags(List<Project> projects, String key) =>
    [for (final p in projects) if (p.members.any((m) => m.key == key)) p.id];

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

/// Only existing projects count: project P needs P in [tags]; free zone needs none of them; all always.
bool inScope(Scope s, Iterable<String> tags, List<Project> projects) {
  switch (s.kind) {
    case ScopeKind.all:
      return true;
    case ScopeKind.project:
      return tags.contains(s.projectId);
    case ScopeKind.freeZone:
      return !tags.any((t) => projects.any((p) => p.id == t));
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
