// 「圆桌骑士」 on a computer (rt-mac-pack spec §4): the round table's own window, the rapp-roundtable app. A tap opens
// it, or brings it to the front when it is already open. Which copy: the one rApp carries (macOS:
// rapp.app/Contents/Helpers; Windows and Linux: roundtable/ beside rapp), so an update of rApp is an update of the
// window (rt-update). A copy put in by hand (~/Applications, /Applications) is opened only when rApp carries none (a
// build of its own). macOS: when the copy open is not the carried one (the old one left running across an update, or
// one put in by hand), rApp asks before closing it: what is typed in it and not sent would be lost. The window runs
// rapp as the owner, never as a Host's terminal: no RAPP_TERM, no RAPP_HOST_DIR (the window drops them too,
// rt-mac-pack spec §6).
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../char_table/entry.dart' show deskRtKnightsOpen;
import '../l10n/chat/chat_l10n.dart' show ChatL10n;
import '../l10n/words.dart';
import '../ui/popup_motion.dart';

/// The round table app's bundle identifier (rapp-roundtable src-tauri/tauri.conf.json).
const knightsBundleId = 'app.rapp.roundtable';

/// What the macOS runner answers (MainFlutterWindow.swift, `rapp/knights`).
const knightsChannel = MethodChannel('rapp/knights');

/// opened: started; focused: brought to the front; missing: none here; failed: the system said no; other (macOS): a
/// copy that is not the carried one is open, nothing done, ask ([KnightsWindow.keep] or [KnightsWindow.switchTo]);
/// notClosed: the open copy did not quit, so the carried one was not started.
enum KnightsHow { opened, focused, missing, failed, other, notClosed }

/// A copy of the round table running now (macOS).
class KnightsRunning {
  const KnightsRunning({required this.pid, required this.path, this.version});
  final int pid;

  /// The app it runs from now: an update moves the old rapp.app aside (…/previous/rapp.backup/…) and the path follows
  /// it; empty when the app is gone from disk.
  final String path;

  /// That app's version, read from disk; null when unreadable.
  final String? version;

  static KnightsRunning? from(Object? o) {
    if (o is! Map) return null;
    final pid = o['pid'];
    if (pid is! int) return null;
    final path = o['path'];
    final version = o['version'];
    return KnightsRunning(pid: pid, path: path is String ? path : '', version: version is String ? version : null);
  }
}

class KnightsResult {
  const KnightsResult(this.how, {this.path, this.why, this.version, this.running});
  final KnightsHow how;

  /// The copy that was started (opened); the carried copy that switching would start (other).
  final String? path;

  /// The system's words when it did not open (failed only).
  final String? why;

  /// The carried copy's version (other only; null when unreadable).
  final String? version;

  /// The copy open instead of the carried one (other only).
  final KnightsRunning? running;
}

/// The same app folder: macOS folders do not care about case, and a trailing slash says nothing.
bool knightsSamePath(String a, String b) {
  String norm(String p) => (p.endsWith('/') ? p.substring(0, p.length - 1) : p).toLowerCase();
  return a.isNotEmpty && norm(a) == norm(b);
}

/// What a tap does on macOS, from the copy wanted ([want]: the first of [knightsCandidates] that is there) and the
/// copies running now.
enum KnightsPlan { open, focus, ask, missing }

KnightsPlan knightsPlan(String? want, List<KnightsRunning> running) {
  if (running.isEmpty) return want == null ? KnightsPlan.missing : KnightsPlan.open;
  // rApp carries none (a build of its own): whichever copy is open.
  if (want == null) return KnightsPlan.focus;
  if (running.any((r) => knightsSamePath(r.path, want))) return KnightsPlan.focus;
  return KnightsPlan.ask;
}

/// An app an update moved aside (rust/update apply.rs: previous/rapp.backup, previous/.rapp-old.backup): opened by
/// its path, LaunchServices might start a second copy instead of bringing the running one forward.
bool _setAside(String path) => path.contains('.backup/');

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
      // The carried one first (rt-update): it is the one updated with rApp. The others only for a build without it.
      final app = macAppOf(exe);
      return [
        if (app != null) '$app/Contents/Helpers/rapp-roundtable.app',
        if (home != null && home.isNotEmpty) '$home/Applications/rapp-roundtable.app',
        '/Applications/rapp-roundtable.app',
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

  /// Whether this computer can have the window at all (a phone or a tablet cannot). On Linux only when the package
  /// carries it (the desktop package has it only when built with the round table, linux-parity #7): otherwise the
  /// entry would only say it is missing.
  bool get supported =>
      _os == 'macos' ||
      _os == 'windows' ||
      (_os == 'linux' && knightsCandidates(os: _os, exe: _exe, home: _env['HOME']).any(_exists));

  Future<KnightsResult> open() async {
    final home = _env['HOME'] ?? _env['USERPROFILE'];
    final paths = knightsCandidates(os: _os, exe: _exe, home: home);
    if (_os == 'macos') {
      final String? want = paths.where(_exists).firstOrNull;
      try {
        final running = await _running();
        switch (knightsPlan(want, running)) {
          case KnightsPlan.missing:
            return const KnightsResult(KnightsHow.missing);
          case KnightsPlan.open:
            return _openAt(want!, KnightsHow.opened);
          case KnightsPlan.focus:
            return want != null ? _openAt(want, KnightsHow.focused) : keep(running.first);
          case KnightsPlan.ask:
            return KnightsResult(KnightsHow.other, path: want, version: await _version(want!), running: running.first);
        }
      } on PlatformException catch (e) {
        return KnightsResult(KnightsHow.failed, why: e.message);
      } on MissingPluginException {
        return const KnightsResult(KnightsHow.missing);
      }
    }
    // Windows, Linux: the window keeps itself to one (a second start brings the first to the front, spec §5).
    final rapp = _rapp();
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

  /// At rApp's start (macOS): the copy open when it is not the carried one, as [open] would find it; else null.
  Future<KnightsResult?> look() async {
    if (_os != 'macos') return null;
    final paths = knightsCandidates(os: _os, exe: _exe, home: _env['HOME']);
    final String? want = paths.where(_exists).firstOrNull;
    try {
      final running = await _running();
      if (knightsPlan(want, running) != KnightsPlan.ask) return null;
      return KnightsResult(KnightsHow.other, path: want, version: await _version(want!), running: running.first);
    } on PlatformException {
      return null;
    } on MissingPluginException {
      return null;
    }
  }

  /// 「先用开着的」: the open copy to the front. By its path (a minimized window comes back too), unless the app is
  /// gone or set aside by an update: then by its pid.
  Future<KnightsResult> keep(KnightsRunning r) async {
    if (r.path.isNotEmpty && !_setAside(r.path)) return _openAt(r.path, KnightsHow.focused);
    try {
      final a = await channel.invokeMapMethod<String, Object?>('front', {'pid': r.pid});
      return a?['how'] == 'focused'
          ? const KnightsResult(KnightsHow.focused)
          : KnightsResult(KnightsHow.failed, why: a?['why'] as String?);
    } on PlatformException catch (e) {
      return KnightsResult(KnightsHow.failed, why: e.message);
    } on MissingPluginException {
      return const KnightsResult(KnightsHow.missing);
    }
  }

  /// 「关掉，换成新的」: every open copy is asked to quit (as ⌘Q does), then the carried one ([other]'s path) starts.
  Future<KnightsResult> switchTo(KnightsResult other) async {
    final want = other.path;
    if (want == null) return const KnightsResult(KnightsHow.missing);
    try {
      final q = await channel.invokeMapMethod<String, Object?>('quit', {'bundleId': knightsBundleId});
      if (q?['ok'] != true) return const KnightsResult(KnightsHow.notClosed);
      return _openAt(want, KnightsHow.opened);
    } on PlatformException catch (e) {
      return KnightsResult(KnightsHow.failed, why: e.message);
    } on MissingPluginException {
      return const KnightsResult(KnightsHow.missing);
    }
  }

  /// The rapp-cli this rApp carries, when it is there.
  String? _rapp() {
    final cli = knightsRappOf(os: _os, exe: _exe);
    return cli != null && _exists(cli) ? cli : null;
  }

  Future<List<KnightsRunning>> _running() async {
    final r = await channel.invokeListMethod<Object?>('running', {'bundleId': knightsBundleId});
    return [for (final o in r ?? const <Object?>[]) ?KnightsRunning.from(o)];
  }

  Future<String?> _version(String path) async {
    try {
      return await channel.invokeMethod<String>('version', {'path': path});
    } on PlatformException {
      return null;
    }
  }

  /// Through LaunchServices: a copy already running there gets a reopen (its window comes back, minimized or not).
  Future<KnightsResult> _openAt(String path, KnightsHow how) async {
    final rapp = _rapp();
    try {
      final r = await channel.invokeMapMethod<String, Object?>('open', {
        'path': path,
        'env': {'RAPP_ROUNDTABLE_RAPP': ?rapp},
      });
      if (r?['how'] == 'opened') return KnightsResult(how, path: path);
      return KnightsResult(KnightsHow.failed, why: r?['why'] as String?);
    } on PlatformException catch (e) {
      return KnightsResult(KnightsHow.failed, why: e.message);
    } on MissingPluginException {
      return const KnightsResult(KnightsHow.missing);
    }
  }
}

/// The one the app uses; tests put a fake here.
KnightsWindow knightsWindow = KnightsWindow();

/// 「圆桌骑士」's tap (and ⌃⌘K): opens the window; says in a line at the bottom when it is not there or did not open.
/// macOS, another copy open: asks first ([askKnightsSwitch]).
Future<KnightsResult> openKnights(BuildContext context) async {
  final messenger = ScaffoldMessenger.maybeOf(context);
  final words = context.chatWords;
  var r = await knightsWindow.open();
  if (r.how == KnightsHow.other && context.mounted) r = await askKnightsSwitch(context, r);
  _sayKnights(messenger, words, r);
  return r;
}

void _sayKnights(ScaffoldMessengerState? messenger, ChatL10n words, KnightsResult r) {
  final line = switch (r.how) {
    KnightsHow.missing => words.charTableMissing,
    KnightsHow.failed => words.charTableOpenFailed(r.why ?? '?'),
    KnightsHow.notClosed => words.charTableNotClosed,
    _ => null,
  };
  if (line != null) messenger?.showSnackBar(SnackBar(content: Text(line)));
}

/// The words of the question when [r] (other) is open: with both versions when they are known and differ.
String knightsSwitchBody(ChatL10n words, KnightsResult r) {
  final (old, now) = (r.running?.version, r.version);
  return old != null && now != null && old != now ? words.charTableOldBody(old, now) : words.charTableOtherBody;
}

/// Another copy than the carried one is open ([r], other): 「先用开着的」 brings it forward, 「关掉，换成新的」 closes it and
/// opens the carried one. Dismissed: nothing happens (other comes back).
Future<KnightsResult> askKnightsSwitch(BuildContext context, KnightsResult r) async {
  final words = context.chatWords;
  final running = r.running;
  if (running == null) return r;
  final pick = await showDialog<bool>(
    context: context,
    animationStyle: popupMotion(context),
    builder: (c) => AlertDialog(
      title: Text(words.charTableOtherTitle),
      content: Text(knightsSwitchBody(words, r)),
      actions: [
        TextButton(onPressed: () => Navigator.pop(c, false), child: Text(words.charTableKeepOpen)),
        FilledButton(onPressed: () => Navigator.pop(c, true), child: Text(words.charTableSwitch)),
      ],
    ),
  );
  return switch (pick) {
    true => knightsWindow.switchTo(r),
    false => knightsWindow.keep(running),
    null => r,
  };
}

/// Once after rApp starts (an update restarts it, rt-update): when the copy open is not the carried one, a line at the
/// bottom says so, with 「换成新的」 that asks ([askKnightsSwitch]). Nothing is closed without asking.
Future<void> checkKnightsOnStart(BuildContext? Function() context, {Duration after = const Duration(seconds: 3)}) async {
  if (!knightsWindow.supported) return;
  await Future<void>.delayed(after);
  final r = await knightsWindow.look();
  final c = context();
  if (r == null || c == null || !c.mounted) return;
  final messenger = ScaffoldMessenger.maybeOf(c);
  final words = c.chatWords;
  messenger?.showSnackBar(SnackBar(
    duration: const Duration(seconds: 20),
    content: Text(words.charTableOtherLine),
    action: SnackBarAction(
      label: words.charTableSwitchShort,
      onPressed: () async {
        final c2 = context();
        if (c2 == null || !c2.mounted) return;
        final m = ScaffoldMessenger.maybeOf(c2);
        _sayKnights(m, words, await askKnightsSwitch(c2, r));
      },
    ),
  ));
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
