import 'dart:ui' show Offset, Size;

import '../l10n/language.dart';
import '../ui/workspace_store.dart' show oneLine;
import 'inline_bar.dart';
import 'session_port.dart';
import 'stream_choice.dart';

/// The file format version `apps.json` and the built-in asset carry.
const profilesVersion = 1;
const profileModes = {'duogray', 'duocolor', 'color16'};
const profileDensities = {'saver1x', 'adaptive', 'original'};
const profileFps = {1, 5, 15, 30};

/// What to do after the text of a message is sent into the app.
enum AfterSend { none, pressReturn }

/// JSON names are `none` / `return`; anything else is null (the field is dropped).
AfterSend? afterSendFromJson(Object? v) => switch (v) {
      'none' => AfterSend.none,
      'return' => AfterSend.pressReturn,
      _ => null,
    };

String afterSendToJson(AfterSend a) => a == AfterSend.none ? 'none' : 'return';

enum RuleAction { hide, noComposer }

/// Where the app's text box sits in its main window: a click there before a send puts A's focus
/// in it. [x] is a share of the content width; [dy] is content points down from the top, or up
/// from the bottom when [fromBottom] (a chat box stays put when the window grows).
class InputPoint {
  const InputPoint(this.x, this.dy, {this.fromBottom = false});

  final double x;
  final double dy;
  final bool fromBottom;

  /// The point [p] marked in a content area of [size]: measured from the nearer edge.
  factory InputPoint.at(Offset p, Size size) {
    final x = size.width > 0 ? (p.dx / size.width).clamp(0.0, 1.0) : 0.5;
    final y = p.dy.clamp(0.0, size.height);
    return y > size.height / 2
        ? InputPoint(x, size.height - y, fromBottom: true)
        : InputPoint(x, y);
  }

  /// Where the point is in a content area of [size].
  Offset inContent(Size size) => Offset(
        x * size.width,
        (fromBottom ? size.height - dy : dy).clamp(0.0, size.height),
      );

  Map<String, Object?> toJson() => {'x': x, fromBottom ? 'bottom' : 'top': dy};

  /// Null unless [j] has `x` in 0–1 and exactly one of `top`/`bottom`, not negative.
  static InputPoint? fromJson(Object? j) {
    if (j is! Map) return null;
    final x = j['x'], top = j['top'], bottom = j['bottom'];
    if (x is! num || x < 0 || x > 1) return null;
    if ((top == null) == (bottom == null)) return null;
    final dy = top ?? bottom;
    if (dy is! num || dy < 0 || !dy.isFinite) return null;
    return InputPoint(x.toDouble(), dy.toDouble(), fromBottom: bottom != null);
  }

  @override
  bool operator ==(Object other) =>
      other is InputPoint && other.x == x && other.dy == dy && other.fromBottom == fromBottom;

  @override
  int get hashCode => Object.hash(x, dy, fromBottom);
}

/// The writing panel's place when the app has none: bottom centre, 8 up.
const defaultComposerAt = InputPoint(0.5, 8, fromBottom: true);

/// One window rule: matches a window by kind and title glob; the first matching rule wins.
class WindowRule {
  const WindowRule({this.kind, this.title, this.child = true, required this.action});

  final WindowKind? kind;
  final String? title;

  /// True: only windows that are not the main window match.
  final bool child;
  final RuleAction action;

  Map<String, Object?> toJson() => {
        if (kind != null) 'kind': kind!.name,
        if (title != null) 'title': title,
        if (!child) 'child': false,
        'action': action.name,
      };

  /// A bad rule (not an object, unknown kind/action, wrong types) is null.
  static WindowRule? fromJson(Object? j) {
    if (j is! Map) return null;
    final k = j['kind'], t = j['title'], c = j['child'], a = j['action'];
    WindowKind? kind;
    if (k != null) {
      if (k is! String) return null;
      kind = WindowKind.values.where((v) => v.name == k).firstOrNull;
      if (kind == null) return null;
    }
    if (t != null && t is! String) return null;
    if (c != null && c is! bool) return null;
    final action = RuleAction.values.where((v) => v.name == a).firstOrNull;
    if (action == null) return null;
    return WindowRule(kind: kind, title: t as String?, child: (c as bool?) ?? true, action: action);
  }

  @override
  bool operator ==(Object other) =>
      other is WindowRule &&
      other.kind == kind &&
      other.title == title &&
      other.child == child &&
      other.action == action;

  @override
  int get hashCode => Object.hash(kind, title, child, action);

  @override
  String toString() => 'WindowRule($kind, $title, child: $child, $action)';
}

/// One profile as written in a file. Every field is nullable: null means "not written".
class AppProfile {
  AppProfile({
    required this.ids,
    this.name,
    this.names,
    this.mode,
    this.density,
    this.fps,
    this.afterSend,
    this.composer,
    this.recordInput,
    this.typeToCompose,
    this.chinese,
    this.remoteIme,
    this.focusPane,
    this.rime,
    this.phrases,
    this.input,
    this.composerAt,
    this.windows,
    this.stateRules,
    this.tested,
  });

  List<String> ids;
  String? name;

  /// A built-in profile's name in each language (`{"en": …, "zh": …, "ja": …}`, i18n spec §1.3); never written to
  /// the person's own file: what they save is [name], and only when they named it themselves.
  Map<String, String>? names;
  String? mode;
  String? density;
  int? fps;
  AfterSend? afterSend;
  bool? composer;
  bool? recordInput;

  /// False: a letter key on this app's picture goes to A instead of opening the writing panel.
  bool? typeToCompose;

  /// 「在画面上打中文」: what a key typed on the picture with a Chinese local input method opens (inline-ime §4.6).
  ChineseOnPicture? chinese;

  /// 「用远端输入法」 as this app's default: keys go as they are, A's input method composes (inline-ime §4.7).
  bool? remoteIme;

  /// Whether the 智能 preset grays what is outside the focused pane; null inherits (true).
  bool? focusPane;

  /// Whether the built-in input method (iOS, hardware keyboard) types in this app's writing panel: 「内」 or
  /// 「系」; null inherits (true).
  bool? rime;

  /// Whether the 常用语 strip shows over the key bar (iOS) for this app; null inherits (false).
  bool? phrases;
  InputPoint? input;

  /// Where the writing panel sits (its bottom centre); null: [defaultComposerAt].
  InputPoint? composerAt;
  List<WindowRule>? windows;

  /// The state rules pack this app uses: `off`, a pack id, or null to find one by the app's id.
  String? stateRules;
  bool? tested;

  bool matches(String appId) {
    final a = appId.toLowerCase();
    return ids.any((i) => i.toLowerCase() == a);
  }

  bool sharesId(AppProfile other) => ids.any(other.matches);

  /// The name to show: [names] in the app's language, else the English one, else [name].
  String? get shownName => nameIn(currentLanguage);

  /// The name in [l] (see [shownName]).
  String? nameIn(AppLanguage l) => names?[l.name] ?? names?['en'] ?? name;

  /// Whether [n] is one of this profile's own names, in any language: a name the person did not pick themselves.
  bool isOwnName(String n) => n == name || (names?.values.contains(n) ?? false);

  AppProfile copy() => AppProfile(
        ids: [...ids],
        name: name,
        names: names == null ? null : {...names!},
        mode: mode,
        density: density,
        fps: fps,
        afterSend: afterSend,
        composer: composer,
        recordInput: recordInput,
        typeToCompose: typeToCompose,
        chinese: chinese,
        remoteIme: remoteIme,
        focusPane: focusPane,
        rime: rime,
        phrases: phrases,
        input: input,
        composerAt: composerAt,
        windows: windows == null ? null : [...windows!],
        stateRules: stateRules,
        tested: tested,
      );

  Map<String, Object?> toJson() => {
        if (name != null) 'name': name,
        'ids': ids,
        if (mode != null || density != null || fps != null)
          'stream': {
            if (mode != null) 'mode': mode,
            if (density != null) 'density': density,
            if (fps != null) 'fps': fps,
          },
        if (afterSend != null) 'afterSend': afterSendToJson(afterSend!),
        if (composer != null) 'composer': composer,
        if (recordInput != null) 'recordInput': recordInput,
        if (typeToCompose != null) 'typeToCompose': typeToCompose,
        if (chinese != null) 'chinese': chineseToJson(chinese!),
        if (remoteIme != null) 'remoteIme': remoteIme,
        if (focusPane != null) 'focusPane': focusPane,
        if (rime != null) 'rime': rime,
        if (phrases != null) 'phrases': phrases,
        if (input != null) 'input': input!.toJson(),
        if (composerAt != null) 'composerAt': composerAt!.toJson(),
        if (windows != null) 'windows': [for (final w in windows!) w.toJson()],
        if (stateRules != null) 'stateRules': stateRules,
        if (tested != null) 'tested': tested,
      };

  /// Null when [j] is not an object or has no usable id. A bad field is dropped on its own (R7).
  static AppProfile? fromJson(Object? j) {
    if (j is! Map) return null;
    final rawIds = j['ids'];
    if (rawIds is! List) return null;
    final ids = [
      for (final i in rawIds)
        if (i is String && i.trim().isNotEmpty) i.trim(),
    ];
    if (ids.isEmpty) return null;

    String? name;
    final n = j['name'];
    if (n is String) {
      final one = oneLine(n);
      if (one.isNotEmpty) name = String.fromCharCodes(one.runes.take(40));
    }

    Map<String, String>? names;
    final ns = j['names'];
    if (ns is Map) {
      names = {
        for (final e in ns.entries)
          if (e.key is String && e.value is String && oneLine(e.value as String).isNotEmpty)
            e.key as String: String.fromCharCodes(oneLine(e.value as String).runes.take(40)),
      };
      if (names.isEmpty) names = null;
    }

    String? mode, density;
    int? fps;
    final s = j['stream'];
    if (s is Map) {
      if (profileModes.contains(s['mode'])) mode = s['mode'] as String;
      if (profileDensities.contains(s['density'])) density = s['density'] as String;
      if (s['fps'] is int && profileFps.contains(s['fps'])) fps = s['fps'] as int;
    }

    List<WindowRule>? windows;
    final w = j['windows'];
    if (w is List) {
      windows = [
        for (final r in w)
          ?WindowRule.fromJson(r),
      ];
    }

    return AppProfile(
      ids: ids,
      name: name,
      names: names,
      mode: mode,
      density: density,
      fps: fps,
      afterSend: afterSendFromJson(j['afterSend']),
      composer: j['composer'] is bool ? j['composer'] as bool : null,
      recordInput: j['recordInput'] is bool ? j['recordInput'] as bool : null,
      typeToCompose: j['typeToCompose'] is bool ? j['typeToCompose'] as bool : null,
      chinese: chineseFromJson(j['chinese']),
      remoteIme: j['remoteIme'] is bool ? j['remoteIme'] as bool : null,
      focusPane: j['focusPane'] is bool ? j['focusPane'] as bool : null,
      rime: j['rime'] is bool ? j['rime'] as bool : null,
      phrases: j['phrases'] is bool ? j['phrases'] as bool : null,
      input: InputPoint.fromJson(j['input']),
      composerAt: InputPoint.fromJson(j['composerAt']),
      windows: windows,
      stateRules: j['stateRules'] is String && (j['stateRules'] as String).trim().isNotEmpty ? (j['stateRules'] as String).trim() : null,
      tested: j['tested'] is bool ? j['tested'] as bool : null,
    );
  }
}

/// Parses a whole file. A bad top level throws [FormatException]; bad entries are skipped (R7).
List<AppProfile> parseProfiles(Object? json) {
  if (json is! Map || json['version'] != profilesVersion || json['apps'] is! List) {
    throw const FormatException('bad app profiles file');
  }
  return [
    for (final e in json['apps'] as List)
      ?AppProfile.fromJson(e),
  ];
}

Map<String, Object?> profilesToJson(List<AppProfile> apps) => {
      'version': profilesVersion,
      'apps': [for (final a in apps) a.toJson()],
    };

/// A profile with every field filled in. `name == null` means no profile matched the app.
class ResolvedProfile {
  const ResolvedProfile({
    this.name,
    this.stream = startChoice,
    this.afterSend = AfterSend.pressReturn,
    this.composer = true,
    this.recordInput = true,
    this.typeToCompose = true,
    this.chinese = ChineseOnPicture.bar,
    this.remoteIme = false,
    this.focusPane = true,
    this.rime = true,
    this.phrases = false,
    this.input,
    this.composerAt,
    this.windows = const [],
    this.stateRules,
    this.tested = true,
  });

  static const generic = ResolvedProfile();

  final String? name;
  final StreamChoice stream;
  final AfterSend afterSend;
  final bool composer;

  /// Whether what is sent to this app goes into the input record.
  final bool recordInput;

  /// Whether a letter key on the picture opens the writing panel (type-to-compose).
  final bool typeToCompose;

  /// What a key typed with a Chinese local input method opens (inline-ime §4.6).
  final ChineseOnPicture chinese;

  /// 「用远端输入法」 starts on for this app (inline-ime §4.7).
  final bool remoteIme;

  /// Whether the 智能 preset grays what is outside the focused pane.
  final bool focusPane;

  /// Whether the built-in input method types in the writing panel (iOS, with 实体键盘用内置输入法 on).
  final bool rime;

  /// Whether the 常用语 strip shows over the key bar (iOS).
  final bool phrases;

  /// The marked text box; null when none is marked.
  final InputPoint? input;

  /// Where the writing panel sits; null: [defaultComposerAt].
  final InputPoint? composerAt;
  final List<WindowRule> windows;

  /// `off`, a pack id, or null: find the pack by the app's id.
  final String? stateRules;
  final bool tested;
}

/// `*` matches any run (also empty); everything else is literal, case-insensitive,
/// compared per UTF-16 code unit.
bool globMatch(String pattern, String text) {
  final p = pattern.toLowerCase(), t = text.toLowerCase();
  var i = 0, j = 0, star = -1, mark = 0;
  while (j < t.length) {
    if (i < p.length && p[i] == '*') {
      star = i++;
      mark = j;
    } else if (i < p.length && p[i] == t[j]) {
      i++;
      j++;
    } else if (star >= 0) {
      i = star + 1;
      j = ++mark;
    } else {
      return false;
    }
  }
  while (i < p.length && p[i] == '*') {
    i++;
  }
  return i == p.length;
}

/// Mine over built-in, field by field, then the generic default (R6).
ResolvedProfile resolveProfile(String appId, {required List<AppProfile> mine, required List<AppProfile> builtin}) {
  AppProfile? first(List<AppProfile> l) => l.where((p) => p.matches(appId)).firstOrNull;
  final m = first(mine), b = first(builtin);
  if (m == null && b == null) return ResolvedProfile.generic;
  T? pick<T>(T? Function(AppProfile) f) => (m == null ? null : f(m)) ?? (b == null ? null : f(b));
  // A name in the person's own file counts only when they picked it: one of the built-in's own names (an older app
  // saved the Chinese one with any change) shows in the app's language like the built-in.
  final mineName = m?.name;
  final picked = mineName != null && !(b?.isOwnName(mineName) ?? false) ? mineName : null;
  return ResolvedProfile(
    name: picked ?? b?.shownName ?? m?.shownName ?? (m ?? b)!.ids.first,
    stream: StreamChoice(pick((p) => p.mode) ?? startChoice.mode, pick((p) => p.density) ?? startChoice.density,
        pick((p) => p.fps) ?? startChoice.fps),
    afterSend: pick((p) => p.afterSend) ?? AfterSend.pressReturn,
    composer: pick((p) => p.composer) ?? true,
    recordInput: pick((p) => p.recordInput) ?? true,
    typeToCompose: pick((p) => p.typeToCompose) ?? true,
    chinese: pick((p) => p.chinese) ?? ChineseOnPicture.bar,
    remoteIme: pick((p) => p.remoteIme) ?? false,
    focusPane: pick((p) => p.focusPane) ?? true,
    rime: pick((p) => p.rime) ?? true,
    phrases: pick((p) => p.phrases) ?? false,
    input: pick((p) => p.input),
    composerAt: pick((p) => p.composerAt),
    windows: pick((p) => p.windows) ?? const [],
    stateRules: pick((p) => p.stateRules),
    tested: pick((p) => p.tested) ?? true,
  );
}
