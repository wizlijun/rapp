// 更改数据目录的位置 (D12): copy or adopt a new root, move the pointer, restart the service.
import 'dart:io';

import 'data_dir.dart';
import 'l10n/root/root_now.dart';
import 'paths.dart';
import 'ui/main_state.dart';

enum RelocateKind { copy, adopt }

String _norm(String p) {
  final win = Platform.pathSeparator == '\\';
  var s = Uri.file(Directory(p).absolute.path, windows: win).normalizePath().toFilePath(windows: win);
  while (s.length > 1 && (s.endsWith('/') || s.endsWith(Platform.pathSeparator))) {
    s = s.substring(0, s.length - 1);
  }
  return s;
}

/// R15: what moving [from] to [to] would do; reads the disk but changes nothing.
({RelocateKind? kind, String? error}) planRelocation(String from, String to) {
  final f = _norm(from), t = _norm(to);
  if (f == t) return (kind: null, error: rootNow.dataRelocateSamePlace);
  final sep = Platform.pathSeparator;
  bool inside(String a, String b) => a.startsWith(b.endsWith(sep) ? b : '$b$sep');
  if (inside(t, f) || inside(f, t)) return (kind: null, error: rootNow.dataRelocateNested);
  if (isRappDataDir(t)) return (kind: RelocateKind.adopt, error: null);
  final type = FileSystemEntity.typeSync(t);
  if (type == FileSystemEntityType.notFound) return (kind: RelocateKind.copy, error: null);
  if (type == FileSystemEntityType.directory) {
    try {
      if (Directory(t).listSync().isEmpty) return (kind: RelocateKind.copy, error: null);
    } catch (_) {}
  }
  return (kind: null, error: rootNow.dataRelocateNotEmpty);
}

/// Recursively copies [from] into [to] without calling external `cp`.
/// Preserves empty directories, file contents, and modification times; recreates symlinks on Unix.
Future<void> copyTree(String from, String to) async {
  final dstRoot = Directory(to);
  await dstRoot.create(recursive: true);
  final srcRoot = Directory(from);
  final entities = await srcRoot.list(recursive: false, followLinks: false).toList();
  for (final entity in entities) {
    final name = entity.path.split(RegExp(r'[\\/]')).last;
    final dest = '$to${Platform.pathSeparator}$name';
    if (entity is Link) {
      final target = await entity.target();
      await Link(dest).create(target, recursive: true);
    } else if (entity is Directory) {
      await copyTree(entity.path, dest);
    } else if (entity is File) {
      final stat = await entity.stat();
      final copied = await entity.copy(dest);
      try {
        await copied.setLastModified(stat.modified);
      } on FileSystemException {
        // Best effort when filesystem cannot adjust mtime.
      }
    }
  }
}

/// Copies the root (for [RelocateKind.copy]) or only the missing files of `local/` (adopt), and then writes,
/// or for [isDefault] deletes, [pointer].
/// The old root is never changed. Null means success, else a short error.
Future<String?> applyRelocation({
  required String from,
  required String to,
  required RelocateKind kind,
  required String pointer,
  required bool isDefault,
  String? os,
  Future<ProcessResult> Function(String, List<String>)? run,
}) async {
  final effectiveOs = os ?? Platform.operatingSystem;
  try {
    if (kind == RelocateKind.copy) {
      Directory(to).createSync(recursive: true);
      if (effectiveOs == 'windows' && run == null) {
        await copyTree(from, to);
      } else {
        final r = await (run ?? Process.run)('cp', ['-Rp', '$from/.', to]);
        if (r.exitCode != 0) {
          final line = r.stderr.toString().split('\n').first.trim();
          return rootNow.dataRelocateCopyFailed(line);
        }
      }
    } else {
      copyLocalIfMissing(from, to);
    }
    if (isDefault) {
      final f = File(pointer);
      if (f.existsSync()) f.deleteSync();
    } else {
      File(pointer).parent.createSync(recursive: true);
      File(pointer).writeAsStringSync('$to\n');
    }
    return null;
  } on FileSystemException catch (e) {
    return rootNow.dataRelocateChangeFailed(e.osError?.message ?? e.message);
  }
}

/// The whole change: pointer, service restart, hub, GUI state (R17).
class DataRelocator {
  DataRelocator({
    required this.env,
    required this.os,
    required this.restartService,
    required this.setHubHome,
    required this.state,
  });

  final Map<String, String> env;
  final String os;
  final Future<String?> Function() restartService;
  final Future<void> Function(String localDir) setHubHome;
  final MainState state;

  /// The sentence to show.
  Future<String> run(String to, {required bool isDefault}) async {
    final from = state.data.root;
    final target = _norm(to);
    final plan = planRelocation(from, target);
    if (plan.error != null) return plan.error!;
    final err = await applyRelocation(
      from: _norm(from),
      to: target,
      kind: plan.kind!,
      pointer: pointerFile(env, os),
      isDefault: isDefault,
      os: os,
    );
    if (err != null) return err;
    final restartErr = await restartService();
    final next = DataDir(target, os: os);
    try {
      await setHubHome(next.localDir);
    } catch (e) {
      stderr.writeln('rapp: hub set_home: $e');
    }
    state.relocate(next);
    return restartErr == null
        ? rootNow.dataRelocateDone(target)
        : rootNow.dataRelocateDoneNoRestart(target, restartErr);
  }
}
