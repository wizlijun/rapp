// The clipboard between this device and a remote session (SF-261212-04): rApp changes a clipboard only for something
// a person did. A copy made in the remote comes here only while its window is being used; this device's text goes
// there only when the person presses paste in it. Sources/RappSession/ClipboardGate.swift is the same rules.
import 'dart:convert';

const _copyKey = 8, _cutKey = 7, _pasteKey = 9; // Mac key codes C, X, V
const _command = 1 << 20, _control = 1 << 18, _modifiers = 1 << 17 | _control | 1 << 19 | _command;

/// A change that arrives this soon after activation was made before it (queued), unless a copy key was pressed since.
const _settle = Duration(milliseconds: 500);

/// How long the answer to a copy key is waited for: a paste meanwhile is the remote's own.
const _answer = Duration(milliseconds: 1500);

/// Copy, then leave at once: the answer may arrive this long after leaving.
const _late = Duration(seconds: 1);

/// Input on a window whose focus is not reported (a detached one) counts as "in use" this long.
const _touch = Duration(seconds: 3);

/// The most text either way (the host announces no more).
const clipboardTextLimit = 1 << 20;

const clipTooLongText = '复制的内容太长（超过 1 MB），没有拿过来';
const pasteTooLongText = '这段太长（超过 1 MB），没有粘过去';
const pasteSecretText = '这是密码类内容，没有粘过去';

/// ⌘V / Ctrl+V as the wire carries it: command and nothing else. [ctrlToo]: the machine takes ⌃ as ⌘ (Windows), so
/// ⌃ alone counts too.
bool isPasteKey(int code, int modifiers, {bool ctrlToo = false}) =>
    code == _pasteKey && (modifiers & _modifiers == _command || ctrlToo && modifiers & _modifiers == _control);

enum ClipAction { write, tooLong, none }

/// ⌘C / ⌘X as the wire carries them; ⌃ as well with [ctrlToo].
bool isCopyKey(int code, int modifiers, {bool ctrlToo = false}) =>
    (code == _copyKey || code == _cutKey) && modifiers & (ctrlToo ? _command | _control : _command) != 0;

/// [key]: send the paste key alone. [push]: put this device's text there, then paste. The others send nothing.
enum PasteStep { key, push, secret, tooLong }

/// The copy made in the remote, the last one the person made there. [text]: null when it is not plain text (an image,
/// a password that was not sent). [mark]: this device's clipboard change mark once that copy had been dealt with: while
/// it is the same, the remote's copy is the later one. [gone]: a program changed the remote's clipboard since.
class _Remote {
  _Remote(this.text);
  final String? text;
  Object? mark;
  bool gone = false;
}

/// Who copied last is told by change marks (`SessionHost.clipboardMark`), never by time or by leaving the window.
class ClipboardGate {
  ClipboardGate({DateTime Function()? now}) : _now = now ?? DateTime.now;

  final DateTime Function() _now;
  DateTime? _activeAt, _leftAt, _copyAt, _touchedAt;
  Object? _copyMark, _synced;
  _Remote? _remote;

  bool get active => _activeAt != null;

  /// The machine takes ⌃ as ⌘ (Windows): ⌃C, ⌃X and ⌃V count like the ⌘ ones.
  bool ctrlToo = false;

  void activate() {
    if (active) return;
    _activeAt = _now();
    _copyAt = null;
  }

  void deactivate() {
    if (!active) return;
    _leftAt = _now();
    _activeAt = null;
  }

  void touched() => _touchedAt = _now();

  /// A key sent to the remote.
  void key(int code, int modifiers) {
    if (isCopyKey(code, modifiers, ctrlToo: ctrlToo)) {
      _copyAt = _now();
      _copyMark = null;
    }
  }

  /// This device's clipboard mark when that copy key went.
  void keyMark(Object? mark) => _copyMark = mark;

  /// The remote clipboard changed. [text]: null when it is not plain text. On the person's copy, [mark] must follow.
  ClipAction clip(String? text, {bool truncated = false}) {
    final now = _now(), copy = _copyAt, since = _activeAt, left = _leftAt, touched = _touchedAt;
    final human = since != null
        ? (copy != null && !copy.isBefore(since)) || now.difference(since) >= _settle
        : (touched != null && now.difference(touched) <= _touch) ||
            (copy != null && left != null && !copy.isAfter(left) && left.difference(copy) <= _late &&
                now.difference(left) <= _late);
    _copyAt = null;
    _synced = null;
    if (!human) {
      _remote?.gone = true;
      return ClipAction.none;
    }
    _remote = _Remote(truncated ? null : text);
    if (truncated) return ClipAction.tooLong;
    return text == null ? ClipAction.none : ClipAction.write;
  }

  /// The remote's copy just recorded, still without its mark; null when the last change was not the person's.
  Object? get unmarked => _remote != null && !_remote!.gone && _remote!.mark == null ? _remote : null;

  /// This device's clipboard mark after the remote's copy ([of], when another may have come since) was dealt with:
  /// written here, or not.
  void mark(Object? mark, {Object? of}) {
    if (of == null || identical(of, _remote)) _remote?.mark = mark;
  }

  bool _unchanged(Object? mark) => mark != null && mark == _remote?.mark;

  /// Whether a paste needs this device's clipboard at all: not while the remote's own copy is the last one. Asked
  /// first, so a phone shows its "允许粘贴" only when the content is wanted.
  bool readsLocal([Object? mark]) {
    final copy = _copyAt;
    if (copy != null && _now().difference(copy) < _answer && (_copyMark == null || mark == _copyMark)) return false;
    if (!_unchanged(mark)) return true;
    // Nothing copied here since. A text that the remote no longer holds is put back from here.
    return _remote!.gone && _remote!.text != null;
  }

  /// [text]: this device's clipboard as plain text, null when it holds something else or nothing. [mark]: its change
  /// mark now.
  PasteStep paste(String? text, {bool concealed = false, Object? mark}) {
    if (_unchanged(mark) && !(_remote!.gone && _remote!.text != null)) return PasteStep.key;
    if (concealed) return PasteStep.secret;
    if (text == null || text.isEmpty || (_remote?.gone == false && text == _remote?.text)) return PasteStep.key;
    if (utf8.encode(text).length > clipboardTextLimit) return PasteStep.tooLong;
    return PasteStep.push;
  }

  /// A right click in the remote may paste from its menu: whether to look at this device's clipboard for it. Not again
  /// for what was already given, and not while the remote's own copy is the last one.
  bool wantsSync(Object? mark) => !(mark != null && mark == _synced) && readsLocal(mark);

  /// This device's text (at [mark]) was written to the remote's clipboard.
  void synced(Object? mark) => _synced = mark;
}
