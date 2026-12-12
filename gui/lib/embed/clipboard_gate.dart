// The clipboard between this device and a remote session (SF-261212-04): rApp changes a clipboard only for something
// a person did. A copy made in the remote comes here only while its window is being used; this device's text goes
// there only when the person presses paste in it. Sources/RappSession/ClipboardGate.swift is the same rules.
import 'dart:convert';

const _copyKey = 8, _cutKey = 7, _pasteKey = 9; // Mac key codes C, X, V
const _command = 1 << 20, _modifiers = 1 << 17 | 1 << 18 | 1 << 19 | _command;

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

/// ⌘V / Ctrl+V as the wire carries it: command and nothing else.
bool isPasteKey(int code, int modifiers) => code == _pasteKey && modifiers & _modifiers == _command;

enum ClipAction { write, tooLong, none }

/// [key]: send the paste key alone. [push]: put this device's text there, then paste. The others send nothing.
enum PasteStep { key, push, secret, tooLong }

class ClipboardGate {
  ClipboardGate({DateTime Function()? now}) : _now = now ?? DateTime.now;

  final DateTime Function() _now;
  DateTime? _activeAt, _leftAt, _copyAt, _touchedAt;

  /// The copy made in the remote during this use of its window: its text, or null for anything else.
  ({String? text})? _remote;

  bool get active => _activeAt != null;

  void activate() {
    if (active) return;
    _activeAt = _now();
    _copyAt = null;
    _remote = null;
  }

  void deactivate() {
    if (!active) return;
    _leftAt = _now();
    _activeAt = null;
    _remote = null;
  }

  void touched() => _touchedAt = _now();

  /// rApp put something on this device's clipboard at the person's request (a history entry).
  void localWrote() => _remote = null;

  /// A key sent to the remote.
  void key(int code, int modifiers) {
    if ((code == _copyKey || code == _cutKey) && modifiers & _command != 0) _copyAt = _now();
  }

  /// The remote clipboard changed. [text]: null when it is not plain text.
  ClipAction clip(String? text, {bool truncated = false}) {
    final now = _now(), copy = _copyAt, since = _activeAt, left = _leftAt, touched = _touchedAt;
    final human = since != null
        ? (copy != null && !copy.isBefore(since)) || now.difference(since) >= _settle
        : (touched != null && now.difference(touched) <= _touch) ||
            (copy != null && left != null && !copy.isAfter(left) && left.difference(copy) <= _late &&
                now.difference(left) <= _late);
    _copyAt = null;
    if (!human) {
      _remote = null;
      return ClipAction.none;
    }
    _remote = (text: truncated ? null : text);
    if (truncated) return ClipAction.tooLong;
    return text == null ? ClipAction.none : ClipAction.write;
  }

  /// Whether a paste needs this device's clipboard at all: not while the remote's own copy is the last one. Asked
  /// first, so a phone shows its "允许粘贴" only when the content is wanted.
  bool readsLocal() {
    final copy = _copyAt;
    if (copy != null && _now().difference(copy) < _answer) return false;
    return _remote == null || _remote!.text != null;
  }

  /// [text]: this device's clipboard as plain text, null when it holds something else or nothing.
  PasteStep paste(String? text, {bool concealed = false}) {
    if (concealed) return PasteStep.secret;
    if (text == null || text.isEmpty || text == _remote?.text) return PasteStep.key;
    if (utf8.encode(text).length > clipboardTextLimit) return PasteStep.tooLong;
    return PasteStep.push;
  }
}
