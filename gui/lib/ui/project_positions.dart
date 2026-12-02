// local/project_positions.json: where each project was left (its last session, when, its layout), and the layout
// 全部 and 自由区 last had (scope spec §4.5). Pure Dart.
import 'dart:convert';
import 'dart:io';

const positionsFile = 'project_positions.json';
const _positionsVersion = 1;

/// Where a project was left: [last] is the session key (device/bundle), [leftAt] when it was left, [layout] the id of
/// the layout loaded when the scope was left (null: the single stage).
class ProjectPosition {
  ProjectPosition({this.last, this.leftAt, this.layout});
  String? last;
  DateTime? leftAt;
  String? layout;
}

/// The positions of projects, keyed by project id; and of 全部 and 自由区, of which only [ProjectPosition.layout] is
/// kept (the file's top-level `"all"` and `"free_zone"`).
class ProjectPositions {
  ProjectPositions([Map<String, ProjectPosition>? byProject]) : byProject = byProject ?? {};

  final Map<String, ProjectPosition> byProject;
  ProjectPosition all = ProjectPosition();
  ProjectPosition freeZone = ProjectPosition();

  /// The position of [projectId]; one is made (empty) when there is none yet.
  ProjectPosition of(String projectId) => byProject.putIfAbsent(projectId, () => ProjectPosition());

  /// Forgets the projects that are not in [projectIds] (deleted ones).
  void dropExcept(Set<String> projectIds) => byProject.removeWhere((id, _) => !projectIds.contains(id));

  /// Never throws: a missing or corrupt file gives none, and a malformed entry is skipped. A `layout` that is not a
  /// string is none, and leaves the rest of its entry alone.
  static ProjectPositions load(String dir) {
    final out = ProjectPositions();
    String? layoutOf(Object? e) => e is Map && e['layout'] is String ? e['layout'] as String : null;
    try {
      final j = jsonDecode(File('$dir/$positionsFile').readAsStringSync());
      if (j is! Map) return out;
      out.all.layout = layoutOf(j['all']);
      out.freeZone.layout = layoutOf(j['free_zone']);
      final projects = j['projects'];
      if (projects is! Map) return out;
      projects.forEach((id, e) {
        if (id is! String || e is! Map) return;
        final last = e['last'];
        if (last != null && last is! String) return;
        final leftAt = e['left_at'];
        out.byProject[id] = ProjectPosition(
          last: last as String?,
          leftAt: leftAt is String ? DateTime.tryParse(leftAt)?.toUtc() : null,
          layout: layoutOf(e),
        );
      });
    } catch (_) {
      return ProjectPositions();
    }
    return out;
  }

  /// Synchronous; creates [dir] if needed. Writes a temp file and renames it into place.
  /// Throws [FileSystemException].
  void save(String dir) {
    Directory(dir).createSync(recursive: true);
    final tmp = File('$dir/$positionsFile.tmp');
    final projects = <String, Object>{
      for (final e in byProject.entries)
        e.key: {
          if (e.value.last != null) 'last': e.value.last!,
          if (e.value.leftAt != null) 'left_at': e.value.leftAt!.toUtc().toIso8601String(),
          if (e.value.layout != null) 'layout': e.value.layout!,
        },
    };
    try {
      tmp.writeAsStringSync(
        jsonEncode({
          'version': _positionsVersion,
          'projects': projects,
          if (all.layout != null) 'all': {'layout': all.layout!},
          if (freeZone.layout != null) 'free_zone': {'layout': freeZone.layout!},
        }),
        flush: true,
      );
      tmp.renameSync('$dir/$positionsFile');
    } catch (_) {
      try {
        if (tmp.existsSync()) tmp.deleteSync();
      } catch (_) {}
      rethrow;
    }
  }
}
