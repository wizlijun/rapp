// 项目经理 (ctx-project-pm): each project's responsible Host, kept in the center service's `context` document as its
// device's id (`projects.<id>.pm`), the field `rapp ctx pm` sets. The app reads and writes the document itself, as it
// reads it for the canvases; what the field says, how it changes and who may be one are the hub's, which runs the same
// `rapp-ctx` code as the command. Only the id is kept: the names and whether it is online come from what the app sees.
import 'dart:async';
import 'dart:math';

import 'package:flutter/foundation.dart';

import 'hub_client.dart';
import 'l10n/root/root_now.dart';
import 'state/state_link.dart';

/// The center service, as far as 项目经理 needs it.
abstract class PmCenter {
  /// The `context` document: its `at` and its data; (0, null) when there is none yet. Throws when it cannot be read.
  Future<(int, Object?)> read();

  /// Writes [data] over the copy at [base]: null when written, the copy there now (`at`, data) when [base] was old.
  /// Throws for anything else.
  Future<(int, Object?)?> write(int at, int base, Object? data);

  /// The ids of the devices the service lists for the key.
  Future<Set<String>> devices();
}

/// The code shared with `rapp ctx pm` (`rapp-ctx`, through the hub).
abstract class PmLogic {
  /// Project id → device id.
  Future<Map<String, String>> read(Object? data);

  /// The document to write back, or why not (`bad_id`, `not_same_key`).
  Future<({Object? data, String? refused})> change(
    Object? data, {
    required String project,
    required String? device,
    String? own,
    required Iterable<String> known,
  });

  /// 畅想家 (host roles and maze spec §4): the device id in `free.gardener`; null when there is none.
  Future<String?> gardener(Object? data);

  /// The document with the gardener set to [device] (null: removed), or why not (`bad_id`, `not_same_key`).
  Future<({Object? data, String? refused})> changeGardener(
    Object? data, {
    required String? device,
    String? own,
    required Iterable<String> known,
  });
}

/// Why 项目经理 can be neither read nor set now.
enum PmBlock {
  /// This device does not use a center service.
  noCenter,

  /// It uses one that cannot be reached now.
  unreachable,

  /// The app's hub is not running.
  noHub,
}

String pmBlockWords(PmBlock b) => switch (b) {
  PmBlock.noCenter => rootNow.projectPmNoCenter,
  PmBlock.unreachable => rootNow.projectPmUnreachable,
  PmBlock.noHub => rootNow.projectPmNoHub,
};

String pmRefusedWords(String code, {String? name}) => switch (code) {
  'not_same_key' => name == null ? rootNow.projectPmNotSameKey : rootNow.projectPmNotSameKeyNamed(name),
  'bad_id' => rootNow.projectPmBadId,
  _ => rootNow.projectPmNotSet,
};

/// A set or a clear that did not happen, in words for the person.
class PmFailed implements Exception {
  const PmFailed(this.words, {this.code});
  final String words;

  /// The shared rule's refusal (`bad_id`, `not_same_key`); null for anything else.
  final String? code;

  @override
  String toString() => 'PmFailed($words)';
}

/// What the line and the picker show of one device.
class PmDevice {
  const PmDevice({required this.id, required this.name, this.host, required this.online, this.here = false});
  final String id;

  /// Its name; its id when it has none.
  final String name;

  /// Its Host's name; null when no Host is on duty there (or it cannot be seen: it is offline).
  final String? host;
  final bool online;

  /// It is this computer.
  final bool here;
}

class ProjectPms extends ChangeNotifier {
  ProjectPms({
    required this.center,
    required this.whyNot,
    required this.logic,
    required this.own,
    DateTime Function()? clock,
    this.fresh = const Duration(seconds: 20),
  }) : _clock = clock ?? DateTime.now;

  /// The center service now; null when there is none to use, and then [whyNot] says why.
  final PmCenter? Function() center;
  final PmBlock Function() whyNot;

  /// Null while the hub is not running.
  final PmLogic? Function() logic;

  /// This computer's device id; null on a phone or tablet (it runs no Host).
  final String? Function() own;

  /// [refreshSoon] reads again only after this long.
  final Duration fresh;
  final DateTime Function() _clock;

  Map<String, String> _pms = const {};
  String? _gardener;
  bool _loaded = false;
  PmBlock? _blocked;
  DateTime? _readAt;
  Future<void>? _reading;
  bool _disposed = false;

  /// The device id of [project]'s manager; null when it has none (or nothing was read yet: see [loaded]).
  String? pmOf(String project) => _pms[project];

  /// The projects [device] manages.
  Set<String> projectsOf(String device) => {for (final e in _pms.entries) if (e.value == device) e.key};

  /// 畅想家's device id; null when there is none (or nothing was read yet: see [loaded]).
  String? get gardener => _gardener;

  /// Whether the document was read at least once.
  bool get loaded => _loaded;

  /// Why the last read did not happen; null when it did.
  PmBlock? get blocked => _blocked;

  /// Reads again, unless it did within [fresh].
  Future<void> refreshSoon() {
    final r = _readAt;
    if (r != null && _clock().difference(r) < fresh) return Future.value();
    return refresh();
  }

  /// Reads the document again; one read at a time.
  Future<void> refresh() => _reading ??= _read().whenComplete(() => _reading = null);

  Future<void> _read() async {
    _readAt = _clock();
    final (c, l, why) = _reach();
    if (why != null) {
      _blocked = why;
      _tell();
      return;
    }
    try {
      final (_, data) = await c!.read();
      _pms = await l!.read(data);
      _gardener = await l.gardener(data);
      _loaded = true;
      _blocked = null;
    } catch (_) {
      _blocked = PmBlock.unreachable;
    }
    _tell();
  }

  (PmCenter?, PmLogic?, PmBlock?) _reach() {
    final c = center();
    if (c == null) return (null, null, whyNot());
    final l = logic();
    if (l == null) return (null, null, PmBlock.noHub);
    return (c, l, null);
  }

  /// The devices that may be one: those the center service lists for the key, and this computer. Throws [PmFailed].
  Future<Set<String>> candidates() async {
    final (c, _, why) = _reach();
    if (why != null) throw PmFailed(pmBlockWords(why));
    try {
      return {?own(), ...await c!.devices()};
    } catch (_) {
      throw PmFailed(pmBlockWords(PmBlock.unreachable));
    }
  }

  /// Makes [device] [project]'s manager, or removes the one it has (null). Read, change, write; when the document
  /// changed meanwhile, the change is made again on the new copy, once. Throws [PmFailed].
  Future<void> set(String project, String? device) async {
    final (c, l, why) = _reach();
    if (why != null) throw PmFailed(pmBlockWords(why));
    try {
      final me = own();
      // As the command: this computer needs no list; any other device must be on the key's.
      final known = device == null || device == me ? const <String>{} : await c!.devices();
      var (base, data) = await c!.read();
      for (var i = 0; i < 2; i++) {
        final r = await l!.change(data, project: project, device: device, own: me, known: known);
        if (r.refused case final code?) throw PmFailed(pmRefusedWords(code), code: code);
        if (await _wrote(c, l, base, r.data) case final stale?) {
          (base, data) = stale;
          continue;
        }
        return;
      }
      throw PmFailed(rootNow.projectPmKeepsChanging);
    } on PmFailed {
      rethrow;
    } catch (_) {
      throw PmFailed(pmBlockWords(PmBlock.unreachable));
    }
  }

  /// Makes [device] 畅想家, in place of the one there is (only one per key), or removes it (null). As [set]: read,
  /// change, write, once more on a copy that changed meanwhile. Throws [PmFailed].
  Future<void> setGardener(String? device) async {
    final (c, l, why) = _reach();
    if (why != null) throw PmFailed(pmBlockWords(why));
    try {
      final me = own();
      final known = device == null || device == me ? const <String>{} : await c!.devices();
      var (base, data) = await c!.read();
      for (var i = 0; i < 2; i++) {
        final r = await l!.changeGardener(data, device: device, own: me, known: known);
        if (r.refused case final code?) throw PmFailed(pmRefusedWords(code), code: code);
        if (await _wrote(c, l, base, r.data) case final stale?) {
          (base, data) = stale;
          continue;
        }
        return;
      }
      throw PmFailed(rootNow.projectPmKeepsChanging);
    } on PmFailed {
      rethrow;
    } catch (_) {
      throw PmFailed(pmBlockWords(PmBlock.unreachable));
    }
  }

  /// Writes [data] over the copy at [base] and takes it as read: null when written, the copy there now when not.
  Future<(int, Object?)?> _wrote(PmCenter c, PmLogic l, int base, Object? data) async {
    final stale = await c.write(max(_clock().millisecondsSinceEpoch, base + 1), base, data);
    if (stale != null) return stale;
    _pms = await l.read(data);
    _gardener = await l.gardener(data);
    _loaded = true;
    _blocked = null;
    _readAt = _clock();
    _tell();
    return null;
  }

  void _tell() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}

/// The center service through a [StateLink]: `/prefs/v1/context` and `/devices/v1/all`.
class LinkPmCenter implements PmCenter {
  const LinkPmCenter(this.link);
  final StateLink link;

  static (int, Object?)? _doc(Object? body) =>
      body is Map && body['at'] is int ? (body['at'] as int, body['data']) : null;

  @override
  Future<(int, Object?)> read() async {
    final (status, body) = await link.call('GET', '/prefs/v1/context');
    if (status == 200) return _doc(body) ?? (throw const StateLinkError(200));
    throw StateLinkError(status);
  }

  @override
  Future<(int, Object?)?> write(int at, int base, Object? data) async {
    final (status, body) = await link.call('PUT', '/prefs/v1/context', body: {'at': at, 'base': base, 'data': data});
    if (status == 204 || status == 200) return null;
    // Without the copy there now this is an error: writing over it blind would lose the other projects.
    if (status == 409) return _doc(body) ?? (throw const StateLinkError(409));
    throw StateLinkError(status);
  }

  @override
  Future<Set<String>> devices() async {
    final all = await link.devicesAll();
    final d = all['devices'];
    return {
      if (d is Map)
        for (final k in d.keys)
          if (k is String) k,
    };
  }
}

/// The shared code through the hub.
class HubPmLogic implements PmLogic {
  const HubPmLogic(this.hub);
  final HubClient hub;

  @override
  Future<Map<String, String>> read(Object? data) => hub.ctxPmRead(data);

  @override
  Future<({Object? data, String? refused})> change(
    Object? data, {
    required String project,
    required String? device,
    String? own,
    required Iterable<String> known,
  }) => hub.ctxPmChange(data, project: project, device: device, own: own, known: known);

  @override
  Future<String?> gardener(Object? data) => hub.ctxGardenerRead(data);

  @override
  Future<({Object? data, String? refused})> changeGardener(
    Object? data, {
    required String? device,
    String? own,
    required Iterable<String> known,
  }) => hub.ctxGardenerChange(data, device: device, own: own, known: known);
}
