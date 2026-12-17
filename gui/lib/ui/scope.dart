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

/// The tag of a card a program opened that went into no project (SF-261217-04, auto_project.dart): it is in no project
/// and not in 自由区 either, only in 全部. Never stored; never a project's id.
const unplacedTag = 'unplaced';

/// The tag of a card that is in 「所有项目」: it is inside every scope. Not a project: [hasProject] and [scopeFor] ignore it.
const allProjectsTag = 'all-projects';

/// The ids of the projects whose members include [key], in [projects] order; then [freeZoneTag] when it is in
/// 自由区 too; then [allProjectsTag] when [key] is in [everywhere]. A session in no project has no tags.
List<String> sessionTags(List<Project> projects, String key, {Set<String> everywhere = const {}}) {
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
  if (everywhere.contains(key)) ids.add(allProjectsTag);
  return ids;
}

/// Some existing project is among [tags].
bool hasProject(Iterable<String> tags, List<Project> projects) => tags.any((t) => projects.any((p) => p.id == t));

/// Tags of a record that remembers its project: [project] alone when set (empty if it is gone), else the session's;
/// [unplacedTag] for a session in none that [leftOut] says the rule left out.
List<String> recordTags(List<Project> projects,
    {String? project, required String sessionKey, Set<String> everywhere = const {}, bool Function(String key)? leftOut}) {
  if (project == null) return withLeftOut(sessionTags(projects, sessionKey, everywhere: everywhere), sessionKey, leftOut);
  return projects.any((p) => p.id == project) ? [project] : const [];
}

/// [recordTags] with each session's tags read once: make one per pass over a list (a build), not per record.
List<String> Function(String? project, String sessionKey) recordTagger(List<Project> projects,
    {Set<String> everywhere = const {}, bool Function(String key)? leftOut}) {
  final ids = {for (final p in projects) p.id};
  final bySession = <String, List<String>>{};
  return (project, key) => project == null
      ? bySession.putIfAbsent(key, () => withLeftOut(sessionTags(projects, key, everywhere: everywhere), key, leftOut))
      : ids.contains(project)
          ? [project]
          : const [];
}

/// [tags] of session [key], or [unplacedTag] alone when it has none and [leftOut] says the rule left it out.
List<String> withLeftOut(List<String> tags, String key, bool Function(String key)? leftOut) =>
    tags.isEmpty && (leftOut?.call(key) ?? false) ? const [unplacedTag] : tags;

/// Only existing projects count: project P needs P in [tags]; free zone needs none of them (and no [unplacedTag]), or
/// [freeZoneTag]; all always; [allProjectsTag] is in every scope.
bool inScope(Scope s, Iterable<String> tags, List<Project> projects) {
  if (tags.contains(allProjectsTag)) return true;
  switch (s.kind) {
    case ScopeKind.all:
      return true;
    case ScopeKind.project:
      return tags.contains(s.projectId);
    case ScopeKind.freeZone:
      return tags.contains(freeZoneTag) || (!hasProject(tags, projects) && !tags.contains(unplacedTag));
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

/// Where the scope goes when something from "other" is opened: the first existing tagged project in display order, else
/// the free zone; 全部 for one the rule left out of both ([unplacedTag]).
Scope scopeFor(Iterable<String> tags, List<Project> projects) {
  for (final p in orderedProjects(projects)) {
    if (tags.contains(p.id)) return Scope.project(p.id);
  }
  return tags.contains(unplacedTag) ? const Scope.all() : const Scope.freeZone();
}
