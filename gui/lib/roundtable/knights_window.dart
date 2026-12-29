// 「圆桌骑士」 on a computer (rt-mac-pack spec §4): the round table's own window, the rapp-roundtable app. A tap opens
// it, or brings it to the front when it is already open. Where it is, first found wins: the person's own copy (the
// owner's computers, built with his own pictures), then the one rApp carries (macOS: rapp.app/Contents/Helpers;
// Windows and Linux: roundtable/ beside rapp). The window runs rapp as the owner, never as a Host's terminal: no
// RAPP_TERM, no RAPP_HOST_DIR (the window drops them too, rt-mac-pack spec §6).
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../char_table/entry.dart' show deskRtKnightsOpen;
import '../l10n/words.dart';

/// The round table app's bundle identifier (rapp-roundtable src-tauri/tauri.conf.json).
const knightsBundleId = 'app.rapp.roundtable';

/// What the macOS runner answers (MainFlutterWindow.swift, `rapp/knights`).
const knightsChannel = MethodChannel('rapp/knights');

enum KnightsHow { opened, focused, missing, failed }

class KnightsResult {
  const KnightsResult(this.how, {this.path, this.why});
  final KnightsHow how;

  /// The copy that was started (opened only).
  final String? path;

  /// The system's words when it did not open (failed only).
  final String? why;
}

/// The folder of rapp.app from the GUI's own executable (…/rapp.app/Contents/MacOS/rapp), or null.
String? macAppOf(String exe) {
  const tail = '/Contents/MacOS/';
  final i = exe.lastIndexOf(tail);
  if (i <= 0) return null;
  final app = exe.substring(0, i);
  return app.endsWith('.app') ? app : null;
}

String _dirOf(String path, String sep) {
  final i = path.lastIndexOf(sep);
  return i <= 0 ? path : path.substring(0, i);
}

/// Where the round table may be on [os] (Platform.operatingSystem), in the order tried. [exe] is rApp's own
/// executable, [home] the person's home folder.
List<String> knightsCandidates({required String os, required String exe, String? home}) {
  switch (os) {
    case 'macos':
      final app = macAppOf(exe);
      return [
        if (home != null && home.isNotEmpty) '$home/Applications/rapp-roundtable.app',
        '/Applications/rapp-roundtable.app',
        if (app != null) '$app/Contents/Helpers/rapp-roundtable.app',
      ];
    case 'windows':
      return ['${_dirOf(exe, r'\')}\\roundtable\\rapp-roundtable.exe'];
    case 'linux':
      return ['${_dirOf(exe, '/')}/roundtable/rapp-roundtable'];
    default:
      return const [];
  }
}

/// The rapp command rApp carries, for the window to use (RAPP_ROUNDTABLE_RAPP): the same version as this rApp.
String? knightsRappOf({required String os, required String exe}) {
  switch (os) {
    case 'macos':
      final app = macAppOf(exe);
      return app == null ? null : '$app/Contents/MacOS/rapp-cli';
    case 'windows':
      return '${_dirOf(exe, r'\')}\\rapp-cli.exe';
    case 'linux':
      return '${_dirOf(exe, '/')}/rapp-cli';
    default:
      return null;
  }
}

/// The window's environment: rApp's, without what would make rapp take it for a Host's terminal, and with [rapp].
Map<String, String> knightsEnv(Map<String, String> parent, {String? rapp}) => {
      for (final e in parent.entries)
        if (e.key != 'RAPP_TERM' && e.key != 'RAPP_HOST_DIR') e.key: e.value,
      'RAPP_ROUNDTABLE_RAPP': ?rapp,
    };

/// Opens the round table's window. Fakes take its place in tests ([knightsWindow]).
class KnightsWindow {
  KnightsWindow({
    this.channel = knightsChannel,
    String? os,
    String? exe,
    Map<String, String>? env,
    bool Function(String path)? exists,
    Future<void> Function(String path, Map<String, String> env)? start,
  })  : _os = os ?? Platform.operatingSystem,
        _exe = exe ?? Platform.resolvedExecutable,
        _env = env ?? Platform.environment,
        _exists = exists ?? ((p) => FileSystemEntity.typeSync(p) != FileSystemEntityType.notFound),
        _start = start ?? _startDetached;

  /// The macOS runner's side.
  final MethodChannel channel;
  final String _os;
  final String _exe;
  final Map<String, String> _env;
  final bool Function(String) _exists;
  final Future<void> Function(String, Map<String, String>) _start;

  static Future<void> _startDetached(String path, Map<String, String> env) async {
    await Process.start(path, const [], mode: ProcessStartMode.detached, environment: env, includeParentEnvironment: false);
  }

  /// Whether this computer can have the window at all (a phone or a tablet cannot).
  bool get supported => _os == 'macos' || _os == 'windows' || _os == 'linux';

  Future<KnightsResult> open() async {
    final home = _env['HOME'] ?? _env['USERPROFILE'];
    final paths = knightsCandidates(os: _os, exe: _exe, home: home);
    final cli = knightsRappOf(os: _os, exe: _exe);
    final rapp = cli != null && _exists(cli) ? cli : null;
    if (_os == 'macos') {
      // Running already (whichever copy): to the front. Else LaunchServices starts the first copy found.
      try {
        final r = await channel.invokeMapMethod<String, Object?>('open', {
          'bundleId': knightsBundleId,
          'paths': paths,
          'env': {'RAPP_ROUNDTABLE_RAPP': ?rapp},
        });
        return switch (r?['how']) {
          'opened' => KnightsResult(KnightsHow.opened, path: r?['path'] as String?),
          'focused' => const KnightsResult(KnightsHow.focused),
          'missing' => const KnightsResult(KnightsHow.missing),
          _ => KnightsResult(KnightsHow.failed, why: r?['why'] as String?),
        };
      } on PlatformException catch (e) {
        return KnightsResult(KnightsHow.failed, why: e.message);
      } on MissingPluginException {
        return const KnightsResult(KnightsHow.missing);
      }
    }
    // Windows, Linux: the window keeps itself to one (a second start brings the first to the front, spec §5).
    for (final p in paths) {
      if (!_exists(p)) continue;
      try {
        await _start(p, knightsEnv(_env, rapp: rapp));
        return KnightsResult(KnightsHow.opened, path: p);
      } on Object catch (e) {
        return KnightsResult(KnightsHow.failed, why: '$e');
      }
    }
    return const KnightsResult(KnightsHow.missing);
  }
}

/// The one the app uses; tests put a fake here.
KnightsWindow knightsWindow = KnightsWindow();

/// 「圆桌骑士」's tap (and ⌃⌘K): opens the window; says in a line at the bottom when it is not there or did not open.
Future<KnightsResult> openKnights(BuildContext context) async {
  final messenger = ScaffoldMessenger.maybeOf(context);
  final words = context.chatWords;
  final r = await knightsWindow.open();
  final line = switch (r.how) {
    KnightsHow.missing => words.charTableMissing,
    KnightsHow.failed => words.charTableOpenFailed(r.why ?? '?'),
    _ => null,
  };
  if (line != null) messenger?.showSnackBar(SnackBar(content: Text(line)));
  return r;
}

/// Puts 「圆桌骑士 ›」 in the needs-you list on a computer that can have the window ([deskRtKnightsOpen], read by
/// char_table/entry.dart); the tap opens it over [context] (the app's navigator), where a line at the bottom can show.
void wireKnights(BuildContext? Function() context) {
  if (!knightsWindow.supported) return;
  deskRtKnightsOpen.value = () {
    final c = context();
    if (c != null && c.mounted) unawaited(openKnights(c));
  };
}
