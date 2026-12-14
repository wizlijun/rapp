// The canvas's way to the files and the derivation (canvas spec §9, D27, D30): the four file commands go to the device
// that has the project's repo (this computer's own service over the IPC, any other device through the hub), and the
// derivation and the comparison run in this app's hub.
import 'dart:convert';
import 'dart:typed_data';

import '../hub_client.dart';
import '../service_client.dart';

/// A canvas call that failed. [word] is the device's (`no_dir`, `bad_table`, `not_found`, `outside`, `too_big`,
/// `not_text`, `not_frame`, `bad_canvas`, `bad_size`, `slow`, `io`…), or `offline` (cannot be reached), `unsupported`
/// (a version from before the canvas) or `no_link` (no hub and no service of this computer to ask through).
class CanvasFail implements Exception {
  const CanvasFail(this.word);
  final String word;

  @override
  String toString() => 'CanvasFail($word)';
}

/// Where a container goes and how big it is, in canvas units.
class CanvasRect {
  const CanvasRect(this.x, this.y, this.width, this.height);
  final int x, y, width, height;
}

/// A project's canvases on one device: the canvas directory (null: the repo has none) and the canvas files in it.
class ListReply {
  const ListReply(this.canvasDir, this.canvases);
  final String? canvasDir;
  final List<String> canvases;
}

/// One canvas's files as one package and its [digest]; no [bundle] when the digest asked with is still theirs.
class FilesReply {
  const FilesReply(this.digest, this.bundle);
  final String digest;
  final Map<String, Object?>? bundle;
  bool get unchanged => bundle == null;
}

abstract class CanvasLink {
  /// This computer's device id when it has a service to ask; null on a phone or a tablet.
  String? get localId;

  /// Device [device] can be asked now.
  bool online(String device);

  Future<ListReply> list(String device, String project);
  Future<FilesReply> files(String device, String project, String file, {String? digest});

  /// One file of the repo, by its path in it.
  Future<Uint8List> projectFile(String device, String project, String path);

  /// Moves or resizes container [node]; the canvas's digest after the write.
  Future<String> place(String device, String project, String file, String node, CanvasRect r);

  Future<({Map<String, Object?> scene, List<Map<String, Object?>> problems})> derive({
    required Map<String, Object?> bundle,
    required List<Map<String, Object?>> records,
    required String scope,
    required int now,
  });

  /// The patch from scene [prev] to scene [next].
  Future<Map<String, Object?>> diff(Map<String, Object?> prev, Map<String, Object?> next);
}

class AppCanvasLink implements CanvasLink {
  AppCanvasLink({
    required this._hub,
    required this._monitor,
    required this._online,
  });

  final HubClient? Function() _hub;
  final ServiceMonitor? Function() _monitor;
  final bool Function(String id) _online;

  @override
  String? get localId => _monitor()?.status?.id;

  @override
  bool online(String device) => device == localId || _online(device);

  @override
  Future<ListReply> list(String device, String project) async {
    final m = await _ask(device, 'canvas_list', {'project': project});
    final dir = m['canvas_dir'];
    final list = m['canvases'];
    return ListReply(dir is String ? dir : null, list is List ? [for (final c in list) if (c is String) c] : const []);
  }

  @override
  Future<FilesReply> files(String device, String project, String file, {String? digest}) async {
    final m = await _ask(device, 'canvas_files', {'project': project, 'file': file, 'digest': ?digest});
    final d = m['digest'];
    final b = m['bundle'];
    if (d is! String) throw const CanvasFail('bad reply');
    if (m['unchanged'] == true) return FilesReply(d, null);
    if (b is! Map) throw const CanvasFail('bad reply');
    return FilesReply(d, b.cast<String, Object?>());
  }

  @override
  Future<Uint8List> projectFile(String device, String project, String path) async {
    final m = await _ask(device, 'project_file', {'project': project, 'path': path});
    final data = m['data'];
    if (data is! String) throw const CanvasFail('bad reply');
    try {
      return base64.decode(data);
    } on FormatException {
      throw const CanvasFail('bad reply');
    }
  }

  @override
  Future<String> place(String device, String project, String file, String node, CanvasRect r) async {
    final m = await _ask(device, 'canvas_place', {
      'project': project, 'file': file, 'node': node, 'x': r.x, 'y': r.y, 'width': r.width, 'height': r.height,
    });
    final d = m['digest'];
    if (d is! String) throw const CanvasFail('bad reply');
    return d;
  }

  @override
  Future<({Map<String, Object?> scene, List<Map<String, Object?>> problems})> derive({
    required Map<String, Object?> bundle,
    required List<Map<String, Object?>> records,
    required String scope,
    required int now,
  }) async {
    final m = await _viaHub((h) => h.canvasDerive(bundle: bundle, records: records, scope: scope, now: now));
    final scene = m['scene'];
    final problems = m['problems'];
    if (scene is! Map) throw const CanvasFail('bad reply');
    return (
      scene: scene.cast<String, Object?>(),
      problems: [if (problems is List) for (final p in problems) if (p is Map) p.cast<String, Object?>()],
    );
  }

  @override
  Future<Map<String, Object?>> diff(Map<String, Object?> prev, Map<String, Object?> next) async {
    final patch = (await _viaHub((h) => h.canvasDiff(prev, next)))['patch'];
    if (patch is! Map) throw const CanvasFail('bad reply');
    return patch.cast<String, Object?>();
  }

  /// File command [cmd] to [device]: this computer's service when it is this computer, else through the hub.
  Future<Map<String, dynamic>> _ask(String device, String cmd, Map<String, dynamic> body) async {
    final mon = _monitor();
    if (mon != null && device == mon.status?.id) {
      final Map<String, dynamic> r;
      try {
        r = await mon.canvasCall({'cmd': cmd, ...body});
      } on ServiceException catch (e) {
        throw CanvasFail(e.message == 'unknown cmd' ? 'unsupported' : 'offline');
      }
      if (r['ok'] == true) return r;
      final word = '${r['error'] ?? 'bad reply'}';
      throw CanvasFail(word == 'unknown cmd' ? 'unsupported' : word);
    }
    final m = await _viaHub((h) => switch (cmd) {
          'canvas_list' => h.canvasList(device, body['project'] as String),
          'canvas_files' => h.canvasFiles(device, body['project'] as String, body['file'] as String, digest: body['digest'] as String?),
          'project_file' => h.projectFile(device, body['project'] as String, body['path'] as String),
          _ => h.canvasPlace(device, body['project'] as String, body['file'] as String, body['node'] as String, body['x'] as int,
              body['y'] as int, body['width'] as int, body['height'] as int),
        });
    if (m['unsupported'] == true) throw const CanvasFail('unsupported');
    return m;
  }

  /// [call] on the hub, its failures in [CanvasFail]'s words: the device's own word as the hub passed it on.
  Future<Map<String, dynamic>> _viaHub(Future<Map<String, dynamic>> Function(HubClient h) call) async {
    final h = _hub();
    if (h == null) throw const CanvasFail('no_link');
    if (!h.alive) throw const CanvasFail('offline');
    try {
      return await call(h);
    } on HubGone {
      throw const CanvasFail('offline');
    } on HubException catch (e) {
      throw CanvasFail(e.message == 'old version' ? 'unsupported' : e.message);
    }
  }
}
