// The composer's draft for one session (R18): the text with its blocks in it (each a mark where it was
// pasted, [blockMarks]), open or not, and the status line. The runner holds what the blocks stand for and
// does the sending.
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart' show TextSelection;

import '../l10n/embed/embed_words.dart';
import 'composer_editor.dart';
import 'inline_bar.dart';
import 'session_port.dart';
import 'voice_fix.dart';

sealed class Submit {}

/// Sending, or an empty Enter within 1 s of a send (W15).
class SubmitNothing extends Submit {}

/// Empty: a Return for A.
class SubmitReturn extends Submit {}

class SubmitPieces extends Submit {
  SubmitPieces(this.pieces);
  final List<Map<String, Object>> pieces;
}

/// What the voice-input tidy (`dictation` on the LLM gateway) made of a voice text: [original] as heard,
/// [result] as sent or put in the panel.
class VoiceAi {
  const VoiceAi({required this.app, required this.original, required this.result});
  final String app;
  final String original;
  final String result;

  Map<String, Object> toJson() => {'app': app, 'original': original, 'result': result};

  @override
  bool operator ==(Object other) =>
      other is VoiceAi && other.app == app && other.original == original && other.result == result;

  @override
  int get hashCode => Object.hash(app, original, result);
}

/// A send that came from voice input; [ai] when the text is the tidy's, [heard] when the hold said what the
/// recognizer heard (and what the device fix made of it).
class VoiceOrigin {
  const VoiceOrigin({this.ai, this.heard});
  final VoiceAi? ai;
  final VoiceHeard? heard;
}

/// One send: what was taken out of the editor, in the editor's order: text runs ([String], never empty)
/// and blocks ([BlockChip]). Each part is one piece.
class Outgoing {
  Outgoing(List<Object> parts, {this.draftless = false, this.voice, this.phrase = false, this.command = false})
      : parts = List.unmodifiable(parts) {
    assert(parts.every((p) => p is BlockChip || (p is String && p.isNotEmpty)));
  }
  final List<Object> parts;

  /// Not taken from the draft (a voice send): the draft's privacy and recall state are not its own.
  final bool draftless;

  /// From voice input (and the tidy, when [VoiceOrigin.ai] is set); null for typed text.
  final VoiceOrigin? voice;

  /// A 常用语 tap: Return follows whatever the app's 发送后 says, and ↑ does not bring it back.
  final bool phrase;

  /// A 常用语条 command (`/clear`): sent like a [phrase], and never recorded or remembered for ↑.
  final bool command;

  /// The blocks among [parts], in order.
  List<BlockChip> get blocks => [for (final p in parts) if (p is BlockChip) p];

  /// It carries attachments of a text terminal.
  bool get attaches => blocks.any((b) => b.path != null);

  /// The text runs joined (a record's text, a row's first line).
  String get text => parts.whereType<String>().join();

  /// When it was handed off (set by `submit` and `retry`).
  DateTime? at;

  /// Leading pieces that went.
  int sent = 0;

  /// Null while in flight.
  String? failure;

  List<Map<String, Object>> pieces() => [
        for (final p in parts) p is BlockChip ? {'block': p.n} : {'text': p as String},
      ];

  /// [pieces] minus the first [sent].
  List<Map<String, Object>> remaining() => pieces().skip(sent).toList();
}

/// macOS virtual key code of Return, what the after-send step presses.
const returnKeyCode = 36;

/// macOS virtual key code of Esc.
const escKeyCode = 53;

/// On the hint line while attachments are being got or copied.
String get attachComing => embedNow.composerModelAttachComing;

/// Why a send that waited for attachments did not go, when nobody says more.
String get attachNone => embedNow.composerModelAttachNone;
String get waitCutOff => embedNow.composerModelWaitCutOff;

class ComposerModel extends ChangeNotifier {
  /// [onDrop]: a block left the composer (removed, or sent); the runner forgets what it held.
  /// [onAllSent]: a send round put every piece into A (not partial, failed or cancelled).
  ComposerModel({this.onDrop, this.onAllSent, DateTime Function()? clock}) : _clock = clock ?? DateTime.now;

  final void Function(int n)? onDrop;
  final VoidCallback? onAllSent;
  final DateTime Function() _clock;

  /// Called when [draft] becomes a different text; with [draftText] (no block marks: the blocks do
  /// not outlive the session).
  ValueChanged<String>? onDraftChanged;

  /// Called when a send hands [o] off (`submit`, and `retry` with the same one), while [draft]
  /// still holds its text.
  void Function(Outgoing o)? onSubmitted;

  /// A send that carried [pendingAi] (the AI's text, maybe edited): the AI record and the text sent.
  void Function(VoiceAi ai, String text)? onAiSent;

  /// A send that carried [pendingHeard] and no [pendingAi]: what was heard and fixed, and the text sent.
  void Function(VoiceHeard heard, String text)? onHeardSent;

  /// Called once per send round after `done` updated `o.sent`; [all]: everything went by now.
  void Function(Outgoing o, {required bool all})? onFinished;

  /// What ↑ brings back, newest first (R2); set by the app. Null or empty: ↑ is not taken.
  List<String> Function()? recall;

  /// ↑/↓ moved (R2): [shown] is the record put in as it was (null back on the text being written),
  /// [live] the text being written, without block marks. A record left untouched is no draft of its own.
  void Function(String? shown, String live)? onRecalled;

  /// The editor's text and caret when the panel was unmounted while open (a shell switch, F9). The next editor
  /// takes it once, and only if its text is still the same text; collapsing does not leave one.
  ({String text, TextSelection sel})? caret;

  /// The text while no editor is attached; the last copy otherwise. A held block is in it as its mark.
  String get draft => _draft;
  String _draft = '';

  /// The draft holds words that were said and have not gone (voice-keep): set by [keep] / [keepNow] with `said`,
  /// cleared when the draft empties. The input record keeps them however old they get, and brings the panel back
  /// open with them.
  bool said = false;
  int _draftEpoch = 0;
  set draft(String v) {
    _draftEpoch++;
    _came.clear();
    if (v.isEmpty) {
      _clearPending();
      said = false;
    }
    if (_draft == v) return;
    _undoTo = null;
    _draft = v;
    onDraftChanged?.call(_plain(v));
  }

  /// The tidy's text was put in the draft (the edit pick, or a voice send that could not go): the next panel
  /// send is marked AI with this. Goes when the draft empties, when ↑/↓ brings in another text, and on a send.
  VoiceAi? get pendingAi => _pendingAi;
  VoiceAi? _pendingAi;
  set pendingAi(VoiceAi? v) {
    _pendingAi = v;
    if (v != null) pendingHeard = null; // the AI's text took the draft: the AI mark is the one that goes
  }

  /// A voice hold's words put in the draft without the AI (the edit pick, or a voice send that could not go):
  /// what the recognizer heard and what the device fix made of it. Goes when [pendingAi] does, and when it is set.
  VoiceHeard? pendingHeard;

  void _clearPending() {
    _pendingAi = null;
    pendingHeard = null;
  }

  /// What one undo in the next editor gives back ([keep] with `undo` while no editor was there): the next
  /// [_start] puts it in first and the draft over it in one undoable step. Goes when the draft changes.
  String? _undoTo;

  /// [draft] without the marks of the blocks held: what a record keeps.
  String get draftText => _plain(_draft);

  ComposerEditor? _editor;
  Future<void>? _detaching;
  Future<void>? _attached;
  Timer? _idleTimer;

  /// Set by the panel from the editor's onFocus.
  bool editorFocused = false;

  /// The editor went away while it had the caret ([detach]): no onFocus(false) comes for that.
  void Function()? onBlur;

  /// The blocks the draft holds, in the order they came; each stands in the text as its mark. One deleted
  /// from the text (Backspace) stays held while an undo can bring it back: until the next send, detach
  /// or [setDraft], which drop it in the runner.
  final List<BlockChip> blocks = [];

  /// Block number → its mark (a unit of [blockMarks]), for each of [blocks].
  final Map<int, int> _marks = {};
  bool _inlineDetachedDraft = false;

  /// The blocks that came since the last copy of the text was asked for: [_draft] need not have their marks yet.
  final Set<int> _came = {};

  /// [text], a copy of the editor's, into [draft]. [asked]: [_came] when it was asked for; what came after that is not in it.
  void _copied(String text, Set<int> asked) {
    final later = _came.difference(asked);
    draft = text;
    _came.addAll(later);
  }

  /// The attachments of a text terminal in the text now, in its order: what the row above the box shows. One that just came
  /// is last until the next copy of the text ([_look]); one just deleted or brought back counts with that. Those of a failed
  /// or sending row, or of the text ↑ stepped away from, are not in it. Empty in an app session.
  List<BlockChip> get attachments {
    final there = _attachmentsIn(_draft);
    return [...there, for (final b in blocks) if (b.path != null && _came.contains(b.n) && !there.contains(b)) b];
  }

  bool get holdsAttachments => attachments.isNotEmpty;

  List<BlockChip> _attachmentsIn(String text) {
    final held = {for (final b in blocks) if (b.path != null) _marks[b.n]!: b};
    return held.isEmpty ? const [] : [for (final u in text.codeUnits) ?held.remove(u)];
  }

  /// Tells the listeners when [attachments] are no longer [before]: a copy of the text alone tells nobody.
  void _rowAfter(List<BlockChip> before) {
    if (!_disposed && !listEquals(before, attachments)) notifyListeners();
  }

  List<BlockChip> get nativeBlocks => [for (final b in blocks)
    BlockChip(b.n, b.label, mark: _marks[b.n], kind: b.kind, bytes: b.bytes, text: b.text, name: b.name, path: b.path)];

  /// Holds [b] and gives its mark; null (and [b] dropped) when every mark is in use. [beside] is text
  /// going in with it.
  int? _hold(BlockChip b, [String beside = '']) {
    final had = _marks[b.n];
    if (had != null) return had;
    // Nor one the text has as a plain character (a pasted icon glyph): it would turn into this chip.
    final used = {..._marks.values, ..._draft.codeUnits, ...beside.codeUnits};
    for (final u in blockMarks) {
      if (used.contains(u)) continue;
      blocks.add(b);
      _came.add(b.n);
      return _marks[b.n] = u;
    }
    onDrop?.call(b.n);
    _show(embedNow.composerModelTooManyBlocks(b.label), const Duration(seconds: 5));
    return null;
  }

  /// [s] without the marks of the blocks held.
  String plainText(String s) => _plain(s);

  String _plain(String s) {
    if (_marks.isEmpty) return s;
    final marks = _marks.values.toSet();
    return String.fromCharCodes(s.codeUnits.where((u) => !marks.contains(u)));
  }

  /// [text] cut at the marks of the blocks held: text runs and blocks, in order. A second mark of one
  /// block is left out (the runner sends a block once).
  List<Object> _parts(String text) {
    final byMark = {for (final b in blocks) _marks[b.n]!: b};
    final out = <Object>[];
    final seen = <int>{};
    void add(String t) {
      if (t.isEmpty) return;
      if (out.isNotEmpty && out.last is String) {
        out.last = (out.last as String) + t;
      } else {
        out.add(t);
      }
    }

    var start = 0;
    for (var i = 0; i < text.length; i++) {
      final b = byMark[text.codeUnitAt(i)];
      if (b == null) continue;
      add(text.substring(start, i));
      start = i + 1;
      if (seen.add(b.n)) out.add(b);
    }
    add(text.substring(start));
    return out;
  }

  /// Lets go of every held block; those not in [kept] leave the runner too.
  void _release({Set<int> kept = const {}}) {
    for (final b in blocks) {
      if (!kept.contains(b.n)) onDrop?.call(b.n);
    }
    blocks.clear();
    _marks.clear();
  }

  /// Lets go of the held blocks whose mark [text] no longer has (no undo can bring them back now); not of those that came
  /// after it was read.
  void _dropMissing(String text) {
    // The text ↑ stepped away from (and records edited on the way) comes back with its marks.
    final units = {...text.codeUnits, for (final t in _kept.values) ...t.codeUnits};
    final gone = [for (final b in blocks) if (!units.contains(_marks[b.n]) && !_came.contains(b.n)) b];
    for (final b in gone) {
      blocks.remove(b);
      _marks.remove(b.n);
      onDrop?.call(b.n);
    }
  }

  /// The editor learns the chips' labels before text with their marks comes in.
  void _showChips(ComposerEditor e) => e.chips({for (final b in blocks) _marks[b.n]!: b.label});

  bool _open = false;
  bool get open => _open;

  /// Opened this way, the text area is the writing panel (a bar that was up stays as it is).
  set open(bool v) {
    if (v && !_open) _bar = null;
    _setOpen(v, byLetter: false);
  }

  /// Opens the panel for a typed letter (type-to-compose); [openedByLetter] until it closes or sends.
  void openByLetter() {
    if (!_open) _bar = null;
    _setOpen(true, byLetter: true);
  }

  /// 就地写作条 (inline-ime spec): the text area shows as the one-line bar, at its anchor. Null: the writing panel.
  /// Kept once the bar has closed, so the dock knows the text area that went was the bar (it goes at once).
  InlineBar? get bar => _bar;
  InlineBar? _bar;

  /// The bar is up.
  bool get barShown => _open && _bar != null;

  /// The text area opens as the bar at [b]; already open (as the panel or a bar), it becomes this bar.
  void openBar(InlineBar b) {
    _bar = b;
    if (_open) {
      notifyListeners();
    } else {
      _setOpen(true, byLetter: false);
    }
  }

  /// ⌃⏎ on the bar: the same editor, text, caret and undo, as the writing panel.
  void expandBar() {
    if (!barShown) return;
    _bar = null;
    notifyListeners();
  }

  /// The bar's label changes (the input method's name came).
  void tagBar(String tag) {
    final b = _bar;
    if (b == null || b.tag == tag) return;
    _bar = b.copyWith(tag: tag);
    notifyListeners();
  }

  /// The editor has no text now (the draft without one).
  bool get empty => _editor?.isEmpty ?? _draft.isEmpty;

  /// Bumped on each change the editor reports: a recording that wrote into the bar is told from one that did not.
  int changes = 0;

  void _setOpen(bool v, {required bool byLetter}) {
    if (_open == v) return;
    _open = v;
    if (v) {
      // Opened (the button after 收键盘, or the code: a clip's 「插入」): the editor takes the keyboard back.
      _direct = false;
      _letterOpenAt = byLetter ? _clock() : null;
      _toCheck = null;
      _closeCopy = null; // open again before the fold ended: the editor is written in again
    } else {
      keepImeOnFocus = false;
      // Closed before any editor came: the letters stay, as text.
      if (_letters.isNotEmpty && _editor == null) {
        draft += _letters;
        _letters = '';
      }
      if (_letterOpenAt != null) {
        _toCheck = _letterOpenAt;
        _letterOpenAt = null;
      }
      // Collapse is a copy point: the editor stays while the text area folds away, so its text is read now
      // (the check waits for it); without an editor the draft already has it.
      final e = _editor;
      if (e != null) {
        _idleTimer?.cancel();
        // A read that throws (the native view already gone) gives null: the copy is dropped and the [detach]
        // at the fold's end reads again (or keeps the draft); the check waits for that read.
        final before = attachments;
        final copy = _closeCopy = _readInto(e).then<bool?>((mine) => mine, onError: (Object _) => null);
        copy.then((mine) {
          if (mine == null) {
            if (identical(_closeCopy, copy)) _closeCopy = null;
          } else if (!_disposed) {
            _rowAfter(before);
            _checkDeclined();
          }
        });
      } else {
        _checkDeclined();
      }
    }
    notifyListeners();
  }

  /// The copy made when the panel closed with its editor still there ([_setOpen]); the [detach] at the fold's
  /// end has nothing more to read. Null when its read failed.
  Future<bool?>? _closeCopy;

  /// [e]'s text into [draft], once [e] is attached, unless the draft was written since. True when it was.
  Future<bool> _readInto(ComposerEditor e) {
    final ready = _attached;
    final epoch = _draftEpoch, asked = {..._came};
    Future<bool> copy() async {
      final text = await e.read();
      // Assigning draft bumps the epoch, so decide before the write whether this read is still ours.
      final mine = _draftEpoch == epoch;
      if (mine) _copied(text, asked);
      return mine;
    }
    return ready == null ? copy() : ready.then((_) => copy());
  }

  /// When a letter opened the panel, while it is open and nothing has been sent from it.
  DateTime? _letterOpenAt;

  /// A letter-opened panel closed: when it opened, until [_checkDeclined] has looked at its text.
  DateTime? _toCheck;

  /// This open was a typed letter's, not the user's own (button, key, a clip's 「插入」).
  bool get openedByLetter => _letterOpenAt != null;

  /// A letter-opened panel was closed unused (see [_unused]): the user meant the app's own keys, so letters
  /// stop opening the panel until they open it themselves.
  VoidCallback? onDeclined;

  /// A close this soon after the letter (Esc right away) leaves any ASCII text unused.
  static const _declineWithin = Duration(seconds: 3);

  /// The most letters the panel can hold from the picture (typed before it took the caret): a later close
  /// with no more than these was not written in.
  static const _heldLetters = 3;

  /// Nothing sent (else no check), no chips, ASCII only, and either just the held letters or a quick close.
  bool _unused(String t, DateTime openedAt) {
    if (t.runes.any((r) => r >= 128)) return false; // a block's mark is not ASCII either
    final s = t.trim();
    return (s.length <= _heldLetters && !s.contains(' ')) || _clock().difference(openedAt) < _declineWithin;
  }

  void _checkDeclined() {
    final at = _toCheck;
    if (at == null) return;
    _toCheck = null;
    if (!_unused(_draft, at)) return;
    draft = ''; // the held letters were never for the panel
    onDeclined?.call();
  }

  /// A send round is running (from `submit()` until `done`).
  bool sending = false;

  /// A short note on the hint line above the box (W11); clears by itself.
  String? status;

  /// The hint line's words: a note, else that attachments are on their way; this first while a send waits for them.
  String? get hint => _wait != null ? attachComing : status ?? (_comingShown ? attachComing : null);

  Outgoing? _inFlight;
  Outgoing? get inFlight => _inFlight;
  final List<Outgoing> _failed = [];
  List<Outgoing> get failed => List.unmodifiable(_failed);

  Timer? _statusTimer;
  bool _copyPending = false;
  bool _disposed = false;
  bool _taking = false;

  /// Disposed with its session: nothing more is done with it.
  bool get disposed => _disposed;

  /// A send is waiting: for attachments on their way, or for the editor's text (an input method still composing).
  bool get taking => _taking || _wait != null;
  DateTime? _lastSend;

  /// While the text is being taken no copy of it is made: it would count what comes meanwhile as taken too.
  void _setTaking(bool on) {
    _taking = on;
    if (_disposed) return;
    if (!on && _copyDue) editorChanged();
    _copyDue = false;
    notifyListeners();
  }

  /// A copy of the text was left out while [_taking].
  bool _copyDue = false;

  /// Whether a copy has to wait until the text is taken.
  bool _copyLater() {
    _copyDue |= _taking;
    return _taking;
  }

  /// Type-to-compose letters that came before an editor did: the next one takes them ([typeLetters]).
  String _letters = '';

  /// Type-to-compose letters (Android, Linux): to the editor's built-in input method when it has one
  /// ([LetterEditor]), else as text at the caret. Held while no editor is there.
  void typeLetters(String s) {
    if (_disposed || s.isEmpty) return;
    final e = _editor;
    if (e == null) {
      _letters += s;
    } else {
      _lettersTo(e, s);
    }
    notifyListeners();
  }

  void _lettersTo(ComposerEditor e, String s) {
    if (e is LetterEditor) {
      _closeCopy = null; // see [editorChanged]
      _showChips(e);
      (e as LetterEditor).typeLetters(s);
    } else {
      insert(s);
    }
  }

  /// The editor takes over; it starts with [draft].
  Future<void> attach(ComposerEditor e) {
    // A rebuilt stage mounts the new panel before the old one's dispose: the old editor lets go here, so what it
    // got since the last idle copy (a letter just typed, a composition committed as the app left) is read first.
    final old = _editor;
    if (old != null && !identical(old, e)) detach(old);
    _editor = e;
    final previous = _detaching;
    if (previous == null) {
      _start(e);
      _attached = null;
      return SynchronousFuture<void>(null);
    }
    // A native read may finish after the next panel mounts. Restore only after that read,
    // before the new editor takes focus; otherwise reopening can resurrect an older draft.
    return _attached = previous.then((_) => _start(e));
  }

  /// The editor takes the draft: its chips, then the text with their marks in it.
  void _start(ComposerEditor e) {
    if (_inlineDetachedDraft) {
      _dropMissing(draft);
      _inlineDetachedDraft = false;
    } else {
      _restoreMarks();
    }
    _showChips(e);
    final undo = _undoTo;
    _undoTo = null;
    if (undo == null) {
      e.setText(draft);
    } else {
      e
        ..setText(undo)
        ..replaceAll(draft);
    }
    if (_letters.isNotEmpty) {
      final l = _letters;
      _letters = '';
      _lettersTo(e, l);
    }
  }

  /// A detached native composer's text has no marks in it (its chips are held here). Put the marks of
  /// the blocks still held back at the end, so the editor can show them and a read cannot drop them.
  void _restoreMarks() {
    if (blocks.isEmpty) return;
    // Not those of the text ↑ stepped away from: they come back with it.
    final units = {..._draft.codeUnits, for (final t in _kept.values) ...t.codeUnits};
    final missing = [for (final b in blocks) if (!units.contains(_marks[b.n])) _marks[b.n]!];
    if (missing.isEmpty) return;
    draft = _draft + String.fromCharCodes(missing);
  }

  /// The editor goes away: its text is copied into [draft]. It no longer has the focus (its
  /// dispose drops the focus listener first, so no onFocus(false) comes: [onBlur] stands in for it).
  Future<void> detach(ComposerEditor e) {
    if (!identical(_editor, e)) return Future.value();
    _editor = null;
    final had = editorFocused;
    editorFocused = false;
    if (had) onBlur?.call();
    _idleTimer?.cancel();
    _lookTimer?.cancel();
    _looking = false;
    final before = attachments;
    final closed = _open ? null : _closeCopy;
    _closeCopy = null;
    Future<void> copy() async {
      // Closed: the text was read when the panel closed. A write into the editor during the fold
      // ([editorChanged], [insert]: typing, a [keep]) dropped that copy, so it is read again.
      // A close copy whose read failed is read again; if that fails too, the draft keeps what it had.
      bool mine;
      try {
        mine = (closed == null ? null : await closed) ?? await _readInto(e);
      } catch (_) {
        mine = false;
      }
      if (_disposed) return;
      if (mine) _dropMissing(draft); // the editor's undo goes with it
      _rowAfter(before);
      _checkDeclined();
    }
    final work = copy();
    late final Future<void> pending;
    pending = work.whenComplete(() {
      if (identical(_detaching, pending)) _detaching = null;
    });
    return _detaching = pending;
  }

  /// Stop user input before reading; the two editors must never both accept edits.
  void handoff(bool active) {
    final e = _editor;
    if (e is HandoffEditor) (e as HandoffEditor).setHandoff(active);
  }

  Future<void>? _inserting;

  /// A paste, a pick or a drop has not come in yet.
  bool get bringing => _inserting != null;

  /// Clipboard/file-picker results belong to the draft even across a window handoff.
  /// Preserve request order and let the handoff wait until they are reflected in the editor.
  /// [open] as [apply] has it.
  Future<void> applyPending(Future<PasteResult> result, {bool open = false}) {
    final previous = _inserting;
    _opens |= open;
    return _bring(() async {
      if (previous != null) await previous.catchError((Object _) {});
      final PasteResult r;
      try {
        r = await result;
      } catch (_) {
        _lack = attachNone;
        rethrow;
      }
      // Text of the last editor still on its way into the draft, or from there into the next one, goes first.
      await _detaching?.catchError((Object _) {});
      await _attached?.catchError((Object _) {});
      apply(r, open: open);
    }());
  }

  Future<void> _bring(Future<void> work) {
    late final Future<void> pending;
    pending = work.whenComplete(() {
      if (!identical(_inserting, pending)) return;
      _inserting = null;
      _opens = false;
      _coming.clear();
      _noneComing();
    });
    return _inserting = pending;
  }

  /// The pastes, picks and drops whose attachments are on their way ([PasteResult.of]); not those with a picker still up.
  final _coming = <Object?>{};
  Timer? _comingTimer;
  bool _comingShown = false;

  void _noneComing() {
    _comingTimer?.cancel();
    _comingTimer = null;
    if (_wait case final w? when !w.isCompleted) w.complete();
    if (!_comingShown) return;
    _comingShown = false;
    if (!_disposed) notifyListeners();
  }

  /// A send waits until this completes: [_noneComing], or the session is gone.
  Completer<void>? _wait;

  /// Since it waits: why some attachment could not be had; whether any came.
  String? _lack;
  bool _got = false;

  /// Waits for the attachments on their way; whether they are all in, so that the send can go on. Else it says why not, and
  /// what is there stays.
  Future<bool> _allIn() async {
    final w = _wait = Completer<void>();
    _lack = null;
    _got = false;
    notifyListeners();
    await w.future;
    _wait = null;
    if (_disposed) return false;
    final why = _lack ?? (_got || holdsAttachments ? null : attachNone);
    if (why != null) {
      _show(embedNow.composerModelNotSentWhy(why), const Duration(seconds: 5));
      open = true;
    }
    notifyListeners();
    return why == null;
  }

  /// What is on its way opens the panel when it is there ([applyPending]).
  bool _opens = false;

  /// What is on its way are attachments, and no picker is up (any more): the hint line says so when they take longer than
  /// 0.5 s, until they are in, and a send waits for them. [of]: the paste, pick or drop they are from ([PasteResult.of]).
  void attachmentsComing([Object? of]) {
    if (_disposed || !bringing) return;
    _coming.add(of);
    _comingTimer ??= Timer(const Duration(milliseconds: 500), () {
      _comingShown = true;
      if (_opens) open = true;
      notifyListeners();
    });
  }

  /// Flush the current editor before handing the draft to a native detached window.
  Future<String> readDraft({bool inline = false}) async {
    await _inserting;
    if (_steps > 0) await _stepping;
    await _attached;
    await _detaching;
    final e = _editor;
    final epoch = _draftEpoch;
    if (e != null) {
      final asked = {..._came};
      final text = await e.read();
      if (identical(_editor, e) && _draftEpoch == epoch && !_disposed) _copied(text, asked);
    }
    return inline ? draft : draftText;
  }

  /// The text as the editor has it now, without block marks; [draftText] without an editor (or when
  /// it does not answer). For a session that is ending: it reads after [dispose] too.
  Future<String> currentText() async {
    final e = _editor;
    if (e == null) return draftText;
    try {
      return _plain(await e.read().timeout(const Duration(seconds: 1)));
    } catch (_) {
      return draftText;
    }
  }

  /// Native text updates keep held blocks until submission or handoff, so native undo can restore
  /// deleted anchors. Legacy native editors send plain text and report chip removals separately.
  void setDetachedDraft(String s, {bool inline = false}) {
    _inlineDetachedDraft = inline;
    draft = s;
    _editor?.setText(s);
  }

  /// Replaces the text: into the editor if attached, else the draft. Held blocks [s] has no mark of are
  /// dropped.
  void setDraft(String s) {
    _inlineDetachedDraft = false;
    _came.clear();
    _dropMissing(s);
    draft = s;
    _editor?.setText(s);
  }

  /// A chip tapped away in a native or detached composer (a draft event's `drop`): that block goes, and
  /// its mark leaves the text. Only that block — [draft] can be a copy behind the attached editor's text,
  /// so the other blocks' marks are never judged by it here (that is [_dropMissing]'s job, on a read).
  ///
  /// An attachment of a text terminal (the row's ✕) goes out of the editor here as with Backspace: it stays held while an
  /// undo can bring it back.
  void removeBlock(int n) {
    final mark = _marks[n];
    if (mark == null) return;
    final e = _editor;
    final s = String.fromCharCode(mark);
    if (e != null && blocks.any((b) => b.n == n && b.path != null)) {
      final came = {..._came}..remove(n);
      draft = _draft.replaceAll(s, ''); // also when it has none yet: a copy on its way is older than this
      _came.addAll(came);
      e.removeMark(mark);
      notifyListeners();
      return;
    }
    _marks.remove(n);
    blocks.removeWhere((b) => b.n == n);
    onDrop?.call(n); // the other window has no undo: the runner can forget it now
    if (_draft.contains(s)) draft = _draft.replaceAll(s, '');
    if (e != null) unawaited(_stripMark(e, s));
    notifyListeners();
  }

  /// Takes [mark] out of the attached editor's text, which the draft copy can be behind.
  Future<void> _stripMark(ComposerEditor e, String mark) async {
    final text = await e.read();
    if (_disposed || !identical(_editor, e) || !text.contains(mark)) return;
    final stripped = text.replaceAll(mark, '');
    draft = stripped;
    e.setText(stripped);
  }

  /// The editor's text changed: 1 s after the last change it is copied into [draft].
  void editorChanged() {
    changes++;
    _closeCopy = null; // written in during the fold: the copy taken at the collapse is stale
    _idleTimer?.cancel();
    _idleTimer = Timer(const Duration(seconds: 1), () async {
      final e = _editor;
      if (e == null || _disposed || _copyLater()) return;
      final epoch = _draftEpoch, asked = {..._came};
      final t = await e.read();
      // Written since (✕, a send): the editor tells of that change too, and the next copy has it.
      if (!identical(_editor, e) || _disposed || _draftEpoch != epoch || _copyLater()) return;
      final before = attachments;
      _copied(t, asked);
      _rowAfter(before);
    });
    if (blocks.any((b) => b.path != null)) _look();
  }

  Timer? _lookTimer;

  /// A look at the text is due or waits for its answer; [_lookAgain]: the text changed since it was asked for.
  bool _looking = false, _lookAgain = false;

  /// While attachments are held (one deleted from the text too: an undo brings it back) the row above the box follows the
  /// text sooner than the idle copy does: 0.2 s after the first change, also while typing goes on. The text is copied only
  /// when the row changed. One look at a time: the Mac's editor answers when a composition is over.
  void _look() {
    if (_looking) {
      _lookAgain = true;
      return;
    }
    _looking = true;
    _lookTimer = Timer(const Duration(milliseconds: 200), () async {
      _lookAgain = false;
      final e = _editor;
      final epoch = _draftEpoch, asked = {..._came};
      String? t;
      if (!_taking) {
        try {
          t = await e?.read();
        } catch (_) {} // the idle copy is still to come
        if (!identical(_editor, e) || _disposed) return; // [detach] ended this look
      }
      _looking = false;
      if (_copyLater()) return;
      final before = attachments;
      if (t != null && _draftEpoch == epoch && !listEquals(before, _attachmentsIn(t))) {
        _copied(t, asked);
        _rowAfter(before);
      }
      if (_lookAgain) _look();
    });
  }

  /// Text at the caret, or at the end of the draft without an editor. Marks in it stand for the
  /// blocks held.
  void insert(String s) {
    final e = _editor;
    if (e != null) {
      _closeCopy = null; // see [editorChanged]
      _showChips(e);
      e.insert(s);
    } else {
      draft += s;
    }
  }

  /// Bumped when the panel should unfocus the editor (W8).
  int releaseTick = 0;
  void releaseFocus() {
    releaseTick++;
    notifyListeners();
  }

  /// Closes the panel; the text stays (W6). Never 直打: send-and-collapse, Android's back, a closed session and
  /// noComposer all put the keyboard away, and one already in 直打 ends it.
  void collapse() {
    if (!_open) return endDirect();
    _direct = false;
    open = false;
  }

  /// 直打 (direct keyboard spec §4.1): the panel is folded but the soft keyboard stayed, held by the dock's catcher,
  /// and what it types goes to the remote.
  bool _direct = false;
  bool get direct => _direct;

  /// The user's own 收起 (the stack's, the corner's, the ＋ menu's, a pull down, the phone bar's): open with the
  /// [softKeyboard] on screen, the panel folds and the keyboard stays ([direct]); else a [collapse].
  void fold({required bool softKeyboard}) {
    if (!_open || !softKeyboard) return collapse();
    _direct = true;
    open = false;
  }

  /// The phone's first ⌨ (SF-261213-26): straight into 直打 from closed, the panel never opens; the dock's catcher
  /// brings the soft keyboard up itself.
  void beginDirect() {
    if (_open || _direct) return;
    _direct = true;
    notifyListeners();
  }

  /// 收键盘, or the keyboard went away by itself: out of 直打.
  void endDirect() {
    if (!_direct) return;
    _direct = false;
    if (!_disposed) notifyListeners();
  }


  // ── ↑/↓ through what was sent (R2) ──────────────────────────────────────────────────────────────
  // A round starts with ↑ on the text being written and ends with a send. Each step reads the editor
  // first, in line with its text commands, so what was typed a moment ago is kept: the text being
  // written (slot -1) and every record edited on the way, until the send.

  /// The records of this round, newest first ([recall] when it started).
  List<String> _round = const [];

  /// Which of [_round] the editor shows; -1: the text being written.
  int _at = -1;

  /// -1: the text being written, kept while a record is shown; i: record i as edited.
  final Map<int, String> _kept = {};
  Future<void> _stepping = Future<void>.value();

  /// Steps not done yet: a send or a handoff waits for them (only then, so a take starts at once).
  int _steps = 0;

  /// A record is shown (↓ goes back toward the text being written).
  bool get browsing => _at >= 0;

  /// ↑ would be taken: a round is on, or there is something to bring back.
  bool get canRecall => _at >= 0 || (recall?.call().isNotEmpty ?? false);

  /// ↑ ([up]) or ↓ at the editor's first or last line; true when taken (the caret stays). ↑ takes the
  /// newer record each time and stays on the oldest; ↓ goes back, and past the newest brings back the
  /// text being written. [show]: a native window holding the text (no editor here); it gets the text.
  bool arrow(bool up, {void Function(String text)? show}) {
    if (_at < 0) {
      if (!up) return false;
      final list = recall?.call() ?? const <String>[];
      if (list.isEmpty) return false;
      if (!listEquals(list, _round)) {
        _round = List.unmodifiable(list);
        _kept.removeWhere((i, _) => i >= 0); // edits belong to the list they were made on
      }
      _step(0, show);
      return true;
    }
    final to = up ? math.min(_at + 1, _round.length - 1) : _at - 1;
    if (to != _at) _step(to, show);
    return true;
  }

  void _step(int to, void Function(String)? show) {
    final from = _at;
    _at = to;
    final round = _round;
    // A fresh chain when none runs: one made in another zone (a test's setUp) may never run its steps.
    final before = _steps > 0 ? _stepping : Future<void>.value();
    _steps++;
    _stepping = before.then((_) async {
      final e = show == null ? _editor : null;
      final now = e == null ? _draft : await e.read();
      if (_disposed || !identical(round, _round)) return; // a send ended the round meanwhile
      if (from < 0 || now != round[from]) {
        _kept[from] = now;
      } else {
        _kept.remove(from);
      }
      final next = to < 0 ? (_kept.remove(-1) ?? '') : (_kept[to] ?? round[to]);
      onRecalled?.call(to < 0 ? null : round[to], _plain(_kept[-1] ?? ''));
      _idleTimer?.cancel();
      _clearPending();
      final before = attachments;
      draft = next;
      _rowAfter(before);
      if (show != null) {
        show(next);
      } else {
        final ed = _editor;
        if (ed != null) {
          _showChips(ed);
          ed.setText(next);
        }
      }
    }).catchError((Object _) {}).whenComplete(() => _steps--);
  }

  /// Ends the round (a send): the text being written that ↑ stepped away from, if any.
  String? _endRound() {
    final live = _at >= 0 ? _kept[-1] : null;
    _at = -1;
    _round = const [];
    _kept.clear();
    return live;
  }

  /// The user pressed send (or Enter): takes the text with its blocks out of the composer. Sent from
  /// a record ↑ brought back, the text being written comes back into the editor afterwards.
  /// Attachments on their way ([attachmentsComing]) are waited for, and go with it; if one of them cannot be had, nothing does.
  Future<Submit> submit() async {
    if (sending || taking) return SubmitNothing();
    _letterOpenAt = null; // sent: the panel was wanted
    _toCheck = null;
    if (_coming.isNotEmpty && !await _allIn()) return SubmitNothing();
    _idleTimer?.cancel();
    _setTaking(true);
    final ai = pendingAi, heard = pendingHeard; // before the take: an editor emptied by it clears them
    final Set<int> held;
    final String text;
    try {
      if (_steps > 0) await _stepping; // a ↑ still putting its record in: that is what is sent
      final e = _editor;
      held = {for (final b in blocks) b.n};
      if (e != null) {
        text = await e.take();
      } else {
        text = draft;
      }
    } finally {
      _setTaking(false);
    }
    if (_disposed) return SubmitNothing();
    if (sending || _inFlight != null) {
      // Another round started while the take waited: the text goes back, nothing is sent twice.
      if (_editor != null) draft = '';
      if (text.isNotEmpty) insert(text);
      return SubmitNothing();
    }
    final now = _clock();
    final parts = _parts(text);
    final live = _endRound();
    final liveMarks = live == null ? const <int>{} : live.codeUnits.toSet();
    // Behind the take in the editor's line: for the next send. The panel folding meanwhile made a copy that has their marks.
    final later = {for (final b in blocks) if (!held.contains(b.n)) b.n};
    final shown = {for (final b in attachments) if (later.contains(b.n)) b.n, ..._came.intersection(later)};
    void emptied() {
      draft = '';
      _came.addAll(shown);
    }

    final liveBlocks = {...later, for (final b in blocks) if (liveMarks.contains(_marks[b.n])) b.n};
    if (parts.isEmpty) {
      _releaseBut(const {}, liveBlocks);
      emptied();
      _restoreLive(live);
      final last = _lastSend;
      if (last != null && now.difference(last) < const Duration(seconds: 1)) return SubmitNothing();
      return SubmitReturn();
    }
    _lastSend = now;
    final o = Outgoing(parts,
        voice: ai != null
            ? VoiceOrigin(ai: ai)
            : heard != null
                ? VoiceOrigin(heard: heard)
                : null)
      ..at = now;
    _clearPending();
    onSubmitted?.call(o);
    if (ai != null) {
      onAiSent?.call(ai, o.text);
    } else if (heard != null) {
      onHeardSent?.call(heard, o.text);
    }
    emptied();
    // The row holds them now; the ones deleted from the text leave the runner.
    final liveBack = live == null ? null : _withoutMarksOf(live, o.blocks);
    _releaseBut({for (final b in o.blocks) b.n}, liveBlocks);
    _restoreLive(liveBack);
    _inFlight = o;
    sending = true;
    notifyListeners();
    return SubmitPieces(o.pieces());
  }

  /// [_release] for a send: [row]'s blocks go with the row, and the text being written that comes back
  /// keeps holding those of [live] the row did not take.
  void _releaseBut(Set<int> row, Set<int> live) {
    final back = [for (final b in blocks) if (live.contains(b.n) && !row.contains(b.n)) b];
    final marks = {for (final b in back) b.n: _marks[b.n]!};
    _release(kept: {...row, ...live});
    blocks.addAll(back);
    _marks.addAll(marks);
  }

  void _restoreLive(String? live) {
    if (live == null || live.isEmpty) return;
    draft = live;
    final e = _editor;
    if (e != null) {
      _showChips(e);
      e.setText(live);
    }
  }

  /// [s] without the marks [gone] stood for (the blocks went with the row).
  String _withoutMarksOf(String s, List<BlockChip> gone) {
    if (gone.isEmpty) return s;
    final units = <int>{};
    for (final b in gone) {
      final m = _marks[b.n];
      if (m != null) units.add(m);
    }
    return String.fromCharCodes(s.codeUnits.where((u) => !units.contains(u)));
  }

  /// A round is running or a take is waiting: nothing else may start.
  bool get busy => sending || taking || _inFlight != null;

  /// Sends [text] alone, as its own round: the draft, the editor and the held blocks stay as they
  /// are. Nothing happens while [busy] or when [text] is blank.
  /// [voice] marks it as voice input (and AI) in its record; [phrase] as a 常用语, [command] as a strip command.
  Submit submitText(String text, {VoiceOrigin? voice, bool phrase = false, bool command = false}) {
    final t = text.trim();
    if (t.isEmpty || busy) return SubmitNothing();
    final now = _clock();
    _lastSend = now;
    final o = Outgoing([t], draftless: true, voice: voice, phrase: phrase, command: command)..at = now;
    onSubmitted?.call(o);
    _inFlight = o;
    sending = true;
    notifyListeners();
    return SubmitPieces(o.pieces());
  }

  /// Puts [text] at the very end of the draft, on its own line (a voice send that did not go). With
  /// an editor the live text is read and set back with it, so the caret does not matter.
  /// [text] after the draft copy at once, past any editor: for a session that is going, whose
  /// editor is not read again.
  /// [said]: the words were spoken ([ComposerModel.said]).
  void keepNow(String text, {bool said = false}) {
    final t = text.trim();
    if (t.isEmpty) return;
    if (said) this.said = true;
    draft = draft.isEmpty ? t : '$draft\n$t';
  }

  ///
  /// [undo]: what one undo in the editor gives back in [text]'s place (a voice tidy's original, spec
  /// voice-ai-tidy §8.2): it goes in first, then [text] over it in one undoable step.
  /// [said]: as [keepNow].
  Future<void> keep(String text, {String? undo, bool said = false}) async {
    final t = text.trim();
    if (t.isEmpty) return;
    if (said) this.said = true;
    final u = undo?.trim();
    String join(String to, String add) => to.isEmpty ? add : '$to\n$add';
    final e = _editor;
    if (e == null) {
      final before = draft;
      keepNow(t);
      if (u != null && u.isNotEmpty) _undoTo = join(before, u);
      return;
    }
    if (e is RewriteEditor) {
      _showChips(e);
      final r = e as RewriteEditor;
      if (u != null && u.isNotEmpty) {
        r
          ..rewrite((s) => join(s, u))
          ..rewrite((s) => s.substring(0, s.length - u.length) + t, undo: true);
      } else {
        r.rewrite((s) => join(s, t));
      }
      editorChanged();
      return;
    }
    final live = await e.read();
    if (!identical(_editor, e) || _disposed) {
      draft = join(draft, t); // the editor went while reading
      return;
    }
    _showChips(e);
    if (u != null && u.isNotEmpty) {
      e
        ..setText(join(live, u))
        ..replaceAll(join(live, t));
    } else {
      e.setText(join(live, t));
    }
    editorChanged();
  }

  /// The round [done] last ended (null when it came with nothing in flight): what [onAllSent] was for.
  Outgoing? lastDone;

  /// The runner's `sending`; a stop before `done` is held until `done` comes.
  void setSending(bool on) {
    if (!on && _inFlight != null) return;
    if (sending == on) return;
    sending = on;
    notifyListeners();
  }

  /// A send round ended: the first [sent] pieces of it went. What did not go stays as a failed
  /// item; [failure] says why. Empty (cancelled, or an upload that failed: the runner cannot tell
  /// them apart) and null (the link dropped) both read 「没有发出去」.
  void done(int sent, String? failure) {
    final o = _inFlight;
    _inFlight = null;
    lastDone = o;
    sending = false;
    _lastSend = _clock();
    if (o == null) {
      notifyListeners();
      return;
    }
    final total = o.pieces().length;
    final before = o.sent;
    final after = (before + (sent < 0 ? 0 : sent)).clamp(0, total);
    o.sent = after;
    for (final p in o.parts.sublist(before, after)) {
      if (p is BlockChip) onDrop?.call(p.n);
    }
    final all = after >= total;
    if (!all) {
      o.failure = (failure != null && failure.isNotEmpty) ? failure : embedNow.composerModelNotSent;
      _failed.add(o);
    } else if (failure != null) {
      o.failure = failure; // all went, but the round said something: no after-send step
    }
    notifyListeners();
    onFinished?.call(o, all: all);
    if (all && failure == null) onAllSent?.call();
  }

  /// Sends what is left of [o] again: the pieces for the runner, or null while sending or while a
  /// send waits for its take.
  List<Map<String, Object>>? retry(Outgoing o) {
    if (sending || taking || !_failed.remove(o)) return null;
    o.failure = null;
    o.at = _clock();
    _inFlight = o;
    sending = true;
    notifyListeners();
    onSubmitted?.call(o);
    return o.remaining();
  }

  /// A reconnect's swap: [old] was this window's session before. Its draft and the unsent text of
  /// its failed rows and of its in-flight row come over, all as failed rows (the in-flight one never
  /// got its `done`). Blocks stay behind (the old runner held them): their marks leave the draft, a
  /// row's text runs join up, and a row without text does not come. With [old]'s editor still
  /// attached, its text is read for the draft. Returns each of [old]'s rows that came over with the
  /// row made for it, in order.
  ///
  /// [keepBlocks] (a terminal, whose port holds the blocks on): they come too, in the draft and in the rows, and what is
  /// still being picked or pasted for [old] comes here. A draft of its own stays in front.
  Map<Outgoing, Outgoing> adoptFrom(ComposerModel old, {bool keepBlocks = false}) {
    List<Object> left(Outgoing o) {
      final parts = o.parts.skip(o.sent);
      if (keepBlocks) return parts.toList();
      final t = parts.whereType<String>().join();
      return [if (t.isNotEmpty) t];
    }

    final made = <Outgoing, Outgoing>{
      for (final o in [...old._failed, ?old._inFlight])
        if (left(o) case final parts when parts.isNotEmpty)
          o: Outgoing(parts, voice: o.voice, phrase: o.phrase, command: o.command)..failure = o.failure ?? embedNow.composerModelNotSent,
    };
    _failed.insertAll(0, made.values);
    // The AI mark (or the heard words) goes with the draft it belongs to, not onto a draft of this composer's own.
    final takes = draft.isEmpty;
    // Words kept here before the swap (said while the link came back) stay, after the old draft: nothing is dropped.
    final own = draft;
    String withOwn(String old) => own.isEmpty ? old : (old.isEmpty ? own : '$old\n$own');
    if (old.said && old.draft.isNotEmpty) said = true;
    if (keepBlocks) {
      _takeDraft(old);
    } else {
      draft = withOwn(old.draftText);
    }
    if (takes && draft.isNotEmpty && pendingAi == null && pendingHeard == null) {
      pendingAi = old.pendingAi;
      pendingHeard ??= old.pendingHeard;
    }
    final e = old._editor;
    if (e != null && !keepBlocks) {
      final before = draft;
      e.read().then((t) {
        // Only while nothing here moved on (the new panel attaches a frame later).
        if (!_disposed && _editor == null && draft == before) draft = withOwn(old._plain(t));
      }, onError: (Object _) {});
    }
    notifyListeners();
    return made;
  }

  /// The draft of [old] with its blocks; behind this composer's own, if it has one.
  void _takeDraft(ComposerModel old) {
    old._heir = this;
    final own = draft;
    final used = {...own.codeUnits, ..._marks.values};
    // Its marks → those here: another one where that is in use here. Null: left out.
    final marks = <int, int?>{for (final m in _marks.values) m: null};
    final beside = [...old._marks.values, ...old._draft.codeUnits, for (final t in old._kept.values) ...t.codeUnits];
    for (final b in old.blocks) {
      final m = old._marks[b.n]!;
      if (used.contains(m)) {
        marks[m] = _hold(b, String.fromCharCodes(beside));
      } else {
        blocks.add(b);
        _marks[b.n] = m;
      }
    }
    String here(String s) =>
        String.fromCharCodes([for (final u in s.codeUnits) if (marks.containsKey(u)) ?marks[u] else u]);

    // A record ↑ brought back is shown: the text being written waits behind it, with its blocks.
    final live = old._kept[-1], round = old._round;
    String behind(String shown) {
      if (own.isEmpty) return here(shown);
      final texts = [?live, if (live == null || !round.contains(shown)) shown]; // a record as it was is no draft
      return [own, for (final t in texts) if (t.isNotEmpty) here(t)].join('\n');
    }

    if (own.isEmpty && old._steps == 0) {
      _round = round;
      _at = old._at;
      _kept.addAll(old._kept.map((i, t) => MapEntry(i, here(t))));
    }
    draft = behind(old.draft);
    _came.addAll(old._came); // in the old editor's text, not in the copy yet
    if (old._inserting case final coming?) {
      _opens |= old._opens;
      unawaited(_bring(Future.wait([coming.catchError((Object _) {}), ?_inserting?.catchError((Object _) {})])));
      old._coming.forEach(attachmentsComing);
    }
    if (old._wait != null) note(waitCutOff);
    _takeLate(old, behind);
  }

  /// The text of [old]'s editor, which its draft is a copy behind of, as [behind] makes it. The next editor waits for it
  /// ([attach]): only with it a block deleted from the text is told from one that just came.
  void _takeLate(ComposerModel old, String Function(String text) behind) {
    final coming = old._editor?.read().timeout(const Duration(seconds: 1)) ?? old._detaching?.then((_) => old._draft);
    if (coming == null) return _dropMissing(draft);
    final epoch = _draftEpoch, asked = {..._came};
    Future<void> take() async {
      try {
        final text = behind(await coming);
        if (_disposed || _draftEpoch != epoch) return;
        final before = attachments;
        _copied(text, asked);
        _dropMissing(text);
        _rowAfter(before);
      } catch (_) {} // the draft stays the copy
    }

    late final Future<void> pending;
    pending = take().whenComplete(() {
      if (identical(_detaching, pending)) _detaching = null;
    });
    _detaching = pending;
  }

  /// Who went on with this one's blocks ([adoptFrom]).
  ComposerModel? _heir;

  /// [o] goes back into the composer: what did not go, at the caret, in its order.
  void putBack(Outgoing o) {
    if (!_failed.remove(o)) return;
    final s = StringBuffer();
    for (final p in o.parts.skip(o.sent)) {
      if (p is BlockChip) {
        final m = _hold(p, s.toString());
        if (m != null) s.writeCharCode(m);
      } else {
        s.write(p);
      }
    }
    if (s.isNotEmpty) insert(s.toString());
    notifyListeners();
  }

  /// Bumped when the field should take the caret (a clip's 「插入」); the panel follows it.
  int focusTick = 0;

  /// The field should take the caret, even from a focused picture.
  void wantFocus() {
    focusTick++;
    notifyListeners();
  }

  /// A compose letter is held by the runner (type-to-compose): once the field has the caret, the panel asks
  /// for it back ([takeReplay]).
  bool replayPending = false;

  /// The opening letter went in as text (Linux client, no replay): the editor's next taking of the caret
  /// leaves the local input method alone (ImeIntent). Used up by that, or dropped when the panel closes.
  bool keepImeOnFocus = false;

  /// True once per held compose letter.
  bool takeReplay() {
    if (!replayPending) return false;
    replayPending = false;
    return true;
  }

  /// 「复制」 was pressed (the caller sent ⌘C to A): A's clipboard should change within 2 s.
  void copyPressed() {
    _copyPending = true;
    status = commonNow.copied;
    _statusTimer?.cancel();
    _statusTimer = Timer(const Duration(seconds: 2), () {
      if (!_copyPending) return;
      _copyPending = false;
      _show(embedNow.composerModelRemoteCopiedNothing, const Duration(seconds: 2));
      notifyListeners();
    });
    notifyListeners();
  }

  /// A's clipboard changed.
  void clipArrived() {
    if (!_copyPending) return;
    _copyPending = false;
    _show(commonNow.copied, const Duration(seconds: 2));
    notifyListeners();
  }

  /// A paste, attach or insert result at the caret: its text, then its blocks as chips; a status shown.
  /// Once the session is gone (an answer can come after) it goes to the one that went on with the blocks, if any.
  /// [open]: the panel opens for it, unless there is nothing in it (a pick that was cancelled).
  void apply(PasteResult r, {bool open = false}) {
    if (_disposed) {
      _heir?.apply(r, open: open);
      return;
    }
    // Pasted text never carries a held block's mark: it would stand for that block a second time.
    final s = StringBuffer(_plain(r.text ?? ''));
    for (final b in r.blocks) {
      final m = _hold(b, s.toString());
      if (m != null) s.writeCharCode(m);
      if (m == null) {
        _lack = status;
      } else {
        _got = true;
      }
    }
    if (s.isNotEmpty) insert(s.toString());
    final why = r.status;
    if (why != null) {
      _show(why, const Duration(seconds: 5));
      _lack = why;
    }
    if (open && (s.isNotEmpty || why != null)) this.open = true;
    notifyListeners();
    if (_coming.remove(r.of) && _coming.isEmpty) _noneComing();
  }

  /// A short note on the hint line above the box for a few seconds. Nothing once disposed: a write that
  /// finishes after the session went (the input record's failure note) has no box to show it in.
  void note(String s) {
    if (_disposed) return;
    _show(s, const Duration(seconds: 4));
    notifyListeners();
  }

  /// Never once disposed: its timer would notify a disposed model when it ends.
  void _show(String s, Duration d) {
    if (_disposed) return;
    _copyPending = false;
    status = s;
    _statusTimer?.cancel();
    _statusTimer = Timer(d, () {
      status = null;
      notifyListeners();
    });
  }

  @override
  void dispose() {
    _disposed = true;
    _noneComing();
    _statusTimer?.cancel();
    _idleTimer?.cancel();
    _lookTimer?.cancel();
    super.dispose();
  }
}
