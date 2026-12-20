// The clipboard between this device and one remote machine (SF-261212-04). rApp changes a clipboard only for what a
// person does: a copy made there comes here while its window is in use, and this device's text goes there when the
// person pastes there and this device holds the later copy. Whoever copied last is what a paste gives.
// The same rules: Sources/RappSession/ClipSync.swift, rust/client-core/src/clip_sync.rs.
import 'dart:convert';

import '../l10n/embed/embed_words.dart';

/// The most text carried either way, in UTF-8 bytes (the host sends no more).
const clipTextLimit = 1 << 20;

/// Modifier bits as the wire carries them (macOS flags).
const clipShift = 1 << 17, clipControl = 1 << 18, clipOption = 1 << 19, clipCommand = 1 << 20;
const _mods = clipShift | clipControl | clipOption | clipCommand;

/// Mac key codes.
const _keyX = 7, _keyC = 8, _keyV = 9, _keyInsert = 114;

/// How the remote machine reads the wire's keys.
enum ClipKeys {
  /// A Mac: ⌘ is the shortcut key.
  mac,

  /// Linux: ⌘ arrives as its Ctrl (⌃ as Super); ⇧Insert pastes too.
  linux,

  /// Windows: ⌘ and ⌃ both arrive as its Ctrl; ⇧Insert pastes too.
  windows,
}

/// ⌘ (or ⌃ on Windows) and no ⌥: the remote's Ctrl, not AltGr.
bool _primary(int mods, ClipKeys keys) =>
    mods & clipOption == 0 &&
    (keys == ClipKeys.windows ? mods & (clipCommand | clipControl) != 0 : mods & (clipCommand | clipControl) == clipCommand);

/// A copy there: ⌘C / ⌘X, with or without ⇧ (a Linux terminal's copy); ⌃ as well on Windows.
bool isCopyChord(int code, int mods, ClipKeys keys) => (code == _keyC || code == _keyX) && _primary(mods, keys);

/// Any paste there: ⌘V with or without ⇧ (a terminal's paste, paste and match style), ⌃V on Windows, ⇧Insert outside
/// a Mac. On a Mac ⌥⇧⌘V is paste and match style too.
bool isPasteChord(int code, int mods, ClipKeys keys) {
  if (code == _keyInsert) return keys != ClipKeys.mac && mods & _mods == clipShift;
  if (code != _keyV) return false;
  if (keys == ClipKeys.mac) return mods & (clipCommand | clipControl) == clipCommand;
  return _primary(mods, keys);
}

/// The paste an older host does itself with `paste` (write, its own ⌘V or Ctrl+V, then the old clipboard back).
bool isPlainPaste(int code, int mods, ClipKeys keys) =>
    code == _keyV &&
    (mods & _mods == clipCommand || (keys == ClipKeys.windows && mods & _mods == clipControl));

/// What to do here about a change of the remote's clipboard.
enum RemoteCopyStep {
  /// Not the person's copy: nothing here changes.
  ignore,

  /// The person's copy: put its text on this clipboard.
  write,

  /// The person's copy, but nothing to write (an image, files, a password not sent): this clipboard stays.
  keep,

  /// The person's copy, text over [clipTextLimit]: this clipboard stays; say so.
  tooLong,
}

/// What a paste there needs.
sealed class PastePlan {
  const PastePlan();
}

/// The paste key as it is: the remote already holds the last copy.
class PasteKey extends PastePlan {
  const PasteKey();
  @override
  bool operator ==(Object other) => other is PasteKey;
  @override
  int get hashCode => 1;
  @override
  String toString() => 'PasteKey';
}

/// Put [text] on the remote's clipboard, then the paste key.
class PastePush extends PastePlan {
  const PastePush(this.text);
  final String text;
  @override
  bool operator ==(Object other) => other is PastePush && other.text == text;
  @override
  int get hashCode => text.hashCode;
  @override
  String toString() => 'PastePush(${text.length})';
}

/// Read this device's clipboard, then ask [ClipSync.withLocal].
class PasteRead extends PastePlan {
  const PasteRead();
  @override
  bool operator ==(Object other) => other is PasteRead;
  @override
  int get hashCode => 2;
  @override
  String toString() => 'PasteRead';
}

/// No paste: [why], for the person.
class PasteRefuse extends PastePlan {
  const PasteRefuse(this.why);
  final String why;
  @override
  bool operator ==(Object other) => other is PasteRefuse && other.why == why;
  @override
  int get hashCode => why.hashCode;
  @override
  String toString() => 'PasteRefuse($why)';
}

String get pasteSecretWhy => embedNow.clipSyncPasteSecret;
String get pasteTooLongWhy => embedNow.clipSyncPasteTooLong;
String get pasteNotTextWhy => embedNow.clipSyncPasteNotText;
String get copyTooLongWhy => embedNow.clipSyncCopyTooLong;

/// The host's word on a failed paste, for a person (`pasteErrorMessage` in Swift).
String pasteFailedWhy(String error) => embedNow.clipSyncPasteFailed(switch (error) {
      'target not frontmost' => embedNow.clipSyncTargetNotFrontmost,
      'screen locked' => embedNow.clipSyncScreenLocked,
      'not uploaded' => embedNow.clipSyncNotUploaded,
      'not supported' => embedNow.clipSyncNotSupported,
      _ => error,
    });

/// What the remote's clipboard holds that a person put there: the last copy made there, or this device's text
/// pasted there. [stamp]: this device's clipboard stamp right after; while it is the same, nothing was copied here
/// since. [waiting]: the copy is still being written here, so its stamp is not known yet. [stale]: a program
/// changed the remote's clipboard since.
class _Held {
  _Held(this.text, {this.stamp, this.waiting = false});
  final String? text;
  Object? stamp;
  bool waiting;
  bool stale = false;
}

/// One remote machine's side of the clipboard, seen from this device. Stamps (`SessionHost.clipboardStamp`) change
/// whenever this device's clipboard does: a change number, or what it holds in short; null when unknown, which counts
/// as changed. Time only settles what happens around switching windows.
class ClipSync {
  ClipSync({int Function()? nowMs}) : _now = nowMs ?? _clock;

  static final _watch = Stopwatch()..start();
  static int _clock() => _watch.elapsedMilliseconds;

  /// A change that arrives this soon after the window became active happened before it.
  static const settleMs = 500;

  /// After a copy key there, a paste this soon is that copy's, even before the remote's change arrives.
  static const answerMs = 1500;

  /// Copy, then leave at once: the remote's change may arrive this late.
  static const lateMs = 1000;

  final int Function() _now;
  int? _activeAt, _leftAt, _copyAt;
  _Held? _held;
  int _ticket = 0;

  /// The window of this machine is the one in use (in front, and this app in front).
  bool get active => _activeAt != null;

  void setActive(bool on) {
    if (on == active) return;
    if (on) {
      _activeAt = _now();
    } else {
      _activeAt = null;
      _leftAt = _now();
    }
  }

  /// A copy key went there.
  void copyKey() => _copyAt = _now();

  /// The remote's clipboard changed: [text] when it is text ([truncated]: the host cut it), null for anything else.
  /// With [RemoteCopyStep.write] and [RemoteCopyStep.keep], [settled] must follow with the ticket.
  ({RemoteCopyStep step, int ticket}) remoteCopy({String? text, bool truncated = false}) {
    final now = _now(), since = _activeAt, left = _leftAt, copy = _copyAt;
    final person = since != null
        ? now - since >= settleMs || (copy != null && copy >= since)
        : left != null && copy != null && copy <= left && left - copy <= lateMs && now - left <= lateMs;
    _copyAt = null;
    if (!person) {
      _held?.stale = true;
      return (step: RemoteCopyStep.ignore, ticket: _ticket);
    }
    final fits = text != null && text.isNotEmpty && !truncated && utf8.encode(text).length <= clipTextLimit;
    _held = _Held(fits ? text : null, waiting: true);
    final step = fits
        ? RemoteCopyStep.write
        : text != null && text.isNotEmpty
            ? RemoteCopyStep.tooLong
            : RemoteCopyStep.keep;
    return (step: step, ticket: ++_ticket);
  }

  /// This device's clipboard stamp once the copy of [ticket] was dealt with (written here, or left alone).
  void settled(int ticket, Object? stamp) {
    final h = _held;
    if (ticket != _ticket || h == null || !h.waiting) return;
    h.stamp = stamp;
    h.waiting = false;
  }

  /// A paste key there. [stamp]: this device's clipboard stamp now.
  PastePlan plan(Object? stamp) {
    final now = _now(), copy = _copyAt, since = _activeAt;
    // Copied there a moment ago and pasting there now: the remote's change is still on its way.
    if (copy != null && since != null && copy >= since && now - copy < answerMs) return const PasteKey();
    final h = _held;
    if (h != null && !h.waiting && stamp != null && h.stamp == stamp) {
      if (!h.stale) return const PasteKey();
      // A program replaced it there since; the person's text is put back.
      final text = h.text;
      return text != null ? PastePush(text) : const PasteKey();
    }
    return const PasteRead();
  }

  /// After [PasteRead]: this device's clipboard holds [text] (null without any), [other] content that is not text, and
  /// is [concealed] (a password manager's).
  PastePlan withLocal({String? text, bool other = false, bool concealed = false}) {
    if (concealed) return PasteRefuse(pasteSecretWhy);
    if (text != null && text.isNotEmpty) {
      if (utf8.encode(text).length > clipTextLimit) return PasteRefuse(pasteTooLongWhy);
      final h = _held;
      if (h != null && !h.waiting && !h.stale && h.text == text) return const PasteKey();
      return PastePush(text);
    }
    if (other) return PasteRefuse(pasteNotTextWhy);
    return const PasteKey();
  }

  /// [text] was put on the remote's clipboard and stays there; this device's stamp was [stamp].
  void pushed(String text, Object? stamp) {
    _held = _Held(text, stamp: stamp);
    _copyAt = null;
  }
}
