// The stage of a terminal session: draws the pane, asks for the size the stage can show (Z1), scrolls the
// history (H1, H2), selects and copies (C1–C5), opens links and files on a click (L1, session-resources spec §14)
// and, with focus, sends the keyboard (K1–K6).
// Fingers mean what they mean on the app picture (the shared recognizer); on an iPad they also pinch-zoom the
// grid, purely on B: bigger cells, panned and clipped. A never hears of the zoom (pinch-zoom spec §6).
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/physics.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';

import '../embed/direct_input.dart';
import '../embed/inline_bar.dart';
import '../embed/key_bar.dart' show sendLatchedLetter, termWire;
import '../embed/key_bar_keys.dart' show barKeys;
import '../embed/modifier_latch.dart';
import '../embed/panel_place.dart';
import '../embed/remote_session.dart';
import '../embed/touch_gestures.dart';
import '../embed/voice_key_gate.dart';
import '../embed/zoom_view.dart';
import '../l10n/words.dart';
import '../layout/layout_keys.dart';
import '../phone/widgets.dart' show phoneTap;
import '../platform_caps.dart';
import '../ui/keep_focus.dart';
import '../ui/main_state.dart';
import '../ui/scope_keys.dart';
import '../ui/tokens.dart';
import 'attach_source.dart' show FileDropTarget;
import 'end_term_dialog.dart';
import 'open_file.dart';
import 'sgr.dart' show TermLine;
import 'term_files.dart';
import 'term_keys.dart';
import 'term_layout.dart';
import 'term_model.dart';
import 'term_painter.dart';
import 'term_palette.dart';
import 'term_select.dart';
import 'term_session_port.dart';

/// The grid's font (D2, Z3's default size); no ligatures.
TextStyle termTextStyle(RappTokens t) => TextStyle(
      fontFamily: t.mono,
      fontFamilyFallback: t.monoFallback,
      fontSize: 14,
      color: t.text,
      fontFeatures: const [FontFeature.disable('liga'), FontFeature.disable('calt')],
    );

/// Test probe: every key event the terminal's own key handling is given, in order (the gate's flush included).
@visibleForTesting
void Function(KeyEvent e)? debugTermKeySeen;

const _viewPause = Duration(milliseconds: 300);
const _multiClick = Duration(milliseconds: 500);
const _multiClickSlop = 4.0;

/// From a click's lift to the opening of what it is on: a second click selects instead.
const _openWait = Duration(milliseconds: 300);
const _edgeEvery = Duration(milliseconds: 50);
const _noteFor = Duration(seconds: 3);
const _copiedFor = Duration(seconds: 1);

/// K6: how long a key or text may go without a new screen before the ellipsis shows.
const _echoWait = Duration(milliseconds: 300);

class TermStage extends StatefulWidget {
  const TermStage({
    super.key,
    required this.state,
    required this.session,
    required this.port,
    this.frozen = false,
    this.keyboard = 0,
    this.fit,
    this.asleep = false,
    this.onWake,
    this.widthFit = false,
    this.cover = 0,
    this.phoneEnter,
  });

  final MainState state;
  final RemoteSession session;
  final TermSessionPort port;

  /// A network drop: the picture stays for reading and copying, but no input goes out.
  final bool frozen;

  /// How far the soft keyboard reaches up over the stage's bottom: a zoomed grid can go up over it, and a drag
  /// past its top edge scrolls.
  final double keyboard;

  /// Overrides `prefs.termFit` for what this view asks of the window (null: follow the pref). The phone passes false.
  final bool? fit;

  /// A layout cell that is not the focus: the first press only calls [onWake], no selection starts. Wheel and
  /// hover go through as usual (D16).
  final bool asleep;
  final VoidCallback? onWake;

  /// The phone (7d): with [fit] false, the grid is drawn at the font that fills the stage's width (taller than the
  /// stage is fine), and slid up so the cursor row stays above what covers the bottom. A is never asked to resize.
  final bool widthFit;

  /// The phone (8d): how far up from the stage's bottom its own controls cover (the reply stack, the text area); the
  /// cursor row is kept above it as it is kept above the soft keyboard.
  final double cover;

  /// The phone: see [openTarget].
  final void Function(String key)? phoneEnter;

  @override
  State<TermStage> createState() => _TermStageState();
}

typedef _View = ({int window, int cols, int rows, bool fit});

class _TermStageState extends State<TermStage> with SingleTickerProviderStateMixin implements TouchSink, FileDropTarget {
  final _focus = FocusNode(debugLabel: 'term-stage');
  final _cache = TermRowCache();
  TermModel? _model;

  /// Bumped for every change to what is painted.
  int _ver = 0;

  RappTokens? _tokens;

  /// What the palette and the metrics were made from: the app rebuilds its theme (fresh, equal tokens) on
  /// every MainState change, so they are compared by value, not identity.
  Object? _lookKey;
  late TermPalette _palette;

  /// The metrics at the base size: they set the columns and rows the stage asks for.
  late TermMetrics _metrics;

  /// The metrics the grid is drawn with: the font at the size that fits the pane to the stage. Hit-testing
  /// and scrolling use them too.
  late TermMetrics _drawn;

  /// [_drawn] times the zoom: what the grid is drawn, hit-tested and scrolled with (at z 1, [_drawn] itself).
  late TermMetrics _zoomed;
  TermMetrics? _zoomedFrom;
  double _zoomedZ = 1;

  /// From the last layout: the stage's size, the grid at z 1 ([_drawn]'s cells from the stage's top left), and
  /// where the zoom puts it on the stage.
  Size _stage = Size.zero;
  Rect _fit = Rect.zero;
  Rect _zfit = Rect.zero;

  /// The shown pane's zoom (its session keeps one per window); null before the session has a pane.
  ZoomView? _zoom;
  int? _zoomWindow;

  /// Touch: fingers turned into presses, drags, scrolls and the zoom's pans and pinches (T1–T8).
  late final _touch = TouchGestures(sink: this, zoom: () => _zoom?.z ?? 1, inside: (_) => true, zoomable: pinchZoom);

  /// Metrics measured at other font sizes since the look last changed: measuring on every build is too slow.
  final _sized = <double, TermMetrics>{};
  double _dpr = 1;

  // Size (Z1).
  int _cols = 0, _rows = 0;
  bool _viewQueued = false;
  _View? _sent, _pending;
  Timer? _viewTimer;

  // Trackpad fling (H1).
  late final Ticker _fling;
  FrictionSimulation? _sim;
  VelocityTracker? _velocity;

  /// A fling in the alternate screen runs from a virtual 0: how far it has gone so far, in rows.
  bool _flingAlt = false;
  double _flingAt = 0;

  // The wheel to a full-screen program (alternate screen): rows not yet a whole line, whole lines not yet sent
  // (one `wheel` a frame at most), and the cell they turn over.
  bool _wasAlt = false;
  double _wheelAcc = 0;
  int _wheelLines = 0;
  TermPoint? _wheelAt;
  bool _wheelQueued = false;

  // Selection (C1).
  TermSelection? _sel;
  TermPoint? _anchor;
  // The model was reading history as of the last update, and its history generation when reading began.
  bool _wasReading = false;
  int? _readGen;
  int _clicks = 0;
  Duration? _lastClick;
  Offset _lastClickAt = Offset.zero;
  int? _dragPointer;
  bool _dragBlock = false;
  Offset _dragAt = Offset.zero;

  /// The drag's top and bottom edges (C1): past them the drag scrolls.
  double _edgeTop = 0, _edgeBottom = 0;
  Timer? _edgeTimer;
  bool _copied = false;
  Timer? _copiedTimer;

  /// C is still down from a Ctrl+C that copied (Windows): its repeats are part of that press, never an interrupt.
  bool _copyHeld = false;
  TermSelection? _countedSel;
  int _count = 0;

  // Links (L1): urls, and the files the session's device found on its screen.
  TermFiles? _files;
  FileOpener? _opener;
  List<LinkSpan> _links = const [];
  int _linksVer = -1;
  Offset? _hover;
  bool _hand = false;

  /// The latest pointer to land and what was under it then: a finger's press comes later, and the screen may be another
  /// one by that time.
  ({int pointer, TermTarget? target})? _landed;

  /// What the press that is down opens when it lifts as a click; null once it is no click.
  TermTarget? _click;
  Timer? _openTimer;

  String? _note;
  Timer? _noteTimer;

  // Files are held over the stage or its writing panel.
  bool _dropOver = false;

  // Focus asked for by MainState (`termFocusTick`).
  int _focusSeen = 0;

  // The writing panel was open at the last composer change ([_onComposer]).
  bool _panelWasOpen = false;

  // K6: the screen when the latest input went out; null when not waiting for one.
  List<TermLine>? _echoFrom;
  Timer? _echoTimer;
  bool _waiting = false;

  bool get _mac => defaultTargetPlatform == TargetPlatform.macOS;

  // Hold-to-talk hotkey (macOS): the same gate the app picture uses; off macOS it never runs.
  final _gate = VoiceKeyGate();
  final _gateClock = Stopwatch()..start();
  KeyEvent? _gateHeld;
  Timer? _gateTimer;
  int _gateArmedAt = 0;
  StreamSubscription<Object>? _voiceEnds;

  /// A hotkey press may start voice now: macOS or Linux, a voice engine, the panel allowed (open or not), and the
  /// stage has the keyboard.
  bool get _voiceReady =>
      (_mac || defaultTargetPlatform == TargetPlatform.linux || defaultTargetPlatform == TargetPlatform.windows) &&
      widget.state.voice != null &&
      widget.session.composerAllowed &&
      _focus.hasFocus;

  bool get _gateOn =>
      (_mac || defaultTargetPlatform == TargetPlatform.linux || defaultTargetPlatform == TargetPlatform.windows) &&
      widget.state.voice != null;

  @override
  void initState() {
    super.initState();
    _fling = createTicker(_tick);
    widget.session.addListener(_onSession);
    _panelWasOpen = widget.session.composer.open;
    widget.session.composer.addListener(_onComposer);
    widget.session.termCopy = _copy;
    widget.session.termTakesKey = _takesKey;
    widget.session.termFocused = _hasKeys;
    widget.session.termCommand = _command;
    widget.session.termPage = _page;
    widget.session.termSent = _sentInput;
    widget.session.termDirect = _direct;
    widget.session.termDrop = this;
    widget.session.barAnchor = _barAnchor;
    _focus.addListener(_onFocus);
    _focusSeen = widget.state.termFocusTick;
    widget.state.addListener(_onState);
    _listenVoiceEnds();
    _bind();
    _bindFiles();
    _bindZoom();
    _focusIfWanted();
  }

  @override
  void didUpdateWidget(TermStage old) {
    super.didUpdateWidget(old);
    if (!identical(old.state, widget.state)) {
      old.state.removeListener(_onState);
      widget.state.addListener(_onState);
      _focusSeen = widget.state.termFocusTick;
      _listenVoiceEnds();
    }
    if (!identical(old.session, widget.session)) {
      old.session.removeListener(_onSession);
      widget.session.addListener(_onSession);
      old.session.composer.removeListener(_onComposer);
      _panelWasOpen = widget.session.composer.open;
      widget.session.composer.addListener(_onComposer);
      if (old.session.termCopy == _copy) old.session.termCopy = null;
      widget.session.termCopy = _copy;
      if (old.session.termTakesKey == _takesKey) old.session.termTakesKey = null;
      widget.session.termTakesKey = _takesKey;
      if (old.session.termFocused == _hasKeys) old.session.termFocused = null;
      widget.session.termFocused = _hasKeys;
      if (old.session.termCommand == _command) old.session.termCommand = null;
      widget.session.termCommand = _command;
      if (old.session.termPage == _page) old.session.termPage = null;
      widget.session.termPage = _page;
      if (old.session.termSent == _sentInput) old.session.termSent = null;
      widget.session.termSent = _sentInput;
      if (old.session.termDirect == _direct) old.session.termDirect = null;
      widget.session.termDirect = _direct;
      if (old.session.termDrop == this) old.session.termDrop = null;
      widget.session.termDrop = this;
      if (old.session.barAnchor == _barAnchor) old.session.barAnchor = null;
      widget.session.barAnchor = _barAnchor;
      if (_focus.hasFocus) {
        widget.state.termKeys(old.session, false);
        widget.state.termKeys(widget.session, true);
      }
      _focusIfWanted();
      // The element is reused for another session: a hold of the hotkey was on the old one, and ends there with its
      // words kept. A reconnect's new session is the same terminal (one record): the hold goes on, and its release
      // comes with the new sid, which the voice button takes as its own (voice-keep).
      if (!widget.state.sameSession(old.session.sid, widget.session.sid)) {
        _gateTimer?.cancel();
        _gateHeld = null;
        final phase = userPhase(VoiceGateInput.resign, _gate.handle(VoiceGateInput.resign, ms: _gateMs, ready: false).voice);
        if (phase != null) widget.state.voiceKey(old.session.sid, phase);
      }
    }
    if (!identical(old.session, widget.session) || !identical(old.port, widget.port)) {
      _sent = null;
      _bind();
    }
    if (!identical(old.session, widget.session)) _bindZoom(force: true);
    _bindFiles();
    if (old.frozen && !widget.frozen) _keptTold = false;
    if (!old.frozen && widget.frozen) {
      // Gestures in flight at the drop end here.
      _touch.reset();
      _release(_dragPointer);
    }
  }

  @override
  void dispose() {
    widget.session.removeListener(_onSession);
    widget.session.composer.removeListener(_onComposer);
    if (widget.session.termCopy == _copy) widget.session.termCopy = null;
    if (widget.session.termTakesKey == _takesKey) widget.session.termTakesKey = null;
    if (widget.session.termFocused == _hasKeys) widget.session.termFocused = null;
    if (widget.session.termCommand == _command) widget.session.termCommand = null;
    if (widget.session.termPage == _page) widget.session.termPage = null;
    if (widget.session.termSent == _sentInput) widget.session.termSent = null;
    if (widget.session.termDirect == _direct) widget.session.termDirect = null;
    if (widget.session.termDrop == this) widget.session.termDrop = null;
    if (widget.session.barAnchor == _barAnchor) widget.session.barAnchor = null;
    if (_focus.hasFocus) widget.state.termKeys(widget.session, false);
    widget.state.removeListener(_onState);
    _voiceEnds?.cancel();
    _gateTimer?.cancel();
    _unbind();
    _files?.removeListener(_onFiles);
    _dropOpen();
    _zoom?.removeListener(_onZoom);
    _touch.dispose();
    _fling.dispose();
    _focus.dispose();
    _cache.dispose();
    for (final t in [_viewTimer, _edgeTimer, _copiedTimer, _noteTimer, _echoTimer]) {
      t?.cancel();
    }
    super.dispose();
  }

  // ---- model ----

  void _bind() {
    final m = widget.port.model(widget.session.sid);
    if (identical(m, _model)) return;
    _unbind();
    _dropOpen();
    _model = m;
    _ver++;
    _sel = null;
    _anchor = null;
    _wasReading = m?.reading ?? false;
    _readGen = m?.hgen;
    // A fling, and wheel not yet sent, were the old model's screen's: never the new one's.
    _wasAlt = m?.alt ?? false;
    _stopFling();
    _dropWheel();
    _wheelAt = null;
    _endWait();
    // The port drops a view for a session it has no model of yet: send again now there is one.
    _sent = null;
    if (m != null) {
      m.addListener(_onModel);
      m.onShift = _onShift;
      _takeNote(m);
    }
  }

  void _unbind() {
    final m = _model;
    if (m == null) return;
    m.removeListener(_onModel);
    if (m.onShift == _onShift) m.onShift = null;
    _model = null;
  }

  /// The window or the model may have changed: build again to send the view.
  void _onSession() => setState(() {
        _bind();
        _bindZoom();
      });

  /// Follows the shown pane's zoom; [force]: the session changed, so its zooms are other ones.
  void _bindZoom({bool force = false}) {
    final win = widget.session.currentWindow;
    if (!force && win == _zoomWindow) return;
    // A press held back belongs to the pane it landed on; never press another.
    _touch.dropPending();
    _dropOpen();
    _zoom?.removeListener(_onZoom);
    _zoomWindow = win;
    _zoom = win == null ? null : (widget.session.zoomOf(win)..addListener(_onZoom));
  }

  /// Follows the files of the session and who opens them; true when one of them is another now.
  bool _bindFiles() {
    final sid = widget.session.sid;
    final files = widget.state.termFilesOf(sid), opener = widget.state.fileOpenerOf(sid);
    if (identical(files, _files) && identical(opener, _opener)) return false;
    if (!identical(files, _files)) {
      _files?.removeListener(_onFiles);
      _files = files?..addListener(_onFiles);
      _ver++;
    }
    _opener = opener;
    return true;
  }

  void _onFiles() => setState(() => _ver++);

  /// Laid out again: a pan only moves the grid, a new z brings new metrics (and so a repaint) with it.
  void _onZoom() {
    if (mounted) setState(() {});
  }

  void _onShift(int d) {
    final m = _model, s = _sel, a = _anchor;
    if (m == null) return;
    if (s != null) _sel = shifted(s, d, m.lineAt);
    if (a != null) _anchor = TermPoint(a.y - d, a.x);
  }

  void _onModel() {
    final m = _model!;
    if (m.reading && !_wasReading) _readGen = m.hgen;
    // Back from reading history the device cleared meanwhile: the rows read are gone and no onShift says where the
    // selection's rows went, so it goes too (a row that happens to read the same is another line).
    if (!m.reading && _wasReading && m.hgen != _readGen) {
      _sel = null;
      _anchor = null;
    }
    _wasReading = m.reading;
    final s = _sel;
    // A refresh keeps the selection unless one of its rows changed (C4).
    if (s != null) _sel = shifted(s, 0, m.lineAt);
    // Into or out of the alternate screen: a fling (and wheel not yet sent) was the other screen's. A new screen of
    // the same one keeps a full-screen program's fling going.
    if (m.alt != _wasAlt) {
      _wasAlt = m.alt;
      _stopFling();
      _dropWheel();
    }
    // K6: a new screen came; whatever it shows, the input is no longer unanswered.
    if (_echoFrom != null && !identical(m.screen, _echoFrom)) _endWait();
    _takeNote(m);
    widget.port.fetchHistory(widget.session.sid);
    setState(() => _ver++);
  }

  void _takeNote(TermModel m) {
    final n = m.note;
    if (n == null) return;
    // Taken, so the same error coming again shows again.
    m.note = null;
    _showNote(n);
  }

  void _showNote(String n) {
    _note = n;
    _noteTimer?.cancel();
    _noteTimer = Timer(_noteFor, () {
      if (mounted) setState(() => _note = null);
    });
  }

  bool _hasKeys() => _focus.hasFocus;

  /// The stage has the keyboard and [e] is the terminal's: not the voice hotkey's own down, nor any key while a
  /// hotkey hold runs or has been decided (Esc, Tab and the rest stay the hold's until the hotkey's up, §5.6). The
  /// key bar's 打字后自动收起 asks, through [RemoteSession.termTakesKey], before [_onKey] feeds the gate.
  bool _takesKey(KeyEvent e) {
    if (!_focus.hasFocus) return false;
    if (!_gateOn) return true;
    final code = macKeyCode(e.physicalKey);
    if (code == null) return true;
    _syncHotkey();
    return !_gate.keeps(code, macFlags(HardwareKeyboard.instance), repeat: e is KeyRepeatEvent, ready: _voiceReady);
  }

  /// The writing panel closed (sent with 「直接回车且隐藏」, Esc, back): the keys come back here, the way a picture
  /// takes them back, unless the caret went somewhere else meanwhile (another field holds it) or 直打 holds the soft
  /// keyboard. Without this a hardware keyboard typed into nothing until the terminal was tapped.
  void _onComposer() {
    final c = widget.session.composer;
    final closed = _panelWasOpen && !c.open;
    _panelWasOpen = c.open;
    if (!closed) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || widget.session.composer.open) return;
      final p = FocusManager.instance.primaryFocus;
      if (p == null || p is FocusScopeNode) _takeFocus();
    });
  }

  void _onFocus() {
    // Losing the keyboard interrupts a hold (R7).
    if (!_focus.hasFocus && _gateOn) _gateFeed(VoiceGateInput.resign);
    final on = _focus.hasFocus;
    widget.state.termKeys(widget.session, on);
    if (on) {
      // The keys came back to the terminal (a click on it): its bar folds, the words stay (inline-ime §4.2).
      final c = widget.session.composer;
      if (c.barShown) c.collapse();
      if (!_mac) widget.state.refreshLocalAscii();
    }
    setState(() => _ver++);
  }

  // ---- 就地写作条 (inline-ime spec) ----

  /// The cursor cell in window coordinates, and the terminal's right edge: where the bar goes (§4.1). Reading history,
  /// the cursor row is off the view: the last row in view instead.
  BarAnchor? _barAnchor() {
    final m = _model;
    final box = mounted ? context.findRenderObject() : null;
    if (m == null || box is! RenderBox || !box.hasSize || m.screen.isEmpty) return null;
    final cw = _zoomed.cellW, ch = _zoomed.cellH;
    final rowTop = _zfit.top + (m.cy + m.offset) * ch;
    final double top = rowTop.clamp(0.0, math.max(0.0, _stage.height - ch));
    final double left = (_zfit.left + m.cx * cw).clamp(0.0, math.max(0.0, _stage.width - cw));
    final right = math.min(_zfit.left + m.cols * cw, _stage.width);
    final cell = Rect.fromLTWH(left, top, cw, ch);
    return BarAtCell(
        Rect.fromPoints(box.localToGlobal(cell.topLeft), box.localToGlobal(cell.bottomRight)),
        right: box.localToGlobal(Offset(right, top)).dx);
  }

  static final _controlKeys = {
    LogicalKeyboardKey.enter, LogicalKeyboardKey.numpadEnter, LogicalKeyboardKey.tab, LogicalKeyboardKey.backspace,
    LogicalKeyboardKey.delete, LogicalKeyboardKey.escape, LogicalKeyboardKey.arrowUp, LogicalKeyboardKey.arrowDown,
    LogicalKeyboardKey.arrowLeft, LogicalKeyboardKey.arrowRight, LogicalKeyboardKey.home, LogicalKeyboardKey.end,
    LogicalKeyboardKey.pageUp, LogicalKeyboardKey.pageDown, LogicalKeyboardKey.insert, //
    LogicalKeyboardKey.f1, LogicalKeyboardKey.f2, LogicalKeyboardKey.f3, LogicalKeyboardKey.f4, LogicalKeyboardKey.f5,
    LogicalKeyboardKey.f6, LogicalKeyboardKey.f7, LogicalKeyboardKey.f8, LogicalKeyboardKey.f9, LogicalKeyboardKey.f10,
    LogicalKeyboardKey.f11, LogicalKeyboardKey.f12,
  };

  static final _modifierKeys = {
    LogicalKeyboardKey.shiftLeft, LogicalKeyboardKey.shiftRight, LogicalKeyboardKey.controlLeft,
    LogicalKeyboardKey.controlRight, LogicalKeyboardKey.altLeft, LogicalKeyboardKey.altRight,
    LogicalKeyboardKey.metaLeft, LogicalKeyboardKey.metaRight, LogicalKeyboardKey.capsLock, LogicalKeyboardKey.fn,
  };

  /// INLINE-BAR. Where [e] goes by the inline-ime rules (§4.3), where this stage decides them itself: off macOS (there the runner
  /// holds the opening key before Flutter sees it). Alt counts as a chord: a terminal's Alt-letter is a key.
  KeyWay _keyWay(KeyEvent e) {
    final k = HardwareKeyboard.instance;
    final rs = widget.session;
    return keyWay(
      barFocused: false,
      remoteIme: rs.remoteIme,
      commandOrControl: k.isControlPressed || k.isMetaPressed || k.isAltPressed,
      controlKey: _controlKeys.contains(e.logicalKey),
      modifierOnly: _modifierKeys.contains(e.logicalKey),
      character: e.character,
      localAscii: widget.state.localAscii,
      repeat: e is KeyRepeatEvent,
      allowed: widget.state.barAllowed(rs) && _canInput && !widget.frozen && rs.keyLatch.flags == 0,
      choice: rs.profile.chinese,
    );
  }

  // ---- hold-to-talk hotkey ----

  void _listenVoiceEnds() {
    _voiceEnds?.cancel();
    _voiceEnds = widget.state.voiceEnds.listen((sid) {
      if (sid == widget.session.sid) _gateFeed(VoiceGateInput.ended);
    });
  }

  int get _gateMs => _gateClock.elapsedMilliseconds;

  /// The gate takes the hotkey setting. A change mid-hold (关, 恢复默认 or a new key recorded) starts the gate
  /// over: the old key's hold timer and held down go, and a recording on it is cancelled.
  void _syncHotkey() {
    final h = widget.state.prefs.voiceHotkey;
    if (h == _gate.hotkey) return;
    _gateTimer?.cancel();
    _gateHeld = null;
    // Not the user's 取消: what was said stays.
    if (_gate.setHotkey(h).voice != null) widget.state.voiceKey(widget.session.sid, VoiceKeyPhase.interrupt);
  }

  /// Feeds [i] to the gate and does what it says except passing the event on: the held hotkey down goes to the
  /// terminal first (flush), a pending hotkey arms the hold timer, a phase goes to MainState. Returns the step.
  VoiceGateStep _gateFeed(VoiceGateInput i, {KeyEvent? event, int? ms}) {
    final step = _gate.handle(i, ms: ms ?? _gateMs, ready: _voiceReady);
    if (step.flush) {
      final held = _gateHeld;
      _gateHeld = null;
      _gateTimer?.cancel();
      if (held != null) _termKey(_focus, held);
    }
    if (step.arm && event != null) {
      _gateHeld = event;
      _gateArmedAt = ms ?? _gateMs;
      _gateTimer?.cancel();
      _gateTimer = Timer(Duration(milliseconds: (VoiceKeyGate.holdDelay * 1000).round()), () {
        // The timer is the hold: never earlier than the gate's own delay, whatever the wall clock says.
        final at = math.max(_gateMs, _gateArmedAt + (VoiceKeyGate.holdDelay * 1000).round() + 1);
        _gateFeed(VoiceGateInput.elapsed, ms: at);
      });
    }
    // Only the user's Esc drops the words: losing the keyboard, a click, keeps them (voice-keep).
    final phase = userPhase(i, step.voice);
    if (phase != null) {
      if (phase == VoiceKeyPhase.start) _gateHeld = null;
      widget.state.voiceKey(widget.session.sid, phase);
    }
    return step;
  }

  // ---- focus ----

  /// MainState asked for the keys to come here (`focusPicture`, a terminal opened or switched to).
  void _onState() {
    _syncHotkey();
    final files = _bindFiles();
    if (files || _wantFit != (_sent?.fit ?? _wantFit)) setState(() {});
    final tick = widget.state.termFocusTick;
    if (tick == _focusSeen) return;
    _focusSeen = tick;
    _focusIfWanted();
  }

  /// After the frame: the writing panel's editor lets go of the caret first (`composerKey`).
  void _focusIfWanted() {
    if (widget.state.termFocusSid != widget.session.sid) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && widget.state.termFocusSid == widget.session.sid) _takeFocus();
    });
  }

  /// Not while 直打 holds the soft keyboard on its catcher: a tap here must not take the focus off it.
  void _takeFocus() {
    if (!widget.asleep && !widget.session.composer.direct) _focus.requestFocus();
  }

  // ---- size (Z1) ----

  void _queueView(int cols, int rows) {
    _cols = cols;
    _rows = rows;
    if (_viewQueued) return;
    _viewQueued = true;
    SchedulerBinding.instance.addPostFrameCallback((_) => _flushView());
  }

  bool get _wantFit => widget.fit ?? widget.state.prefs.termFit;

  void _flushView() {
    _viewQueued = false;
    if (!mounted) return;
    final win = widget.session.currentWindow;
    if (win == null || _model == null) return;
    final v = (window: win, cols: _cols, rows: _rows, fit: _wantFit);
    final sent = _sent;
    if (v == sent) {
      _viewTimer?.cancel();
      _pending = null;
      return;
    }
    // The first view of a pane, and a change of fit, go at once; a new size waits until the stage stops changing.
    if (sent == null || sent.window != win || sent.fit != v.fit) {
      _viewTimer?.cancel();
      _pending = null;
      _sendView(v);
      return;
    }
    if (v == _pending) return;
    _pending = v;
    _viewTimer?.cancel();
    _viewTimer = Timer(_viewPause, () {
      final p = _pending;
      _pending = null;
      if (p != null && mounted && p.window == widget.session.currentWindow) _sendView(p);
    });
  }

  void _sendView(_View v) {
    _sent = v;
    widget.port.view(widget.session.sid, v.window, v.cols, v.rows, fit: v.fit);
  }

  // ---- scrolling (H1, H2) ----

  /// [rows] down (positive: back into history, as fingers moving down). In the alternate screen there is no
  /// history here: the rows turn the program's wheel over the cell under [at] (stage coordinates; a fling keeps the
  /// last one).
  void _scroll(double rows, {Offset? at}) {
    final m = _model;
    if (m == null || m.screen.isEmpty || rows == 0 || !rows.isFinite) return;
    _dropOpen();
    if (!m.alt) return m.scrollBy(rows);
    if (at != null) _wheelAt = _wheelCell(at) ?? _wheelAt;
    _wheelAcc += rows;
    // A hair off a whole row (2.5 rows of pixels over the cell height) still counts as that row.
    final whole = (_wheelAcc + (_wheelAcc < 0 ? -1e-6 : 1e-6)).truncate();
    _wheelAcc -= whole;
    _wheelLines += whole;
    if (_wheelLines == 0 || _wheelQueued) return;
    _wheelQueued = true;
    SchedulerBinding.instance.addPostFrameCallback((_) => _flushWheel());
    SchedulerBinding.instance.scheduleFrame();
  }

  /// The frame's whole lines go out as one `wheel`.
  void _flushWheel() {
    _wheelQueued = false;
    final n = _wheelLines, at = _wheelAt;
    _wheelLines = 0;
    if (!mounted || n == 0 || at == null || widget.frozen || _model?.alt != true) return;
    widget.port.wheel(widget.session.sid, at.x, at.y, n);
  }

  void _dropWheel() {
    _wheelAcc = 0;
    _wheelLines = 0;
  }

  /// The screen cell under [local] (stage coordinates), as [_cellAt] but clamped into the screen, never history.
  TermPoint? _wheelCell(Offset local) {
    final m = _model, c = _zoomed;
    if (m == null || m.screen.isEmpty || c.cellW <= 0 || c.cellH <= 0) return null;
    final at = local - _zfit.topLeft;
    final int y = (at.dy / c.cellH).floor().clamp(0, math.max(0, m.rows - 1));
    final int x = (at.dx / c.cellW).floor().clamp(0, math.max(0, m.cols - 1));
    return TermPoint(y, x);
  }

  void _toBottom() {
    _dropOpen();
    _model?.toBottom();
  }

  /// The key bar's PgUp / PgDn ([RemoteSession.termPage]): the rows seen less one, so a line carries over. The
  /// alternate screen (a full-screen program) has no history here: false, the key is the program's.
  bool _page(bool up) {
    final m = _model;
    if (m == null || m.alt || m.screen.isEmpty) return false;
    _stopFling();
    final rows = math.max(1, math.min(_rowsSeen(), m.screen.length) - 1);
    _scroll(up ? rows.toDouble() : -rows.toDouble());
    return true;
  }

  /// How many grid rows can be read: not those under the soft keyboard or off a zoomed view, nor those under the
  /// floating input block when its top is in the lower half of the rest (it floats over the stage, which never
  /// moves; higher up, the user reads below it).
  int _rowsSeen() {
    final ch = _zoomed.cellH;
    if (ch <= 0 || _zfit.isEmpty) return 1 << 30;
    var grid = _zfit.intersect(Rect.fromLTWH(0, 0, _stage.width, _stage.height - widget.keyboard));
    final block = panelPlaceOf(widget.session).value;
    if (grid.height > 0 && block != null && block.top > grid.center.dy && block.top < grid.bottom &&
        block.left < grid.right && block.right > grid.left) {
      grid = Rect.fromLTRB(grid.left, grid.top, grid.right, block.top);
    }
    return grid.height <= 0 ? 1 : (grid.height / ch + 1e-6).floor();
  }

  void _onSignal(PointerSignalEvent e) {
    if (e is! PointerScrollEvent) return;
    if (_gateOn) _gateFeed(VoiceGateInput.scroll);
    GestureBinding.instance.pointerSignalResolver.register(e, (ev) {
      _stopFling();
      _scroll(-(ev as PointerScrollEvent).scrollDelta.dy / _zoomed.cellH, at: ev.localPosition);
    });
  }

  // A trackpad's pinch is the recognizer's (the zoom); its pan scrolls, as ever.
  void _onPanStart(PointerPanZoomStartEvent e) {
    _stopFling();
    _wheelAcc = 0;
    _touch.panZoomStart(e);
    _velocity = VelocityTracker.withKind(PointerDeviceKind.trackpad);
  }

  void _onPanUpdate(PointerPanZoomUpdateEvent e) {
    _touch.panZoomUpdate(e);
    _velocity?.addPosition(e.timeStamp, e.pan);
    _scroll(e.panDelta.dy / _zoomed.cellH, at: e.localPosition);
  }

  void _onPanEnd(PointerPanZoomEndEvent e) {
    _touch.panZoomEnd(e);
    final vt = _velocity;
    _velocity = null;
    if (vt != null) _flingFrom(vt.getVelocity().pixelsPerSecond.dy);
  }

  /// A trackpad pan or a two-finger scroll let go at [dy] px/s: the history (in the alternate screen, the
  /// program's wheel) keeps scrolling and slows down.
  void _flingFrom(double dy) {
    final m = _model;
    if (m == null) return;
    final v = dy / _zoomed.cellH;
    if (v.abs() < 1 || !v.isFinite) return;
    _stopFling();
    _flingAlt = m.alt;
    _flingAt = 0;
    _sim = FrictionSimulation(0.135, _flingAlt ? 0 : m.offset, v);
    _fling.start();
  }

  void _tick(Duration elapsed) {
    final m = _model, sim = _sim;
    if (m == null || sim == null) return _stopFling();
    final t = elapsed.inMicroseconds / Duration.microsecondsPerSecond;
    if (_flingAlt) {
      // Out of the alternate screen: the history is not this fling's.
      if (!m.alt) return _stopFling();
      // No history to hit an end of: the program's wheel turns until the fling is spent.
      final x = sim.x(t);
      _scroll(x - _flingAt);
      _flingAt = x;
      if (sim.isDone(t)) _stopFling();
      return;
    }
    final before = m.offset;
    _scroll(sim.x(t) - before);
    final stuck = m.offset == before && (m.offset == 0 || m.offset >= m.scrollMax);
    if (sim.isDone(t) || stuck) _stopFling();
  }

  void _stopFling() {
    _sim = null;
    if (_fling.isActive) _fling.stop();
  }

  // ---- selection (C1–C5) ----

  /// The cell under [local] (stage coordinates), clamped into the rows in view.
  TermPoint? _cellAt(Offset local) {
    final m = _model, c = _zoomed;
    if (m == null || m.screen.isEmpty || c.cellW <= 0 || c.cellH <= 0) return null;
    final at = local - _zfit.topLeft;
    final top = (-m.offset).floor();
    final int y = (at.dy / c.cellH - m.offset).floor().clamp(top, math.max(top, m.rows - 1));
    final int x = (at.dx / c.cellW).floor().clamp(0, math.max(0, m.cols - 1));
    return TermPoint(y, x);
  }

  void _setSel(TermSelection? s) {
    _sel = s;
    _copied = false;
  }

  bool get _linkKey => _mac ? HardwareKeyboard.instance.isMetaPressed : HardwareKeyboard.instance.isControlPressed;

  /// What a click at [local] (stage coordinates) opens. Only on the words themselves: [_cellAt] gives the nearest cell
  /// for a point off the grid.
  TermTarget? _targetAt(Offset local) {
    final p = _cellAt(local);
    if (p == null || !_zfit.contains(local)) return null;
    for (final l in _links) {
      if (l.y == p.y && p.x >= l.x0 && p.x < l.x1) return l.target;
    }
    return null;
  }

  void _open(TermTarget target) => openTarget(context, target, _opener, phoneEnter: widget.phoneEnter);

  /// The click, down or just lifted, opens nothing any more.
  void _dropOpen() {
    _click = null;
    _openTimer?.cancel();
    _openTimer = null;
  }

  int? _wakePointer;

  void _onDown(PointerDownEvent e) {
    _dropOpen();
    if (widget.asleep) {
      _wakePointer = e.pointer;
      // The first click of a double one: the second selects, it does not open.
      _clicks = 1;
      _lastClick = e.timeStamp;
      _lastClickAt = e.localPosition;
      widget.onWake?.call();
      return;
    }
    if (_gateOn) _gateFeed(VoiceGateInput.pointer);
    _takeFocus();
    widget.state.blurPicture();
    _stopFling();
    // A press that only brings the window to the front opens nothing; all else it does as ever.
    final brings = widget.state.windowFront?.pressBrings ?? false;
    _landed = (pointer: e.pointer, target: brings ? null : _targetAt(e.localPosition));
    // A new gesture: part of a row left by the last one is not this one's.
    _wheelAcc = 0;
    if (e.kind == PointerDeviceKind.touch) return _touch.down(e);
    if (e.buttons != kPrimaryButton) return;
    _pressAt(e);
  }

  /// A primary press: with ⌘/Ctrl a link or file opens at once, else a click (counted) starts or extends a selection,
  /// and a single one that selects nothing opens what it is on ([_release]). True when the pointer now drags it.
  bool _pressAt(PointerDownEvent e) {
    final PointerDownEvent(localPosition: local, timeStamp: time, :pointer) = e;
    final m = _model;
    final p = _cellAt(local);
    if (m == null || p == null) return false;
    final landed = _landed;
    final target = landed?.pointer == pointer ? landed?.target : null;
    if (_linkKey && target != null) {
      _open(target);
      return false;
    }
    final last = _lastClick;
    // A finger does not land twice on the same spot.
    final slop = e.kind == PointerDeviceKind.touch ? doubleTapSlop : _multiClickSlop;
    final again = last != null && time - last <= _multiClick && (local - _lastClickAt).distance <= slop;
    _clicks = again ? (_clicks == 3 ? 1 : _clicks + 1) : 1;
    _lastClick = time;
    _lastClickAt = local;
    _dragPointer = pointer;
    _dragAt = local;
    _dragBlock = HardwareKeyboard.instance.isAltPressed;
    final keys = HardwareKeyboard.instance;
    // With a selection there, a click only clears it.
    _click = _clicks == 1 && _sel == null && !keys.isShiftPressed && !keys.isAltPressed ? target : null;
    switch (_clicks) {
      case 1:
        final a = _anchor;
        // Shift extends from the anchor: the selection's, or a plain click's that has not selected yet.
        if (keys.isShiftPressed && a != null) {
          _setSel(select(a, p, m.lineAt, block: _sel?.block ?? _dragBlock));
        } else {
          _anchor = p;
          _setSel(null);
        }
      case 2:
        final line = m.lineAt(p.y);
        if (line != null) {
          final (start, end) = wordAt(line, p.x);
          _anchor = TermPoint(p.y, start);
          _setSel(select(_anchor!, TermPoint(p.y, end - 1), m.lineAt));
        }
      default:
        final (a, b) = lineAtPoint(p.y, m.wrappedAt, m.lineAt);
        _anchor = a;
        _setSel(select(a, b, m.lineAt));
    }
    setState(() => _ver++);
    return true;
  }

  void _onMove(PointerMoveEvent e) {
    if (e.pointer == _wakePointer) return;
    if (e.kind == PointerDeviceKind.touch) return _touch.move(e);
    _dragTo(e.localPosition, e.pointer);
  }

  void _dragTo(Offset local, int pointer) {
    if (pointer != _dragPointer || _clicks != 1) return;
    _dragAt = local;
    if ((local - _lastClickAt).distance > touchSlop) _click = null;
    _extendTo(_dragAt);
    // Past the top or bottom edge of the stage above the soft keyboard (zoomed: of the grid seen there): scroll a
    // row every 50 ms while the button is held (C1).
    var seen = Rect.fromLTWH(0, 0, _stage.width, _stage.height - widget.keyboard);
    if (_zoom?.zoomed == true) seen = seen.intersect(_zfit);
    _edgeTop = seen.top;
    _edgeBottom = seen.bottom;
    final out = _dragAt.dy < _edgeTop || _dragAt.dy > _edgeBottom;
    if (!out) {
      _edgeTimer?.cancel();
      _edgeTimer = null;
    } else {
      _edgeTimer ??= Timer.periodic(_edgeEvery, (_) {
        // A full-screen program's selection does not turn its wheel.
        if (!mounted || _model?.alt == true) return;
        _scroll(_dragAt.dy < _edgeTop ? 1 : -1);
        _extendTo(_dragAt);
      });
    }
  }

  void _extendTo(Offset local) {
    final m = _model, a = _anchor, p = _cellAt(local);
    if (m == null || a == null || p == null) return;
    if (_sel == null && p.y == a.y && p.x == a.x) return;
    _click = null;
    setState(() {
      _setSel(select(a, p, m.lineAt, block: _dragBlock));
      _ver++;
    });
  }

  void _onUp(PointerEvent e) {
    if (e.pointer == _wakePointer) {
      _wakePointer = null;
      return;
    }
    if (e.kind == PointerDeviceKind.touch) return _touch.up(e);
    _release(e.pointer, by: e);
  }

  /// The press of [pointer] is over. [by]: the pointer's own lift or cancel, null when the press is ended for it. After
  /// a lift that makes a click, what it is on opens in [_openWait].
  void _release(int? pointer, {PointerEvent? by}) {
    if (pointer == null || pointer != _dragPointer) return;
    _dragPointer = null;
    _edgeTimer?.cancel();
    _edgeTimer = null;
    final target = _click;
    _click = null;
    if (target == null || by is! PointerUpEvent) return;
    // A finger that rested was going to select.
    if (by.kind == PointerDeviceKind.touch && by.timeStamp - _lastClick! >= zoomedHold) return;
    _openTimer = Timer(_openWait, () => _open(target));
  }

  // ---- touch (the recognizer's sink) ----

  @override
  bool press(PointerDownEvent e) => _pressAt(e);

  @override
  void drag(PointerMoveEvent e) => _dragTo(e.localPosition, e.pointer);

  @override
  void release(Offset at, PointerEvent e) => _release(e.pointer, by: e);

  /// Two fingers scroll the history as a trackpad does; in the alternate screen they turn the program's wheel over
  /// the cell between them.
  @override
  void scroll(Offset centre, Offset delta) => _scroll(delta.dy / _zoomed.cellH, at: centre);

  /// The fingers lifted while moving: the history (or the program's wheel) keeps going, as a trackpad's does.
  @override
  void scrollEnd(Offset velocity) => _flingFrom(velocity.dy);

  /// The terminal has no right click.
  @override
  void rightTap(Offset at) {}

  /// T7: a second finger takes the keys.
  @override
  void twoDown(Offset centre) => _takeFocus();

  @override
  void pan(Offset delta) {
    if (_fit.isEmpty) return;
    _zoom?.panBy(delta, _fit, _stage, keyboard: widget.keyboard);
  }

  @override
  void zoom(double z, Offset focal) {
    _dropOpen(); // a trackpad's pinch lands no pointer
    if (_fit.isEmpty) return;
    // A pinch back to where it started lands on exactly 1 (not a hair above it): unzoomed again.
    _zoom?.zoomTo((z - 1).abs() < 1e-9 ? 1 : z, focal, _fit, _stage, keyboard: widget.keyboard);
  }

  /// Nothing to tell A: the zoom is B's alone.
  @override
  void settled() {}

  void _onHover(PointerHoverEvent e) {
    _hover = e.localPosition;
    _updateHand();
  }

  bool get _overTarget {
    final h = _hover;
    return h != null && _targetAt(h) != null;
  }

  void _updateHand() {
    if (_overTarget != _hand) setState(() {});
  }

  // ---- copy (C2, C3) ----

  void _copy() {
    final m = _model, s = _sel;
    if (m == null || s == null) return;
    Clipboard.setData(ClipboardData(text: selectionText(s, m.lineAt, m.wrappedAt)));
    setState(() => _copied = true);
    _copiedTimer?.cancel();
    _copiedTimer = Timer(_copiedFor, () {
      if (mounted) setState(() => _copied = false);
    });
  }

  KeyEventResult _onKey(FocusNode node, KeyEvent e) {
    // A mouse hold on the voice button owns the keyboard (its Esc and Tab end the hold): none of it is the pane's.
    if (widget.state.voiceMouseHold == widget.session.sid) return KeyEventResult.handled;
    // The layout's keys before the pane: Ctrl+Alt+Shift+2 would go out as Ctrl-Alt-@.
    if (layoutShortcut(e, widget.state) || scopeShortcut(e, widget.state)) return KeyEventResult.handled;
    if (!_gateOn) return _termKey(node, e);
    final code = macKeyCode(e.physicalKey);
    if (code == null) return _termKey(node, e);
    _syncHotkey();
    final input = switch (e) {
      KeyDownEvent() => VoiceGateInput.down(code, macFlags(HardwareKeyboard.instance)),
      KeyRepeatEvent() => VoiceGateInput.down(code, macFlags(HardwareKeyboard.instance), repeat: true),
      _ => VoiceGateInput.up(code),
    };
    final step = _gateFeed(input, event: e);
    return step.pass ? _termKey(node, e) : KeyEventResult.handled;
  }

  KeyEventResult _termKey(FocusNode node, KeyEvent e) {
    debugTermKeySeen?.call(e);
    if (e is KeyUpEvent) return KeyEventResult.ignored;
    if (!_mac) {
      // The input source may have changed by the next key (Windows and Linux have no word of it).
      widget.state.refreshLocalAscii();
      final way = _keyWay(e);
      if (way == KeyWay.openBar || way == KeyWay.openPanel) {
        widget.state.openTermBar(widget.session, e.character!);
        return KeyEventResult.handled;
      }
    }
    final k = HardwareKeyboard.instance;
    final windows = defaultTargetPlatform == TargetPlatform.windows;
    if (e.logicalKey == LogicalKeyboardKey.keyC) {
      if (e is KeyRepeatEvent && _copyHeld) return KeyEventResult.handled;
      _copyHeld = false;
    }
    // A selection first: its copy, and Esc only clears it (C2, C3).
    // Windows: Ctrl+C (and Ctrl+Insert) over a selection copies too. The selection goes with it, so the next Ctrl+C
    // interrupts.
    if (windows &&
        (e.logicalKey == LogicalKeyboardKey.keyC || e.logicalKey == LogicalKeyboardKey.insert) &&
        k.isControlPressed &&
        !k.isShiftPressed &&
        !k.isAltPressed &&
        !k.isMetaPressed &&
        _sel != null) {
      _copy();
      _copyHeld = true;
      setState(() {
        _setSel(null);
        _showNote(context.commonWords.copied);
        _ver++;
      });
      return KeyEventResult.handled;
    }
    final copyKeys = _mac
        ? k.isMetaPressed && !k.isControlPressed && !k.isAltPressed
        : k.isControlPressed && k.isShiftPressed && !k.isMetaPressed && !k.isAltPressed;
    if (e.logicalKey == LogicalKeyboardKey.keyC && copyKeys && _sel != null) {
      _copy();
      return KeyEventResult.handled;
    }
    if (e.logicalKey == LogicalKeyboardKey.escape && _sel != null) {
      setState(() {
        _setSel(null);
        _ver++;
      });
      return KeyEventResult.handled;
    }
    final input = termInputOf(e, mac: _mac, windows: windows, pressed: k.logicalKeysPressed);
    if (input case TermAction(action: TermShortcut.copy)) {
      _copy();
      return KeyEventResult.handled;
    }
    // ⌘T and ⌘W are rApp's, whatever the pane is doing (an exited pane, a dropped link).
    // A held key's repeats do nothing: one press, one terminal opened or ended.
    if (input case TermAction(action: final a) when a == TermShortcut.newTerm || a == TermShortcut.closeTerm) {
      return e is KeyRepeatEvent ? _repeatOf(a) : _termShortcut(a);
    }
    return _sendInput(input, repeat: e is KeyRepeatEvent);
  }

  /// [input] to the pane, with the key bar's sticky modifiers: what a hardware key and a direct stroke share.
  KeyEventResult _sendInput(TermInput? input, {bool repeat = false}) {
    // An exited pane (T4) takes nothing: nothing is sent or kept, and the window's own keys
    // (Esc, Ctrl+[ / ], Ctrl+O, F11) are the window's again.
    if (widget.frozen && _keepTyped(input)) return KeyEventResult.handled;
    if (!_canInput || widget.frozen) return KeyEventResult.ignored;
    // The key bar's sticky ⌃ ⌥: a letter goes as `Ctrl-<letter>` / `Alt-<letter>`, a named key with them added.
    // Its sticky ⌘: a letter is rApp's ⌘ shortcut ([_command]), a named key goes plain.
    final latch = widget.session.keyLatch;
    if (latch.flags & (latchCtrl | latchOpt | latchCmd) != 0 && input != null) {
      // A held letter under ⌘ is one shortcut (as hardware ⌘T): its repeats do nothing.
      if (repeat && latch.flags & latchCmd != 0 && input is TermText) return KeyEventResult.handled;
      if (input case TermText(:final text) when RegExp(r'^[a-zA-Z]$').hasMatch(text)) {
        if (sendLatchedLetter(widget.state, widget.session, widget.port, text)) {
          _sentInput();
          return KeyEventResult.handled;
        }
      } else if (input case TermKeys(:final keys)) {
        widget.port.sendKeys(widget.session.sid, [for (final k in keys) termWire(k, latch.flags)]);
        latch.used();
        _sentInput();
        return KeyEventResult.handled;
      }
    }
    switch (input) {
      case null:
        // Not the terminal's (Ctrl+Enter, macOS's other ⌘ chords): the window has it.
        return KeyEventResult.ignored;
      case TermKeys(:final keys):
        widget.port.sendKeys(widget.session.sid, keys);
        _sentInput();
      case TermText(:final text):
        widget.port.type(widget.session.sid, text);
        _sentInput();
      case TermAction():
        _paste(); // the others are handled above
      case TermReserved():
        break; // rApp's (find, font size); not the terminal's either
    }
    // A key the live terminal would take is never the window's.
    return KeyEventResult.handled;
  }

  /// Told once per drop that typing went into the writing panel.
  bool _keptTold = false;

  /// The link is down (awake spec §3.2 B): plain text typed here goes into the writing panel, which opens with the
  /// caret, so nothing typed is lost; sent once the link is back and the person presses 发送, never by itself (the
  /// screen may ask something else by then). Keys and chords are neither sent nor kept, as before. True: taken.
  bool _keepTyped(TermInput? input) {
    final s = widget.session;
    if (input is! TermText || !_canInput || !s.composerAllowed || s.keyLatch.flags != 0) return false;
    final c = s.composer;
    c.typeLetters(input.text);
    c.open = true;
    c.wantFocus();
    if (!_keptTold) {
      _keptTold = true;
      setState(() => _showNote(context.embedWords.termStageKeptWhileDown));
    }
    return true;
  }

  /// A direct-typing stroke from the soft keyboard: the same path as a hardware key (latch, exited pane, frozen).
  void _direct(DirectStroke stroke) {
    final input = switch (stroke) {
      DirectChar(:final ch) => TermText(ch),
      DirectText(:final text) => TermText(text),
      DirectBack() => TermKeys(['Backspace']),
      DirectEnter() => TermKeys(['Enter']),
      DirectKey(:final id) => TermKeys([barKeys[id]!.wire!]),
    };
    _sendInput(input);
  }

  /// A repeat of a held ⌘T / ⌘W: taken (never typed), but only where the press itself was ours.
  KeyEventResult _repeatOf(TermShortcut action) {
    final r = widget.state.recordOfSession(widget.session);
    if (r == null) return KeyEventResult.ignored;
    if (action == TermShortcut.closeTerm && !widget.state.canEndTerm(r.key)) return KeyEventResult.ignored;
    return KeyEventResult.handled;
  }

  /// The key bar's ⌘ and [letter] (its ⌘T key, or its sticky ⌘ and a typed letter): what a hardware ⌘ and the
  /// letter do on this stage. One with no shortcut does nothing.
  void _command(String letter) {
    switch (letter) {
      case 'c':
        _copy();
      case 'v':
        if (_canInput && !widget.frozen) unawaited(_paste());
      case 't':
        _termShortcut(TermShortcut.newTerm);
      case 'w':
        _termShortcut(TermShortcut.closeTerm);
    }
  }

  /// ⌘T: a new terminal beside this one. ⌘W: end this one, on a device that can (else the window has the key).
  KeyEventResult _termShortcut(TermShortcut action) {
    final r = widget.state.recordOfSession(widget.session);
    if (r == null) return KeyEventResult.ignored;
    if (action == TermShortcut.newTerm) {
      unawaited(widget.state.newTermFrom(r.id, r.app));
      return KeyEventResult.handled;
    }
    if (!widget.state.canEndTerm(r.key)) return KeyEventResult.ignored;
    unawaited(askEndTerm(context, widget.state, r.key));
    return KeyEventResult.handled;
  }

  /// Input can go to the pane on the stage: it has not exited (T4). A dropped link (N4) the port itself drops.
  bool get _canInput {
    final w = widget.session.currentWindow;
    return w != null && widget.port.pane(widget.session.sid, w)?.dead != true;
  }

  Future<void> _paste() async {
    final r = await widget.state.termPaste(widget.session);
    if (!mounted) return;
    if (r.sent) _sentInput(); // one line straight in: input, as a key is (H3, K6)
    final why = r.note;
    if (why != null) setState(() => _showNote(why));
  }

  /// Input went out (a key, text, a one-line paste): back to the latest (H3); an ellipsis when no screen
  /// answers within 0.3 s of the first input still unanswered (K6), however much more follows it.
  void _sentInput() {
    // Windows: input clears a selection, as Windows Terminal does; one left over would make the next Ctrl+C a copy.
    if (defaultTargetPlatform == TargetPlatform.windows && _sel != null && mounted) {
      setState(() {
        _setSel(null);
        _ver++;
      });
    }
    final m = _model;
    if (m == null) return;
    if (m.offset > 0) _toBottom();
    // Already waiting: the earlier screen and its clock still stand.
    if (_echoFrom != null) return;
    _echoFrom = m.screen;
    _echoTimer?.cancel();
    _echoTimer = Timer(_echoWait, () {
      if (!mounted || _echoFrom == null || _waiting) return;
      setState(() {
        _waiting = true;
        _ver++;
      });
    });
  }

  void _endWait() {
    _echoTimer?.cancel();
    _echoTimer = null;
    _echoFrom = null;
    if (_waiting) {
      _waiting = false;
      _ver++;
    }
  }

  // ---- files dropped (session-resources spec §15) ----

  @override
  bool get takesDrop =>
      !widget.frozen &&
      widget.session.composerAllowed &&
      !widget.state.sendBlocked(widget.session.sid) &&
      widget.port.attachKinds(widget.session.sid).isNotEmpty;

  @override
  void dropOver(bool on) {
    if (mounted) setState(() => _dropOver = on);
  }

  /// Into the writing panel, which opens with the caret. A layout shows only the focus cell's: the focus comes here first.
  @override
  void dropped(List<String> paths) {
    final s = widget.session, c = s.composer;
    if (widget.asleep) widget.onWake?.call();
    c.open = true;
    c.wantFocus();
    unawaited(c.applyPending(widget.port.addDropped(s.sid, paths)));
  }

  // ---- build ----

  void _look(BuildContext context) {
    final t = RappTokens.of(context);
    final theme = widget.state.prefs.theme;
    _tokens = t;
    final key = (theme, t.text, t.bg, t.mono, t.monoFallback.join('\u0000'));
    if (key != _lookKey) {
      _lookKey = key;
      _palette = termPaletteFor(theme, t);
      _metrics = TermMetrics.measure(termTextStyle(t));
      _sized.clear();
      _ver++;
    }
    final dpr = MediaQuery.devicePixelRatioOf(context);
    if (dpr != _dpr) {
      _dpr = dpr;
      _ver++;
    }
  }

  /// The metrics at font [size], measured once per size.
  TermMetrics _measured(double size) {
    if (size == _metrics.style.fontSize) return _metrics;
    final hit = _sized[size];
    if (hit != null) return hit;
    // Only the last few sizes are worth keeping: a resize goes through a new one every frame.
    if (_sized.length >= 4) _sized.clear();
    return _sized[size] = TermMetrics.measure(_metrics.style.copyWith(fontSize: size));
  }

  /// The metrics at font [size] for a [cols]×[rows] pane on a [w]×[h] stage. Glyph widths do not grow
  /// exactly with the font, so a grid that comes out larger than the stage is measured once more, smaller.
  TermMetrics _metricsAt(double size, int cols, int rows, double w, double h) {
    final m = _measured(size);
    if (w <= 0 || h <= 0 || cols <= 0 || rows <= 0) return m;
    final gw = cols * m.cellW, gh = rows * m.cellH;
    if (gw <= w + 0.5 && gh <= h + 0.5) return m;
    return _measured(size * math.min(w / gw, h / gh));
  }

  @override
  Widget build(BuildContext context) {
    _look(context);
    final t = _tokens!;
    return LayoutBuilder(builder: (context, c) {
      final w = c.maxWidth, h = c.maxHeight;
      final cw = _metrics.cellW, ch = _metrics.cellH;
      _queueView(math.max(2, (w / cw).floor()), math.max(2, (h / ch).floor()));
      final m = _model;
      final shown = m != null && m.screen.isNotEmpty;
      final gridW = shown ? m.cols * cw : 0.0, gridH = shown ? m.rows * ch : 0.0;
      // The pane keeps the device's rows and columns; it is laid out at the font size that fits it to the
      // stage, up as well as down, and drawn at that size rather than stretched. Up with the window following too:
      // a window that cannot take the stage's size (a screen too small) keeps its proportions, and fills it so.
      // The phone's raw view (7d): fill the width, however tall the grid gets.
      final wide = widget.widthFit && !_wantFit;
      final k = wide && gridW > 0 ? w / gridW : gridScale(w: w, h: h, gridW: gridW, gridH: gridH, up: true);
      _drawn = shown
          ? _metricsAt(math.max(4.0, _metrics.style.fontSize! * k), m.cols, m.rows, w, wide ? double.infinity : h)
          : _metrics;
      // The zoom (B's alone, never in the view asked for): the grid drawn at a bigger font, panned and clipped.
      _stage = Size(w, h);
      _fit = shown ? Rect.fromLTWH(0, 0, m.cols * _drawn.cellW, m.rows * _drawn.cellH) : Rect.zero;
      final zoom = _zoom;
      _zfit = zoom == null || !shown ? _fit : zoom.zfit(_fit, _stage, keyboard: widget.keyboard);
      // Unzoomed the grid fills the stage, so the soft keyboard covers its last rows: slide it up until the cursor
      // row is above the keyboard (the zoomed view pans there by itself). Not counting the history offset: the
      // shift stays within what the grid has below the keyboard, so scrolled-back rows never push it off.
      // The phone's own controls cover the bottom too (8d), keyboard or not.
      final covered = math.max(widget.keyboard, widget.cover);
      if (shown && covered > 0 && zoom?.zoomed != true && m.cy >= 0 && m.cy < m.rows) {
        final under = (m.cy + 1) * _drawn.cellH - (h - covered);
        if (under > 0) _zfit = _zfit.shift(Offset(0, -math.min(under, _fit.height)));
      }
      final z = shown ? zoom?.z ?? 1.0 : 1.0;
      // The same object while neither changes: the painter repaints on a new one.
      if (!identical(_zoomedFrom, _drawn) || _zoomedZ != z) {
        _zoomedFrom = _drawn;
        _zoomedZ = z;
        _zoomed = z == 1 ? _drawn : TermMetrics.scaled(_drawn, z);
      }

      if (m != null && _linksVer != _ver) {
        _linksVer = _ver;
        // Only the rows in view: the top one and m.rows more (the last one partly shown).
        final top = (-m.offset).floor();
        _links = shown
            ? linksIn(top, math.min(m.rows - 1, top + m.rows), m.lineAt, m.wrappedAt, files: _files?.files ?? const [])
            : const [];
      }
      // Here too: the words can change under a mouse that rests.
      _hand = _overTarget;
      final s = _sel;
      if (!identical(s, _countedSel)) {
        _countedSel = s;
        _count = s == null || m == null ? 0 : selectedChars(selectionText(s, m.lineAt, m.wrappedAt));
      }

      Widget grid = CustomPaint(
        key: const Key('term-grid'),
        painter: m == null
            ? null
            : TermPainter(
                model: m,
                metrics: _zoomed,
                palette: _palette,
                cache: _cache,
                version: _ver,
                dpr: _dpr,
                selection: s,
                links: _links,
                focused: _focus.hasFocus,
                waiting: _waiting,
              ),
      );
      grid = Listener(
        behavior: HitTestBehavior.opaque,
        onPointerDown: _onDown,
        onPointerMove: _onMove,
        onPointerUp: _onUp,
        onPointerCancel: _onUp,
        onPointerHover: _onHover,
        onPointerSignal: _onSignal,
        onPointerPanZoomStart: _onPanStart,
        onPointerPanZoomUpdate: _onPanUpdate,
        onPointerPanZoomEnd: _onPanEnd,
        child: MouseRegion(
          cursor: _hand ? SystemMouseCursors.click : SystemMouseCursors.text,
          onExit: (_) {
            _hover = null;
            _updateHand();
          },
          child: ClipRect(
            child: Stack(children: [
              Positioned(left: _zfit.left, top: _zfit.top, right: 0, bottom: 0, child: grid),
            ]),
          ),
        ),
      );

      final note = _note, opener = _opener;
      return MetaData(metaData: widget.session, child: KeepFocus(child: Focus(
        focusNode: _focus,
        canRequestFocus: !widget.asleep,
        onKeyEvent: _onKey,
        child: ColoredBox(
          color: _palette.bg,
          child: Stack(children: [
            Positioned.fill(child: grid),
            if (s != null)
              Positioned(
                left: 12,
                top: 10,
                child: _Pill(
                  key: const Key('term-copy'),
                  tokens: t,
                  text: _copied ? context.commonWords.copied : context.embedWords.termStageSelected(_count),
                  onTap: _copy,
                ),
              ),
            // In one column, so none lies over another, above what covers the bottom: a get must be there to be stopped.
            Positioned(
              left: 12,
              right: 12,
              bottom: 14 + covered,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                spacing: 6,
                children: [
                  if (opener != null) FileNote(opener, phone: widget.phoneEnter != null),
                  if (note != null) _Pill(key: const Key('term-note'), tokens: t, text: note),
                  if (m != null && m.offset > 0)
                    Center(
                      child: _Pill(
                        key: const Key('term-latest'),
                        tokens: t,
                        text: m.atEarliest
                            ? context.embedWords.termStageAtEarliest
                            : m.newOutput
                                ? context.embedWords.termStageNewOutput
                                : context.embedWords.termStageHistory,
                        onTap: _toBottom,
                      ),
                    ),
                ],
              ),
            ),
            if (_dropOver && takesDrop)
              Positioned.fill(
                child: IgnorePointer(
                  child: DecoratedBox(
                    decoration: BoxDecoration(border: Border.all(color: t.accent, width: 2)),
                    // Above the middle: the writing panel mostly has the lower half.
                    child: Align(
                      alignment: const Alignment(0, -.5),
                      child: _Pill(key: const Key('term-drop'), tokens: t, text: context.embedWords.termStageDrop),
                    ),
                  ),
                ),
              ),
          ]),
        ),
      )));
    });
  }
}

/// What [opener] tells the person; a tap is its [FileOpener.stop]. Over the grid, and over the phone's reading view.
class FileNote extends StatelessWidget {
  const FileNote(this.opener, {super.key, this.phone = false});
  final FileOpener opener;

  /// A tap just above it counts too, as far as a finger needs on the phone.
  final bool phone;

  @override
  Widget build(BuildContext context) => ValueListenableBuilder(
        valueListenable: opener.note,
        builder: (context, text, _) {
          if (text == null) return const SizedBox.shrink();
          final pill = _Pill(key: const Key('term-file-note'), tokens: RappTokens.of(context), text: text, onTap: opener.stop);
          if (!phone) return pill;
          return GestureDetector(
            key: const Key('term-file-note-tap'),
            behavior: HitTestBehavior.opaque,
            excludeFromSemantics: true,
            onTap: opener.stop,
            child: ConstrainedBox(
              constraints: const BoxConstraints(minHeight: phoneTap),
              child: Align(alignment: Alignment.bottomLeft, widthFactor: 1, heightFactor: 1, child: pill),
            ),
          );
        },
      );
}

/// A small boxed label over the grid (prototype: bg fill, text-coloured border).
class _Pill extends StatelessWidget {
  const _Pill({super.key, required this.tokens, required this.text, this.onTap});

  final RappTokens tokens;
  final String text;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final t = tokens;
    final radius = BorderRadius.circular(t.r);
    return Material(
      color: t.bg,
      shape: RoundedRectangleBorder(borderRadius: radius, side: t.side(t.text)),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onTap,
        borderRadius: radius,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
          child: Text(text, style: TextStyle(color: t.text)),
        ),
      ),
    );
  }
}
