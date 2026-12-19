// apps.json: my app profiles, kept in the data root's shared/ dir, plus the built-in ones.
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';

import '../embed/app_profile.dart';
import '../embed/session_port.dart';
import '../embed/stream_choice.dart';
import '../embed/window_rules.dart';
import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';

const appsFile = 'apps.json';
String get appsLoadProblem => _w.appProfileLoadProblem;
String get appsSaveProblem => _w.appProfileSaveProblem;

UiAL10n get _w => lookupUiAL10n(currentLanguage.locale);

enum ProfileSource { builtin, mine, changed }

String sourceLabel(ProfileSource s) => switch (s) {
      ProfileSource.builtin => _w.appProfileBuiltin,
      ProfileSource.mine => _w.appProfileMine,
      ProfileSource.changed => _w.appProfileChanged,
    };

class ProfileRow {
  const ProfileRow({
    required this.name,
    required this.ids,
    required this.source,
    required this.tested,
    this.duplicateOf,
    this.mine,
    this.builtin,
  });
  final String name;
  final List<String> ids;
  final ProfileSource source;
  final bool tested;

  /// Display name of an earlier profile of mine that shares an id with this one.
  final String? duplicateOf;
  final AppProfile? mine, builtin;
}

class AppProfileStore extends ChangeNotifier {
  AppProfileStore(this.dir, {this.builtin = const [], List<AppProfile>? mine, this.problem})
      : _mine = mine ?? [];

  final String dir;
  final List<AppProfile> builtin;
  final List<AppProfile> _mine;
  String? problem;

  /// [problem] is [appsSaveProblem]: the last save failed (told by this flag, not by comparing the words).
  bool get saveFailed => _saveFailed;
  bool _saveFailed = false;

  List<AppProfile> get mine => _mine;

  /// Never throws. No or bad [builtinJson] means no built-ins (not a problem). A missing
  /// apps.json is empty; an unreadable one moves to apps.json.bad and sets [appsLoadProblem].
  static AppProfileStore load(String dir, String? builtinJson) {
    var builtin = <AppProfile>[];
    if (builtinJson != null) {
      try {
        builtin = parseProfiles(jsonDecode(builtinJson));
      } catch (_) {}
    }
    return loadWith(dir, builtin);
  }

  /// [load] with the built-ins already parsed (a relocated data root rereads only apps.json).
  static AppProfileStore loadWith(String dir, List<AppProfile> builtin) {
    final f = File('$dir/$appsFile');
    try {
      if (!f.existsSync()) return AppProfileStore(dir, builtin: builtin);
    } catch (_) {
      return AppProfileStore(dir, builtin: builtin, problem: appsLoadProblem);
    }
    try {
      return AppProfileStore(dir, builtin: builtin, mine: parseProfiles(jsonDecode(f.readAsStringSync())));
    } catch (_) {
      try {
        f.renameSync('$dir/$appsFile.bad');
      } catch (_) {}
      return AppProfileStore(dir, builtin: builtin, problem: appsLoadProblem);
    }
  }

  ResolvedProfile resolve(String appId) => resolveProfile(appId, mine: _mine, builtin: builtin);
  AppProfile? builtinFor(String appId) => builtin.where((p) => p.matches(appId)).firstOrNull;
  AppProfile? mineFor(String appId) => _mine.where((p) => p.matches(appId)).firstOrNull;

  List<AppProfile> snapshot() => [for (final p in _mine) p.copy()];

  void restore(List<AppProfile> snap) {
    _mine
      ..clear()
      ..addAll(snap.map((p) => p.copy()));
    _commit();
  }

  void put(AppProfile p, {AppProfile? replacing}) {
    final i = replacing == null ? -1 : _mine.indexOf(replacing);
    if (i >= 0) {
      _mine[i] = p;
    } else {
      _mine.add(p);
    }
    _commit();
  }

  void remove(AppProfile p) {
    _mine.remove(p);
    _commit();
  }

  void restoreBuiltin(AppProfile b) {
    _mine.removeWhere((p) => p.sharesId(b));
    _commit();
  }

  /// My profile for [appId], created (and appended) when there is none (R16).
  AppProfile _target(String appId, String appName) {
    final existing = mineFor(appId);
    if (existing != null) return existing;
    final b = builtinFor(appId);
    final p = AppProfile(ids: b == null ? [appId] : [...b.ids], name: b == null ? appName : null);
    _mine.add(p);
    return p;
  }

  void addRule(String appId, String appName, WindowRule r) {
    final p = _target(appId, appName);
    p.windows ??= [...(builtinFor(appId)?.windows ?? const <WindowRule>[])];
    p.windows!.insert(0, r);
    _commit();
  }

  bool removeHideRule(String appId, RemoteWindow w, {required bool isMain}) {
    final rules = resolve(appId).windows;
    final i = rules.indexWhere((r) => r.action == RuleAction.hide && ruleMatches(r, w, isMain: isMain));
    if (i < 0) return false;
    final p = _target(appId, resolve(appId).name ?? appId);
    p.windows = [...rules]..removeAt(i);
    _commit();
    return true;
  }

  void rememberStream(String appId, String appName, StreamChoice c) {
    final p = _target(appId, appName);
    p.mode = c.mode;
    p.density = c.density;
    p.fps = c.fps;
    _commit();
  }

  /// 「用远端输入法」 as the app's default (the stream menu's 「记为这个 app 的默认」, inline-ime §4.7).
  void setRemoteIme(String appId, String appName, bool on) {
    _target(appId, appName).remoteIme = on;
    _commit();
  }

  /// Marks the app's text box ([p]), or clears the mark (null).
  void setInputPoint(String appId, String appName, InputPoint? p) {
    _target(appId, appName).input = p;
    _commit();
  }

  /// Whether the app gets a Return after a submitted paste (the ＋ menu's 「直接回车且隐藏」, the settings page's radios).
  void setAfterSend(String appId, String appName, AfterSend a) {
    _target(appId, appName).afterSend = a;
    _commit();
  }

  /// 「内」/「系」 in the app's writing panel (the candidate row's button, the settings page's switch).
  void setRime(String appId, String appName, bool on) {
    _target(appId, appName).rime = on;
    _commit();
  }

  /// The app's state rules: null finds a pack by the app's ids, `'off'` uses none, anything else names a pack.
  void setStateRules(String appId, String appName, String? v) {
    _target(appId, appName).stateRules = v;
    _commit();
  }

  /// Where the app's writing panel sits ([p], its bottom centre), or back to the default (null).
  /// Clearing what is not there writes nothing.
  void setComposerAt(String appId, String appName, InputPoint? p) {
    if (p == null && mineFor(appId)?.composerAt == null) return;
    _target(appId, appName).composerAt = p;
    _commit();
  }

  List<ProfileRow> rows() {
    final out = <ProfileRow>[];
    for (final b in builtin) {
      final m = _mine.where((p) => p.sharesId(b)).firstOrNull;
      final r = resolve(b.ids.first);
      out.add(ProfileRow(
        name: r.name ?? b.ids.first,
        ids: b.ids,
        source: m == null ? ProfileSource.builtin : ProfileSource.changed,
        tested: r.tested,
        mine: m,
        builtin: b,
      ));
    }
    final listed = <AppProfile>[];
    for (final p in _mine) {
      if (builtin.any(p.sharesId)) continue;
      final earlier = listed.where(p.sharesId).firstOrNull;
      out.add(ProfileRow(
        name: p.name ?? p.ids.first,
        ids: p.ids,
        source: ProfileSource.mine,
        tested: p.tested ?? true,
        duplicateOf: earlier == null ? null : (earlier.name ?? earlier.ids.first),
        mine: p,
      ));
      listed.add(p);
    }
    return out;
  }

  /// Told after every change made here (not after [replaceMine]): the sync sends it (sync spec §5 `apps`).
  void Function()? onCommit;

  /// The profiles taken from the center service: saved and shown, not sent back.
  void replaceMine(List<AppProfile> mine) {
    _mine
      ..clear()
      ..addAll(mine);
    try {
      _save();
      _saved();
    } catch (_) {
      _saveFailedNow();
    }
    notifyListeners();
  }

  void _saved() {
    if (_saveFailed) problem = null;
    _saveFailed = false;
  }

  void _saveFailedNow() {
    problem = appsSaveProblem;
    _saveFailed = true;
  }

  void _commit() {
    try {
      _save();
      _saved();
    } catch (_) {
      _saveFailedNow();
    }
    notifyListeners();
    onCommit?.call();
  }

  /// Writes through a temp file and a rename so a failed write leaves the old file whole.
  void _save() {
    Directory(dir).createSync(recursive: true);
    final tmp = File('$dir/$appsFile.tmp');
    try {
      tmp.writeAsStringSync(const JsonEncoder.withIndent('  ').convert(profilesToJson(_mine)), flush: true);
      tmp.renameSync('$dir/$appsFile');
    } catch (_) {
      try {
        if (tmp.existsSync()) tmp.deleteSync();
      } catch (_) {}
      rethrow;
    }
  }
}
