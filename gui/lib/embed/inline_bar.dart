// 就地写作条 (inline-ime spec 2026-12-13): the writing panel's editor in one line, where the eyes are — the text
// terminal's cursor row, or on a streamed picture the marked text box, the last click, or the bottom centre.
// This file holds what is pure: where a key goes (§4.3), where the bar sits (§4.1), and its small label.
//
// INLINE-BAR: 就地写作条第一期，随时可能撤下来。凡是标着 INLINE-BAR 的地方都属于它（`grep -rn INLINE-BAR`）；
// 怎么撤，见规格 docs/superpowers/specs/2026-12-13-rapp-inline-ime-design.md 末尾的「撤下来」。
import 'dart:math' as math;
import 'dart:ui';

import '../l10n/embed/embed_words.dart';

/// INLINE-BAR 总开关。false：哪里都不再开写作条（终端、macOS 串流画面都一样，macOS runner 也不再截键），按键和
/// 合并以前一样；app 配置页不显示「在画面上打中文」。不改代码也能关：构建时加 `--dart-define=RAPP_INLINE_BAR=false`。
/// 不是常量，测试可以改它。
/// 2026-12-13 东家让先关掉：Windows 上远端打一个英文字母就弹写作条，太抢、又没地方关；Mac、Linux 一起关。
/// 要重新打开：改回 true，或构建时加 `--dart-define=RAPP_INLINE_BAR=true`。
bool inlineBarOn = const bool.fromEnvironment('RAPP_INLINE_BAR', defaultValue: false);

/// Where the bar was asked to stand, in global (window) coordinates.
sealed class BarAnchor {
  const BarAnchor();
}

/// A text terminal's cursor cell: the bar starts at the cell's left, on its row, and runs to [right] (the
/// terminal's right edge).
class BarAtCell extends BarAnchor {
  const BarAtCell(this.cell, {required this.right});
  final Rect cell;
  final double right;

  @override
  bool operator ==(Object other) => other is BarAtCell && other.cell == cell && other.right == right;

  @override
  int get hashCode => Object.hash(cell, right);
}

/// A point on a streamed picture (the marked text box, the last click): the bar is centred on it.
class BarAtPoint extends BarAnchor {
  const BarAtPoint(this.at);
  final Offset at;

  @override
  bool operator ==(Object other) => other is BarAtPoint && other.at == at;

  @override
  int get hashCode => at.hashCode;
}

/// Nothing marked and nothing clicked: the writing panel's own place (bottom centre by default).
class BarAtRest extends BarAnchor {
  const BarAtRest();

  @override
  bool operator ==(Object other) => other is BarAtRest;

  @override
  int get hashCode => 0;
}

/// The bar while it is up: where, what its label says, and whether the key hint line shows.
class InlineBar {
  // The parameter is `tag` (callers pass the input method's name); the field is private so [tag] can fill in the default.
  // ignore: prefer_initializing_formals
  const InlineBar({this.anchor = const BarAtRest(), String? tag, this.hint = false}) : _tag = tag;
  final BarAnchor anchor;

  /// 「本机」 ([barLocalTag], when made with none), or the input method's name when it is one people know by name
  /// (豆包, 讯飞…).
  String get tag => _tag ?? barLocalTag;
  final String? _tag;

  /// The faint 「⏎ 发送　⌃⏎ 展开　Esc 收起」 under the bar (the first [barHintTimes] bars of a launch).
  final bool hint;

  InlineBar copyWith({BarAnchor? anchor, String? tag, bool? hint}) =>
      InlineBar(anchor: anchor ?? this.anchor, tag: tag ?? _tag, hint: hint ?? this.hint);
}

String get barLocalTag => embedNow.inlineBarLocalTag;
String get barKeysHint => embedNow.inlineBarKeysHint;
String get barOfflineNote => embedNow.inlineBarOfflineNote;
String get barSending => embedNow.composerPanelSending;

/// How many bars of one launch show [barKeysHint].
const barHintTimes = 3;

/// The bar is at least this many Chinese characters wide (spec §4.1: 20).
const barMinChars = 20;

/// The bar's border, each side.
const barBorder = 1.5;

/// The bar's first line: the editor's one line (48, its insets included) and the border, at the panel's zoom.
double barLineHeight(double scale) => 48 * scale + 2 * barBorder;

/// The bar's least width: [barMinChars] characters of [textSize] at the zoom, its padding and its label.
double barMinWidth(double textSize, double scale) => barMinChars * textSize * scale + 96;

/// The label for local input method [id] (a TIS id on macOS, `fcitx5` / `ibus:<engine>` on Linux): the name of a
/// voice or third-party input method people know by name, else [barLocalTag].
String barTagOf(String? id) {
  if (id == null) return barLocalTag;
  final s = id.toLowerCase();
  final w = embedNow;
  if (s.contains('doubao')) return w.inlineBarImeDoubao;
  if (s.contains('iflytek') || s.contains('xunfei')) return w.inlineBarImeIflytek;
  if (s.contains('sogou')) return w.inlineBarImeSogou;
  if (s.contains('wetype') || s.contains('wechat')) return w.inlineBarImeWechat;
  if (s.contains('baidu')) return w.inlineBarImeBaidu;
  if (s.contains('squirrel') || s.contains('rime')) return w.inlineBarImeSquirrel;
  return barLocalTag;
}

/// Where the bar's block goes on a stage of [stage] size (stage coordinates; [anchor] already converted to them):
/// its left, top and width. The block is [height] tall (its first line, the editor's, [line] tall); [minWidth] is
/// [barMinChars] characters and the label. It never leaves the stage by more than [margin], and stays above a soft
/// [keyboard].
///
/// - A cell: from the cell to [BarAtCell.right], at least [minWidth]; moved left when the cursor is too far right.
///   Its first line is centred on the cell's row.
/// - A point: [pointWidth] wide (less on a narrow stage), centred on the point, its first line on it.
/// - At rest: [pointWidth] wide, bottom centre, [restBottom] up from the stage's bottom.
Rect barRect({
  required BarAnchor anchor,
  required Size stage,
  required double height,
  required double line,
  required double minWidth,
  double pointWidth = 520,
  double restBottom = 64,
  double margin = 8,
  double keyboard = 0,
}) {
  final room = math.max(0.0, stage.width - 2 * margin);
  double width, left, top;
  switch (anchor) {
    case BarAtCell(:final cell, :final right):
      width = math.min(room, math.max(minWidth, right - cell.left));
      left = cell.left;
      top = cell.center.dy - line / 2;
    case BarAtPoint(:final at):
      width = math.min(room, math.max(minWidth, pointWidth));
      left = at.dx - width / 2;
      top = at.dy - line / 2;
    case BarAtRest():
      width = math.min(room, math.max(minWidth, pointWidth));
      left = (stage.width - width) / 2;
      top = stage.height - restBottom - height;
  }
  // Inside the stage: the right edge first, so a cursor too far right moves the bar left; the left margin wins.
  left = math.max(margin, math.min(left, stage.width - margin - width));
  final bottomLimit = stage.height - margin - keyboard;
  top = math.max(margin, math.min(top, bottomLimit - height));
  return Rect.fromLTWH(left, top, width, height);
}

/// What one key does on a picture or a text terminal with the keys (spec §4.3), after the voice hotkey has had it.
enum KeyWay {
  /// Rule 1: the bar has the caret and takes it (its own rules: composing, ⏎, Esc…).
  bar,

  /// Rules 2, 3, 5: the key goes to A as a key, as today.
  remote,

  /// Rule 4: a modifier alone; the local input method sees it (single-Shift switching), A as today.
  modifier,

  /// Rule 6: the bar opens and this key goes into it (into the local input method).
  openBar,

  /// Rule 6 with the app set to 「打开写作版」: the writing panel opens and this key goes into it.
  openPanel,
}

/// The app's choice for 「在画面上打中文」 (spec §4.6).
enum ChineseOnPicture {
  /// 就地写作条 (default).
  bar,

  /// 打开写作版: the writing panel opens, the first letter into pinyin.
  panel,

  /// 上屏就发（仅局域网）. Not built yet: it behaves as [bar] (inline-ime spec, 实现偏差).
  live,
}

ChineseOnPicture? chineseFromJson(Object? v) => switch (v) {
      'bar' => ChineseOnPicture.bar,
      'panel' => ChineseOnPicture.panel,
      'live' => ChineseOnPicture.live,
      _ => null,
    };

String chineseToJson(ChineseOnPicture c) => c.name;

/// The words for each choice (app 配置).
Map<ChineseOnPicture, String> get chineseLabels => {
      ChineseOnPicture.bar: embedNow.inlineBarChoiceBar,
      ChineseOnPicture.panel: embedNow.inlineBarChoicePanel,
      ChineseOnPicture.live: embedNow.inlineBarChoiceLive,
    };

/// One key, in the order of spec §4.3 (the voice hotkey has already had it).
///
/// [barFocused]: the bar is up and has the caret. [remoteIme]: 「用远端输入法」 is on (rules 1 and 6 are skipped).
/// [commandOrControl]: ⌘ or ⌃ is held. [controlKey]: Return, Tab, Backspace, Delete, Esc, arrows, Home/End/PageUp/
/// PageDown or an F key. [modifierOnly]: only a modifier went down. [character]: what the key types (null: nothing
/// printable). [localAscii]: the local input source is ASCII; null when it cannot be told, which counts as ASCII so
/// an English key never changes (G6). [repeat]: a held key's repeat. [secure]: A's focus is in a password field.
/// [allowed]: the bar may open here (the writing panel is allowed, the stage takes input). [choice]: the app's
/// 「在画面上打中文」.
KeyWay keyWay({
  required bool barFocused,
  required bool remoteIme,
  required bool commandOrControl,
  required bool controlKey,
  required bool modifierOnly,
  required String? character,
  required bool? localAscii,
  bool repeat = false,
  bool secure = false,
  bool allowed = true,
  ChineseOnPicture choice = ChineseOnPicture.bar,
}) {
  if (barFocused && !remoteIme) return KeyWay.bar;
  if (commandOrControl) return KeyWay.remote;
  if (controlKey) return KeyWay.remote;
  if (modifierOnly) return KeyWay.modifier;
  if (remoteIme || !allowed || secure || repeat || localAscii != false || !opensBar(character)) return KeyWay.remote;
  return choice == ChineseOnPicture.panel ? KeyWay.openPanel : KeyWay.openBar;
}

/// A key that starts writing: one printable character that is not a space (a space with nothing composed is a
/// space: a pager's page key, a game's jump), not a control character and not a function key's private code.
bool opensBar(String? character) {
  if (character == null || character.isEmpty) return false;
  final runes = character.runes.toList();
  if (runes.length != 1) return false;
  final r = runes.single;
  if (r <= 0x20 || r == 0x7f) return false;
  if (r >= 0x80 && r < 0xa0) return false;
  if (r >= 0xf700 && r <= 0xf8ff) return false; // AppKit's function keys
  return true;
}

/// 豆包直发's clipboard copy and the bar (spec §4.5): a recording that began while [sid]'s bar was up, and during
/// which the bar's text changed, already wrote into the bar: its clipboard copy is not sent again. One that wrote
/// nothing there (an input method that does not type into text fields) puts its words into the bar instead.
class DictationIntoBar {
  /// Per recording: the session whose bar was up and its change count then.
  final _at = <Object, int>{};

  /// A recording for [sid] started; [changes] is its bar's change count, null when no bar is up.
  void started(Object sid, int? changes) {
    if (changes == null) {
      _at.remove(sid);
    } else {
      _at[sid] = changes;
    }
  }

  /// The recording for [sid] gave its text. [barUp]: the bar is still up; [changes]: its change count now.
  DictationWay done(Object sid, {required bool barUp, required int changes}) {
    final from = _at.remove(sid);
    if (!barUp) return DictationWay.send;
    if (from != null && changes != from) return DictationWay.drop;
    return DictationWay.intoBar;
  }
}

enum DictationWay {
  /// No bar: sent as today.
  send,

  /// The bar already got these words from the input method: nothing more.
  drop,

  /// The bar is up and got nothing: the words go in at its caret.
  intoBar,
}
