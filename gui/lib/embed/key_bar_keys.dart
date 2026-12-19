// The keys of the virtual key bar (iOS input toggle) and which of them each row holds at a given width and mode.
// Pure data and layout: the widget draws what keyBarRows says and sends what barKeys says.
import '../l10n/common/common_l10n.dart';
import '../l10n/embed/embed_l10n.dart';
import '../l10n/language.dart';
import '../quick/key_layout.dart';
import 'modifier_latch.dart';

enum BarKind { send, mod, copy, paste, cmdT, more }

/// One key. [label] is its face (never translated); [spoken] what a screen reader says, in the app's language.
/// [wire] is the terminal wire name; [code] and [mods] the macOS key code and modifier bits for app sessions;
/// [bit] the latch bit of a mod key.
typedef BarKey = ({
  String id,
  String label,
  String spoken,
  BarKind kind,
  String? wire,
  int? code,
  int mods,
  int? bit,
  bool repeats,
});

const keyBarKeyHeight = 42.0;
const keyBarGap = 4.0;
const keyBarPad = 6.0;

double keyBarHeight(int rows) => rows * keyBarKeyHeight + (rows - 1) * keyBarGap + 2 * keyBarPad;

/// macOS key codes of the letters, for the ⌃-letter keys and ⌘T.
const macLetterCodes = <String, int>{'a':0,'s':1,'d':2,'f':3,'h':4,'g':5,'z':6,'x':7,'c':8,'v':9,'b':11,'q':12,'w':13,'e':14,'r':15,'y':16,'t':17,'o':31,'u':32,'i':34,'p':35,'l':37,'j':38,'k':40,'n':45,'m':46};

/// The keys by id, their [BarKey.spoken] in the app's current language ([currentLanguage]); one map per language.
Map<String, BarKey> get barKeys {
  final l = currentLanguage;
  return _barKeys[l] ??= _barKeysIn(lookupEmbedL10n(l.locale), lookupCommonL10n(l.locale));
}

final _barKeys = <AppLanguage, Map<String, BarKey>>{};

Map<String, BarKey> _barKeysIn(EmbedL10n w, CommonL10n c) => Map.unmodifiable(<String, BarKey>{
  'esc': (id: 'esc', label: 'Esc', spoken: 'Esc', kind: BarKind.send, wire: 'Esc', code: 53, mods: 0, bit: null, repeats: false),
  'stab': (id: 'stab', label: '⇧Tab', spoken: 'Shift Tab', kind: BarKind.send, wire: 'Shift-Tab', code: 48, mods: latchShift, bit: null, repeats: false),
  'tab': (id: 'tab', label: 'Tab', spoken: 'Tab', kind: BarKind.send, wire: 'Tab', code: 48, mods: 0, bit: null, repeats: false),
  'cc': (id: 'cc', label: '⌃C', spoken: 'Control C', kind: BarKind.send, wire: 'Ctrl-C', code: 8, mods: latchCtrl, bit: null, repeats: false),
  'cr': (id: 'cr', label: '⌃R', spoken: 'Control R', kind: BarKind.send, wire: 'Ctrl-R', code: 15, mods: latchCtrl, bit: null, repeats: false),
  'co': (id: 'co', label: '⌃O', spoken: 'Control O', kind: BarKind.send, wire: 'Ctrl-O', code: 31, mods: latchCtrl, bit: null, repeats: false),
  'ct': (id: 'ct', label: '⌃T', spoken: 'Control T', kind: BarKind.send, wire: 'Ctrl-T', code: 17, mods: latchCtrl, bit: null, repeats: false),
  'cb': (id: 'cb', label: '⌃B', spoken: 'Control B', kind: BarKind.send, wire: 'Ctrl-B', code: 11, mods: latchCtrl, bit: null, repeats: false),
  'cl': (id: 'cl', label: '⌃L', spoken: 'Control L', kind: BarKind.send, wire: 'Ctrl-L', code: 37, mods: latchCtrl, bit: null, repeats: false),
  'left': (id: 'left', label: '←', spoken: w.keyBarKeysLeft, kind: BarKind.send, wire: 'Left', code: 123, mods: 0, bit: null, repeats: true),
  'up': (id: 'up', label: '↑', spoken: w.keyBarKeysUp, kind: BarKind.send, wire: 'Up', code: 126, mods: 0, bit: null, repeats: true),
  'down': (id: 'down', label: '↓', spoken: w.keyBarKeysDown, kind: BarKind.send, wire: 'Down', code: 125, mods: 0, bit: null, repeats: true),
  'right': (id: 'right', label: '→', spoken: w.keyBarKeysRight, kind: BarKind.send, wire: 'Right', code: 124, mods: 0, bit: null, repeats: true),
  'enter': (id: 'enter', label: '⏎', spoken: w.keyBarKeysReturn, kind: BarKind.send, wire: 'Enter', code: 36, mods: 0, bit: null, repeats: false),
  'pgup': (id: 'pgup', label: 'PgUp', spoken: 'Page Up', kind: BarKind.send, wire: 'PageUp', code: 116, mods: 0, bit: null, repeats: false),
  'pgdn': (id: 'pgdn', label: 'PgDn', spoken: 'Page Down', kind: BarKind.send, wire: 'PageDown', code: 121, mods: 0, bit: null, repeats: false),
  'bksp': (id: 'bksp', label: '⌫', spoken: w.keyBarKeysDelete, kind: BarKind.send, wire: 'Backspace', code: 51, mods: 0, bit: null, repeats: true),
  'ctrl': (id: 'ctrl', label: 'Ctrl', spoken: 'Control', kind: BarKind.mod, wire: null, code: null, mods: 0, bit: latchCtrl, repeats: false),
  'opt': (id: 'opt', label: '⌥', spoken: 'Option', kind: BarKind.mod, wire: null, code: null, mods: 0, bit: latchOpt, repeats: false),
  'cmd': (id: 'cmd', label: '⌘', spoken: 'Command', kind: BarKind.mod, wire: null, code: null, mods: 0, bit: latchCmd, repeats: false),
  'copy': (id: 'copy', label: '⌘C', spoken: c.copy, kind: BarKind.copy, wire: null, code: null, mods: 0, bit: null, repeats: false),
  'paste': (id: 'paste', label: '⌘V', spoken: w.keyBarKeysPaste, kind: BarKind.paste, wire: null, code: null, mods: 0, bit: null, repeats: false),
  'cmdt': (id: 'cmdt', label: '⌘T', spoken: 'Command T', kind: BarKind.cmdT, wire: null, code: null, mods: 0, bit: null, repeats: false),
  'more': (id: 'more', label: '⋯', spoken: w.keyBarKeysMore, kind: BarKind.more, wire: null, code: null, mods: 0, bit: null, repeats: false),
});

/// The rows of the bar, each a list of cell ids, from [layout] cleaned.
/// The default layout is the grouping of the key-bar-keys research (2026-11-25, bar-cmd 2026-11-27): first row Tab
/// ⇧Tab Esc ⌃C ⌫ ⏎ ↑, then ⋯; [more] adds the second row, whose ← ↓ → stand under ↑ ⋯ as on a keyboard. ⋯ is added
/// at the end of row 1 only when row 2 holds keys. No ⌄: the 快捷区 folds from its toggle beside 语音 and 输入 only.
List<List<String>> keyBarRows({required KeyLayout layout, required bool more}) {
  final rows = layout.cleaned().rows;
  if (rows[1].isEmpty) return [rows[0]];
  final first = [...rows[0], 'more'];
  return more ? [first, rows[1]] : [first];
}

/// The bar's column grid: the arrow block's keys are each one column of [keyBarColumns] wide, so ↓ stands under ↑
/// and → under ⋯ whichever row is longer; the keys before them share what is left.
const keyBarColumns = 10;

const _arrowBlock = {'up', 'more', 'left', 'down', 'right'};

/// How many keys at the end of [ids] belong to the arrow block (one column wide each).
int keyBarTail(List<String> ids) {
  var n = 0;
  while (n < ids.length && _arrowBlock.contains(ids[ids.length - 1 - n])) {
    n++;
  }
  return n;
}

const _usDigits = '1234567890';
const _usDigitCodes = [18, 19, 20, 21, 23, 22, 26, 28, 25, 29];
const _usShiftedDigits = '!@#\$%^&*()';
// Unshifted punctuation and its shifted twin share a code.
const _usPunct = <String, (int, String)>{
  '-': (27, '_'), '=': (24, '+'), '[': (33, '{'), ']': (30, '}'), '\\': (42, '|'),
  ';': (41, ':'), "'": (39, '"'), ',': (43, '<'), '.': (47, '>'), '/': (44, '?'), '`': (50, '~'),
};

/// The macOS key code and shift state that type [ch] on a US layout; null for anything else.
({int code, bool shift})? usKeyOf(String ch) {
  if (ch.length != 1) return null;
  if (ch == ' ') return (code: 49, shift: false);
  final lower = macLetterCodes[ch];
  if (lower != null) return (code: lower, shift: false);
  final upper = macLetterCodes[ch.toLowerCase()];
  if (upper != null && ch.toLowerCase() != ch && ch.toUpperCase() == ch) return (code: upper, shift: true);
  var i = _usDigits.indexOf(ch);
  if (i >= 0) return (code: _usDigitCodes[i], shift: false);
  i = _usShiftedDigits.indexOf(ch);
  if (i >= 0) return (code: _usDigitCodes[i], shift: true);
  for (final e in _usPunct.entries) {
    if (e.key == ch) return (code: e.value.$1, shift: false);
    if (e.value.$2 == ch) return (code: e.value.$1, shift: true);
  }
  return null;
}
