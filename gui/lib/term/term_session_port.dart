// A terminal session as a SessionPort: the local worker's wire protocol instead of the runner's channel.
import 'dart:async';
import 'dart:collection';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' show Rect;

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart' show Clipboard, ClipboardData;

import '../embed/session_copy.dart';
import '../embed/session_port.dart';
import '../l10n/embed/embed_words.dart';
import '../user_input.dart';
import 'attach_source.dart';
import 'attach_store.dart';
import 'files_api.dart';
import 'term_link.dart';
import 'term_model.dart';
import 'term_wire.dart';

/// The most one paste may be, in UTF-8 bytes (`MAX_PASTE` in the worker).
const int maxPaste = 1048576;

String get pasteTooLong => embedNow.termSessionPortTooLong;
String get termNoAttach => embedNow.termSessionPortNoAttach;
String get termNoText => embedNow.termSessionPortNoText;
String get pasteFailed => embedNow.termSessionPortPasteFailed;
String get linkGone => embedNow.termSessionPortLinkGone;
String get nothingToPaste => embedNow.termSessionPortNothingToPaste;
String get attachFailed => embedNow.termSessionPortAttachFailed;
String get pickFailed => embedNow.termSessionPortPickFailed;
String get termOver => embedNow.termSessionPortTermOver;

/// 复位窗口 on a device whose rApp predates it (proto 4).
String get termResetTooOld => embedNow.termSessionPortResetTooOld;
String get termTabOver => embedNow.termSessionPortTabOver;
String get sendCancelled => embedNow.termSessionPortCancelled;

/// Why an attachment did not get to the device, for a person; [why] is a [FileError]'s.
String putWord(String why) => switch (why) {
      'unknown op' || 'old version' || 'unknown cmd' => embedNow.termSessionPortPutTooOld,
      oldService => embedNow.termSessionPortOldService,
      'offline' => embedNow.termSessionPortOffline,
      'denied' => attachDenied,
      'no space' => embedNow.termSessionPortNoSpace,
      'no session' => termOver,
      brokenOff => embedNow.termSessionPortBrokenOff,
      noAnswer => embedNow.termSessionPortNoAnswer,
      _ => embedNow.termSessionPortPutFailed,
    };

/// The writing panel's paste rule (W14): under 800 characters and under 10 lines goes in as text, else a block.
bool pastesInline(String text) => text.runes.length < 800 && '\n'.allMatches(text).length + 1 < 10;

/// macOS key codes the writing panel sends -> the worker's key names.
const _keyNames = {
  36: 'Enter', 53: 'Esc', 48: 'Tab', 51: 'Backspace', 123: 'Left', 124: 'Right', 125: 'Down', 126: 'Up',
  116: 'PageUp', 121: 'PageDown',
};

/// What [TermSessionPort.clipboard] found.
typedef ClipboardRead = ({SessionCopy? copy, String? why});

class _Paste {
  _Paste(this.lines);
  final List<String> lines;
  final done = Completer<String?>();
}

/// A terminal: session `term` of `device`; `here`: that is this one.
typedef _At = ({String device, String term, bool here});

/// Where in the directory [pasted] the copies for other devices are: none of them is wanted after the run.
String _sending(String pasted) => '$pasted${Platform.pathSeparator}sending';

/// What the writing panel of one terminal holds. Of a bound one it outlives the session: a reconnect goes on with it.
class _Held {
  _Held({required String Function() pasted, required List<String> Function() denied}) {
    files = AttachStore(
        root: () => at?.here == true ? pasted() : _sending(pasted()), denied: denied, number: next);
  }

  /// The long pasted texts, by block number.
  final texts = <int, String>{};
  late final AttachStore files;
  int _last = 0;

  /// The number of the next block, text or attachment.
  int next() => ++_last;

  /// Which terminal it is; null for one that was never bound.
  _At? at;
}

/// A send whose attachments are on their way.
class _Round {
  _Round(this.sid, this.pane, this.done);
  final Object sid;

  /// Where the sentence goes; null: nobody knows ([TermSessionPort.composerSend]).
  final String? pane;
  final void Function(String? why) done;
  FilePut? put;

  /// The last status told.
  String? status;

  /// Completes when it is cancelled, or the session went.
  final ended = Completer<void>();
}

class _Term {
  _Term(this.sid, this.model);
  final Object sid;
  final TermModel model;
  TermLink? link;
  Timer? traffic;
  List<TermPane> panes = const [];
  bool ready = false;
  bool closed = false;
  bool disconnected = false;
  int screens = 0;

  /// The `hello` version; 0 until it comes.
  int v = 0;

  /// Pastes in the order made: the first is out and waits for its `pasted`, the rest wait their turn.
  final pastes = Queue<_Paste>();

  /// The latest view asked for, and whether this connection has been sent it.
  ({String pane, int cols, int rows, bool fit})? view;
  bool viewSent = false;

  /// The pane the last send of the writing panel went into.
  String? sentTo;

  /// What a program is copying (OSC 52) so far, and its UTF-8 bytes.
  final clip = StringBuffer();
  int clipBytes = 0;
}

class TermSessionPort extends SessionPort {
  /// [source]: where attachments come from; without one there are none, and a paste is text only. [pasted]: the directory
  /// of their copies, by default in the system's temporary one (a phone or tablet). [denied]: the places whose files are
  /// not taken; a computer must say them ([AttachStore]).
  TermSessionPort(
      {Dial? dial,
      Duration trafficEvery = const Duration(seconds: 1),
      AttachSource? source,
      String Function()? pasted,
      List<String> Function()? denied,
      Future<void> Function(String text)? writeClipboard})
      // ignore: prefer_initializing_formals
      : _dial = dial,
        // ignore: prefer_initializing_formals
        _trafficEvery = trafficEvery,
        // ignore: prefer_initializing_formals
        _source = source,
        _pasted = pasted ?? (() => '${Directory.systemTemp.path}/rapp-pasted'),
        _denied = denied ?? (() => const []),
        _writeClipboard = writeClipboard ?? ((text) => Clipboard.setData(ClipboardData(text: text)));

  final Dial? _dial;

  /// Puts text on this device's clipboard (tests replace it).
  final Future<void> Function(String text) _writeClipboard;

  /// The terminal in use on this device (`clipboard_active`): only what a program copies in it comes here (R2, R4).
  Object? _clipInUse;
  final Duration _trafficEvery;
  final AttachSource? _source;

  /// Where attachments come from here (pictures for a Host's avatar too); null: none.
  AttachSource? get attachSource => _source;
  final String Function() _pasted;
  final List<String> Function() _denied;

  /// Who puts the attachments on the terminal's device; MainState sets it.
  FilesApi? files;

  /// The macOS runner, which holds the key that opened a terminal's inline bar (inline-ime): the replay goes there.
  SessionPort? replayVia;

  @override
  void composeReplay(Object sid) => replayVia?.composeReplay(sid);

  final _events = StreamController<SessionEvent>.broadcast();
  final _terms = <Object, _Term>{};
  bool _disposed = false;

  /// What the writing panels hold: by session, and of the bound ones by record key.
  final _held = <Object, _Held>{};
  final _bound = <String, _Held>{};
  final _rounds = <Object, _Round>{};

  /// Deletes the copies for other devices that an earlier run left. Once, when the app starts.
  void emptySending() {
    try {
      Directory(_sending(_pasted())).deleteSync(recursive: true);
    } on FileSystemException {
      // none, or one that Windows still has open: the next start
    }
  }

  _Held _newHeld() => _Held(pasted: _pasted, denied: _denied);
  _Held _heldOf(Object sid) => _held[sid] ??= _newHeld();

  /// [sid] is session [term] of [device] ([here]: this one), of the record [key]: it goes on with what an earlier session of
  /// that record held. Before [start].
  void bind(Object sid, {required String key, required String device, required String term, required bool here}) {
    _held[sid] = (_bound[key] ??= _newHeld())..at = (device: device, term: term, here: here);
  }

  /// The record [key] is gone: so is what its writing panel held.
  void release(String key) {
    final h = _bound.remove(key);
    if (h == null) return;
    for (final sid in [for (final e in _held.entries) if (identical(e.value, h)) e.key]) {
      _breakRound(sid, linkGone);
      _held.remove(sid);
    }
    h.files.dispose();
  }

  @override
  bool get supportsDetach => false;
  @override
  Stream<SessionEvent> get events => _events.stream;

  @protected
  void emit(SessionEvent e) {
    if (!_disposed) _events.add(e);
  }

  bool owns(Object sid) => _terms.containsKey(sid);
  TermModel? model(Object sid) => _terms[sid]?.model;
  List<TermPane> panes(Object sid) => _terms[sid]?.panes ?? const [];

  TermPane? pane(Object sid, int window) {
    for (final p in panes(sid)) {
      if (p.number == window) return p;
    }
    return null;
  }

  /// No zoomed view here: a terminal or a Linux host has nothing to narrow.
  @override
  void setView(Object sid, int window, Rect rect, double zoom) {}

  /// The latest view's columns and rows sent to any terminal.
  int? lastCols, lastRows;

  @override
  void dispose() {
    _disposed = true;
    for (final t in _terms.values) {
      _stop(t);
    }
    _terms.clear();
    _rounds.keys.toList().forEach((sid) => _breakRound(sid, linkGone));
    for (final h in {..._held.values, ..._bound.values}) {
      h.files.dispose();
    }
    _events.close();
  }

  @override
  Future<Object?> invoke(String method, Map<String, Object?> args) async {
    final sid = args['sid'];
    if (method == 'clipboard_active') {
      _clipInUse = sid;
      return null;
    }
    if (sid == null) return null;
    switch (method) {
      case 'start':
        await _start(sid, args['port'] as int, args['token'] as String);
      case 'close':
        _breakRound(sid, linkGone);
        final h = _held.remove(sid);
        if (h != null && h.at == null) h.files.dispose();
        final t = _terms.remove(sid);
        if (t == null) return null;
        _stop(t);
        emit(ClosedEvent(sid, 'closed'));
    }
    return null;
  }

  void _stop(_Term t) {
    t.closed = true;
    t.traffic?.cancel();
    t.link?.close();
    _endWaiting(t);
  }

  /// What still waits on the device's answer ends: the connection is gone.
  void _endWaiting(_Term t) {
    while (t.pastes.isNotEmpty) {
      t.pastes.removeFirst().done.complete(linkGone);
    }
  }

  Future<void> _start(Object sid, int port, String token) async {
    // A sid is started once: a reconnect is a new sid with a new model, and the TermStage put up for it asks for
    // the view again. A second start of the same sid only replaces the first connection.
    final old = _terms[sid];
    if (old != null) _stop(old);
    final t = _Term(sid, TermModel());
    _terms[sid] = t;
    final TermLink link;
    try {
      link = await TermLink.connect(port, token, dial: _dial);
    } catch (_) {
      if (identical(_terms[sid], t)) _terms.remove(sid);
      rethrow;
    }
    if (t.closed) {
      link.close();
      throw StateError('Session start cancelled');
    }
    t.link = link;
    // A view asked for while connecting goes out now.
    final v = t.view;
    if (v != null) _sendView(t, v);
    t.traffic = Timer.periodic(_trafficEvery, (_) {
      final screens = t.screens;
      t.screens = 0;
      emit(TrafficEvent(sid, link.takeBytes(), screens));
    });
    link.messages.listen((m) => _onMessage(t, m));
    unawaited(link.done.then((_) {
      // The words a dropped app session's link ends with: the lifecycle tries again by itself.
      if (!t.closed) _lost(t, 'connection closed');
    }));
  }

  void _lost(_Term t, String reason) {
    if (t.closed || t.disconnected) return;
    t.disconnected = true;
    t.traffic?.cancel();
    t.link?.close();
    _breakRound(t.sid, reason == 'session ended' || reason == noSuchTextTerminal ? termOver : linkGone);
    _endWaiting(t);
    emit(DisconnectedEvent(t.sid, reason));
  }

  void _onMessage(_Term t, TermOut m) {
    // Lines read before `session ended` (or the link going) can still be queued: the session is over for them.
    if (t.closed || t.disconnected) return;
    switch (m) {
      case TermPanes():
        t.panes = m.panes;
        if (_rounds[t.sid]?.pane case final to? when _over(t, to)) _breakRound(t.sid, termTabOver);
        final labels = tabLabels(m.panes);
        emit(WindowsEvent(t.sid, [
          for (final p in m.panes)
            RemoteWindow(
              id: p.number,
              parent: 0,
              kind: WindowKind.normal,
              title: labels[p.id] ?? p.command,
              rect: Rect.zero,
              titleBar: 0,
              resizable: false,
              focused: p.active,
              texture: null,
              visible: Rect.zero,
            ),
        ]));
        if (!t.ready) {
          t.ready = true;
          final cur = m.panes.where((p) => p.active).firstOrNull ?? m.panes.firstOrNull;
          emit(ReadyEvent(t.sid, cur?.command ?? ''));
        }
      case TermScreen():
        if (!m.more) t.screens++;
        final rev = t.model.apply(m);
        if (rev != null) t.link?.send(ackMsg(rev));
      case TermHistory():
        t.model.applyHistory(m);
        fetchHistory(t.sid);
      case TermError():
        // Ended, or gone while the link was down (the device has no such terminal on a reconnect).
        if (m.error == 'session ended' || m.error == noSuchTextTerminal) {
          _lost(t, m.error);
        } else {
          t.model.fail(m.error);
        }
      case TermHello():
        t.v = m.v;
      case TermClip():
        _programCopied(t, m);
      case TermPasted():
        if (t.pastes.isEmpty) return;
        t.pastes.removeFirst().done.complete(m.ok ? null : (m.error ?? pasteFailed));
        if (t.pastes.isNotEmpty) _sendPaste(t, t.pastes.first);
    }
  }

  /// OSC 52 (#11): a program's copy is the person's when its terminal is the one in use, and goes on this device's
  /// clipboard once all of it is in; else it is dropped, never kept for later. Over [maxPaste] bytes it is dropped.
  void _programCopied(_Term t, TermClip m) {
    if (t.clipBytes <= maxPaste) {
      t.clip.write(m.data);
      t.clipBytes += utf8.encode(m.data).length;
    }
    if (m.more) return;
    final text = t.clipBytes <= maxPaste ? t.clip.toString() : '';
    t.clip.clear();
    t.clipBytes = 0;
    if (text.isNotEmpty && t.sid == _clipInUse) unawaited(_writeClipboard(text).catchError((Object _) {}));
  }

  bool _live(_Term t) => t.link != null && !t.disconnected && !t.closed;

  /// The pane being viewed, when input can go to it now: connected, and the pane not exited.
  String? _target(_Term t) {
    final id = t.view?.pane;
    if (id == null || !_live(t)) return null;
    if (t.panes.any((p) => p.id == id && p.dead)) return null;
    return id;
  }

  /// [pane] has exited, or is not there (any more).
  bool _over(_Term t, String pane) => t.ready ? !t.panes.any((p) => p.id == pane && !p.dead) : false;

  /// The pane being viewed, whatever its state; null before there is one.
  String? paneInView(Object sid) => _terms[sid]?.view?.pane;

  /// Sends key names to [pane], by default the one being viewed; nothing (and nothing kept) when it has exited or the link
  /// is down.
  void sendKeys(Object sid, List<String> keys, {String? pane}) {
    final t = _terms[sid];
    if (t == null || keys.isEmpty) return;
    final to = pane == null ? _target(t) : (_live(t) && !_over(t, pane) ? pane : null);
    if (to != null) t.link!.sendLine(keysMsg(to, keys));
  }

  /// The Return after what the writing panel sent: into the pane that has the text, though another is in view by now.
  void returnAfterSend(Object sid) => sendKeys(sid, const ['Enter'], pane: _terms[sid]?.sentTo);

  /// Types literal [text] into the pane being viewed, like [sendKeys].
  void type(Object sid, String text) {
    final t = _terms[sid];
    final pane = t == null ? null : _target(t);
    if (pane == null || text.isEmpty) return;
    t!.link!.sendLine(typeMsg(pane, text));
  }

  /// Turns the wheel [lines] (positive: up) over cell ([x], [y]) of the pane being viewed, like [sendKeys]; a
  /// device older than proto 3 has no `wheel` and gets nothing.
  void wheel(Object sid, int x, int y, int lines) {
    final t = _terms[sid];
    final pane = t == null ? null : _target(t);
    if (pane == null || lines == 0 || t!.v < 3) return;
    t.link!.sendLine(wheelMsg(pane, x, y, lines));
  }

  /// 复位窗口 (SF-261211-03): the device puts the window of the pane being viewed at the top left of its screen and the
  /// standard size, then at the size this console views it at. Null when it went out; otherwise why not.
  String? reset(Object sid) {
    final t = _terms[sid];
    if (t == null || !_live(t)) return linkGone;
    if (t.v < 4) return termResetTooOld;
    final pane = _target(t);
    if (pane == null) return linkGone;
    t.link!.sendLine(resetMsg(pane));
    return null;
  }

  /// Only the keys the writing panel sends (macOS key codes); the modifiers are not used.
  @override
  void key(Object sid, int keyCode, int modifiers) {
    userInput(); // not through SessionPort's send: the app lock hears of it here
    final name = _keyNames[keyCode];
    if (name != null) sendKeys(sid, [name]);
  }

  /// Pastes [data] into [pane], by default the one being viewed now, even if another is viewed before it goes out. Null
  /// when it is in; otherwise why not. Pastes on one connection go one at a time, in order.
  Future<String?> paste(Object sid, String data, {bool enter = false, String? pane}) {
    if (utf8.encode(data).length > maxPaste) return Future.value(pasteTooLong);
    final t = _terms[sid];
    if (t == null || !_live(t)) return Future.value(linkGone);
    if (pane != null && _over(t, pane)) return Future.value(termTabOver);
    final to = pane ?? _target(t);
    if (to == null) return Future.value(pasteFailed);
    final p = _Paste(textMsgs(to, data, enter: enter));
    t.pastes.add(p);
    if (t.pastes.length == 1) _sendPaste(t, p);
    return p.done.future;
  }

  void _sendPaste(_Term t, _Paste p) {
    for (final l in p.lines) {
      t.link!.sendLine(l);
    }
  }

  /// What is on the clipboard, for [pasteRead]; `why` it cannot be had, or some of its files cannot. [coming]: files are being
  /// got, which can take long.
  Future<ClipboardRead> clipboard({void Function()? coming}) async {
    final source = _source;
    try {
      if (source != null) return (copy: await source.clipboard(coming: coming), why: null);
      final text = await clipboardText();
      return (copy: text == null || text.isEmpty ? null : SessionCopy('text', text: text), why: null);
    } on PickedPartly catch (e) {
      return (copy: e.paths.isEmpty ? null : SessionCopy('files', files: e.paths), why: e.why);
    } on CopyTooBig {
      return (copy: null, why: attachTooBig);
    } catch (_) {
      return (copy: null, why: attachFailed);
    }
  }

  /// The writing panel's ⌘V.
  @override
  Future<PasteResult> composerPaste(Object sid) {
    final h = _heldOf(sid), of = Object();
    return pasteRead(sid, clipboard(coming: () => _comes(h, of)), of: of);
  }

  /// What [read] gives, for the writing panel: text by W14, a long one as a block this port keeps until dropped; an image and
  /// files as attachments. A session that takes the place of [sid] meanwhile has them too. [of]: what it is called
  /// ([PasteResult.of]).
  Future<PasteResult> pasteRead(Object sid, Future<ClipboardRead> read, {Object? of}) async =>
      _called(of, await _pasteRead(_heldOf(sid), read, of));

  static PasteResult _called(Object? of, PasteResult r) =>
      PasteResult(text: r.text, blocks: r.blocks, status: r.status, of: of);

  Future<PasteResult> _pasteRead(_Held h, Future<ClipboardRead> read, Object? of) async {
    final (:copy, :why) = await read;
    if (copy == null && why != null) return PasteResult(status: why);
    try {
      switch (copy) {
        case SessionCopy(kind: 'text', :final text?) when text.isNotEmpty:
          return _pasteText(h, text);
        case SessionCopy(kind: 'image' || 'files') when !_takes(h):
          dropCopies(copy);
          return PasteResult(status: termNoText);
        case SessionCopy(kind: 'image', :final bytes?):
          if (bytes.length > maxAttach) return PasteResult(status: attachTooBig);
          return _chips(h, [await h.files.addImage(bytes, jpeg: copy.uti == 'public.jpeg')]);
        case SessionCopy(kind: 'files', files: final paths) when paths.isNotEmpty:
          return await _addGiven(h, paths, of, why);
        default:
          // Flutter alone reads text only: a clipboard without any is an image or files (or nothing), which the terminal
          // cannot take then. Said, so the paste does not look ignored.
          return PasteResult(status: _source == null ? termNoText : nothingToPaste);
      }
    } catch (_) {
      return PasteResult(status: attachFailed);
    }
  }

  PasteResult _pasteText(_Held h, String text) {
    if (pastesInline(text)) return PasteResult(text: text);
    final n = h.next();
    h.texts[n] = text;
    final lines = '\n'.allMatches(text).length + 1;
    return PasteResult(blocks: [
      BlockChip(n, embedNow.termSessionPortTextBlock(n, lines),
          kind: 'text', bytes: utf8.encode(text).length, text: text),
    ]);
  }

  /// Attachments can be had, and get to the terminal. On this device nothing is put.
  bool _takes(_Held? h) {
    final at = h?.at;
    return _source != null && at != null && (at.here || files != null);
  }

  /// What attachments can be picked from for [sid]; empty when it cannot take any.
  List<AttachKind> attachKinds(Object sid) => _takes(_held[sid]) ? _source!.kinds : const [];

  @override
  Future<PasteResult> composerAttach(Object sid) => composerAttachKind(sid, AttachKind.files);

  /// Lets the user pick attachments from [kind].
  Future<PasteResult> composerAttachKind(Object sid, AttachKind kind) async {
    final h = _held[sid], of = Object();
    if (h == null || !_takes(h)) return PasteResult(status: termNoAttach);
    try {
      try {
        return _called(of, await _addGiven(h, await _source!.pick(kind, coming: () => _comes(h, of)), of));
      } on PickedPartly catch (e) {
        return _called(of, await _addGiven(h, e.paths, of, e.why));
      }
    } catch (_) {
      return PasteResult(status: pickFailed, of: of);
    }
  }

  /// Files dropped on the terminal.
  Future<PasteResult> addDropped(Object sid, List<String> paths) async {
    final h = _held[sid], of = Object();
    return h != null && _takes(h) ? _called(of, await _add(h, paths, of)) : PasteResult(status: termNoAttach);
  }

  /// Files for the writing panel [h] are on their way, those of the paste, pick or drop [of]. It may have another session by
  /// now than the one that asked.
  void _comes(_Held h, Object? of) {
    for (final e in _held.entries) {
      if (identical(e.value, h)) emit(AttachComingEvent(e.key, of));
    }
  }

  Future<PasteResult> _add(_Held h, List<String> paths, Object? of) async {
    if (paths.isNotEmpty) _comes(h, of); // a big one, or one that is still in a cloud, takes its time
    final (:added, :refusal) = await h.files.addFiles(paths);
    return _chips(h, added, refusal);
  }

  /// Adds what the source gave; [why]: what it said about the rest.
  Future<PasteResult> _addGiven(_Held h, List<String> paths, Object? of, [String? why]) async {
    final PasteResult r;
    try {
      r = await _add(h, paths, of);
    } finally {
      _dropGiven(paths);
    }
    return why == null ? r : PasteResult(blocks: r.blocks, status: [?r.status, why].join('；'));
  }

  /// Deletes the files of [copy], which nobody takes, when the source made them for this.
  void dropCopies(SessionCopy? copy) => _dropGiven(copy?.files ?? const []);

  void _dropGiven(List<String> paths) {
    if (_source?.givesCopies != true) return;
    for (final p in paths) {
      try {
        File(p).parent.deleteSync(recursive: true);
      } on FileSystemException {
        // gone already
      }
    }
  }

  /// Those of [added] still held (the terminal may have gone meanwhile) as chips.
  PasteResult _chips(_Held h, List<Attachment> added, [String? refusal]) => PasteResult(blocks: [
        for (final a in added)
          if (h.files[a.n] != null)
            BlockChip(a.n, a.image ? embedNow.termSessionPortImageBlock(a.n) : '[${a.name}]',
                kind: a.image ? 'image' : 'file', bytes: a.bytes, name: a.name, path: a.staged),
      ], status: refusal);

  @override
  void composerDropBlock(Object sid, int block) {
    final h = _held[sid];
    h?.texts.remove(block);
    h?.files.drop(block);
  }

  /// The writing panel's send: its pieces joined in order into one paste (no Return: the after-send step is
  /// the session's). `sending` goes first; `done` when the paste is answered, all of it or none. Attachments are put on the
  /// device first, and the paste has their paths there.
  ///
  /// It goes into [pane], by default the one in view now, and so does the Return after it ([returnAfterSend]), whatever is
  /// looked at meanwhile. When that one is gone, nothing is pasted.
  @override
  void composerSend(Object sid, List<Map<String, Object>> pieces, {String? pane}) {
    userInput();
    emit(ComposerStateEvent(sid, sending: true));
    final t = _terms[sid], to = pane ?? (t == null ? null : _target(t));
    final h = _held[sid];
    final parts = <Object>[]; // texts and attachments
    String? missing;
    for (final p in pieces) {
      final text = p['text'], block = p['block'];
      final part = text is String ? text : (block is int ? h?.texts[block] ?? h?.files[block] : null);
      if (part == null) {
        missing = pasteFailed;
      } else {
        parts.add(part);
      }
    }
    void done(String? why) {
      if (why == null) t?.sentTo = to;
      emit(ComposerStateEvent(sid, sending: false, done: ComposerDone(why == null ? pieces.length : 0, why)));
    }

    if (missing != null) {
      done(missing);
      return;
    }
    if (parts.any((p) => p is Attachment)) {
      unawaited(_sendWith(sid, h!.at!, to, parts, done));
    } else {
      paste(sid, parts.join(), pane: to).then(done, onError: (Object _) => done(pasteFailed));
    }
  }

  /// Puts the attachments of [parts] that are not there yet, one after the other, then pastes it all into the pane [to].
  /// [done] hears once: null when it is in, otherwise why not, and then nothing was pasted.
  Future<void> _sendWith(Object sid, _At at, String? to, List<Object> parts, void Function(String? why) done) async {
    final t = _terms[sid];
    // What is already known to fail is not worth a transfer.
    if (!owns(sid) || (t != null && !_live(t))) return done(linkGone);
    if (t != null && to == null) return done(pasteFailed);
    if (t != null && _over(t, to!)) return done(termTabOver);
    if (utf8.encode(parts.whereType<String>().join()).length > maxPaste) return done(pasteTooLong);
    final attached = parts.whereType<Attachment>().toList();
    if (!at.here) {
      final r = _rounds[sid] = _Round(sid, to, done);
      String? why;
      for (final (i, a) in attached.indexed) {
        why = await _put(r, at, a, embedNow.termSessionPortSending(i + 1, attached.length, a.name));
        if (r.ended.isCompleted) return; // [_breakRound] said why
        if (why != null) break;
      }
      _rounds.remove(sid);
      _tell(r, null);
      if (why != null) return done(why);
    }
    final kept = {for (final a in attached) if (a.kept) a};
    final data = _joined([for (final p in parts) p is Attachment ? (path: quotedPath(at.here ? _pathHere(p) : p.remote!)) : p]);
    final why = await paste(sid, data, pane: to).onError((_, _) => pasteFailed);
    // Refused: the copies are not in the terminal after all, but for those of an earlier paste. A lost link does not tell.
    if (why != null && why != linkGone) {
      for (final a in attached) {
        a.kept = kept.contains(a);
      }
    }
    done(why);
  }

  /// Puts [a] unless it is there. Null when it is; otherwise why not, if [r] was not ended meanwhile.
  Future<String?> _put(_Round r, _At at, Attachment a, String label) async {
    if (a.remote != null) return null;
    _tell(r, label);
    // One that was given up may still get there: only its end tells.
    if (a.putting case final last?) await Future.any([last, r.ended.future]);
    if (a.remote != null || r.ended.isCompleted) return null;
    // However the last one ended, it may have got there.
    final p = r.put = files!.put(at.device, at.term, a.staged, again: a.putting != null, onProgress: (sent, size) {
      if (size > 0 && !r.ended.isCompleted) _tell(r, '$label ${sent * 100 ~/ size}%');
    });
    String? why;
    // Goes on when the round is ended: what gets there is never put again.
    Future<void> end() async {
      try {
        a.remote = await p.done;
      } catch (e) {
        why = e is FileError ? e.why : '';
      }
    }

    await Future.any([a.putting = end(), r.ended.future]);
    r.put = null;
    return why == null ? null : putWord(why!);
  }

  void _tell(_Round r, String? status) {
    if (r.status == status) return;
    r.status = status;
    emit(TransferStatusEvent(r.sid, status));
  }

  /// Ends the send of [sid] whose attachments are still on their way: nothing is pasted, and it did not go because of [why].
  void _breakRound(Object sid, String why) {
    final r = _rounds.remove(sid);
    if (r == null) return;
    r.ended.complete();
    r.put?.stop();
    _tell(r, null);
    r.done(why);
  }

  /// A paste that is out cannot be taken back: only the attachments on their way are.
  @override
  void cancelTransfer(Object sid, {int? id}) => _breakRound(sid, sendCancelled);

  /// The hub lost the link before this port noticed.
  @override
  void freeze(Object sid, String reason) => _breakRound(sid, linkGone);

  /// Where [a] is on this device: a file where it was picked while it is there, else the copy, which then stays.
  String _pathHere(Attachment a) {
    final origin = a.origin;
    if (origin != null && File(origin).existsSync()) return origin;
    a.kept = true;
    return a.staged;
  }

  static final _blank = RegExp(r'\s');

  /// Texts and paths as one text: a path has a blank on each side, unless there is whitespace or the end.
  static String _joined(List<Object> parts) {
    final out = StringBuffer();
    var last = ' ', afterPath = false;
    for (final p in parts) {
      final (text, isPath) = p is ({String path}) ? (p.path, true) : (p as String, false);
      if (text.isEmpty) continue;
      if ((isPath || afterPath) && !_blank.hasMatch(last) && !_blank.hasMatch(text[0])) out.write(' ');
      out.write(text);
      last = text[text.length - 1];
      afterPath = isPath;
    }
    return out.toString();
  }

  /// Shows pane [window] at [cols]x[rows]; with [fit] the host resizes its window to that size.
  /// The same parameters (fit included) are not sent twice on one connection.
  void view(Object sid, int window, int cols, int rows, {bool fit = false}) {
    final t = _terms[sid];
    if (t == null) return;
    final id = pane(sid, window)?.id ?? '%$window';
    final v = (pane: id, cols: cols, rows: rows, fit: fit);
    if (t.viewSent && t.view == v) return;
    t.view = v;
    if (t.link == null || t.disconnected) return;
    _sendView(t, v);
  }

  void _sendView(_Term t, ({String pane, int cols, int rows, bool fit}) v) {
    t.viewSent = true;
    lastCols = v.cols;
    lastRows = v.rows;
    t.model.expect(v.pane);
    t.link!.send(viewMsg(v.pane, v.cols, v.rows, fit: v.fit));
  }

  /// Sends the next history request the model wants, if any.
  void fetchHistory(Object sid) {
    final t = _terms[sid];
    if (t == null || t.disconnected || t.link == null) return;
    final pane = t.model.pane;
    if (pane == null) return;
    final w = t.model.wantHistory();
    if (w == null) return;
    t.link!.send(historyReq(pane, w.before, w.lines));
  }
}
