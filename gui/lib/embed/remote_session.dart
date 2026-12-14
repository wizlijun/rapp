// One embedded session as the GUI sees it: the state the runner's events build up.
import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart' show Offset, Rect;
import 'package:flutter/services.dart' show KeyEvent;

import '../platform_caps.dart';
import '../term/attach_source.dart' show FileDropTarget;
import 'app_profile.dart';
import '../hub_client.dart' show TermPs;
import 'app_state.dart';
import 'composer_model.dart';
import 'direct_input.dart' show DirectStroke;
import 'inline_bar.dart';
import 'geometry.dart' show contentSize;
import 'modifier_latch.dart';
import 'resize_policy.dart';
import 'session_port.dart';
import 'stream_choice.dart';
import 'window_rules.dart';
import 'window_tabs.dart';
import 'zoom_view.dart';

/// Quiet seconds (no picture frame) after which a session that has shown one is idle.
const idleAfter = 10;

/// Tells when any window's zoom changed.
class _Zooms extends ChangeNotifier {
  void ping() => notifyListeners();
}

class RemoteSession extends ChangeNotifier {
  /// [onResize] is where the session's resize policy sends: window, width, height.
  /// [onDropBlock] is where a block that left the composer goes (the runner forgets it).
  /// [followNewTabs]: a window that appears becomes the current tab (off for terminals).
  RemoteSession(this.sid, this.appName,
      {void Function(int window, int w, int h)? onResize,
      this.onSelect,
      this.onStream,
      void Function(int n)? onDropBlock,
      this.appId = '',
      this.onReturn,
      this.onSentReturn,
      this.onSelectInput,
      this.onAutoEnglish,
      this.onClick,
      this.onView,
      this.onComposeKey,
      bool followNewTabs = true,
      DateTime Function()? clock})
      : policy = ResizePolicy(onResize ?? (_, _, _) {}),
        tabs = WindowTabs(followNew: followNewTabs) {
    composer = ComposerModel(onDrop: onDropBlock, onAllSent: _allSent, clock: clock);
    composer.addListener(_composerChanged);
    composer.onDeclined = () {
      composeArmed = false;
      notifyListeners();
    };
  }

  /// This session shows the owner's own desktop although the screen may be someone else's (see `SessionRecord.own`).
  bool own = false;

  /// A terminal stage's copy of its selection to the clipboard, while one is mounted for this session (the key
  /// bar's 复制 calls it).
  VoidCallback? termCopy;

  /// Whether a terminal stage mounted for this session has the keyboard (its own Focus: a terminal never sets
  /// [MainState.pictureFocused]) and this key down is the terminal's, not a voice hotkey hold's; null while none
  /// is mounted. The key bar's 打字后自动收起 asks it before the stage sees the key.
  bool Function(KeyEvent e)? termTakesKey;

  /// Whether a terminal stage mounted for this session has the keyboard; null while none is mounted.
  bool Function()? termFocused;

  /// A terminal stage's ⌘ + [letter] (lowercase), as a hardware ⌘ on the stage: c copy, v paste, t a new terminal
  /// beside, w end this one; any other letter nothing. The key bar's ⌘T and its sticky ⌘ run it; null while no stage
  /// is mounted.
  void Function(String letter)? termCommand;

  /// A terminal stage's page of its own history, up or down (the key bar's PgUp / PgDn): true when it scrolled
  /// (or was already at that end); false when the pane shows a full-screen program, whose own PageUp / PageDown the
  /// key is then. Null while no stage is mounted.
  bool Function(bool up)? termPage;

  /// A terminal stage hears that the key bar sent the program input: back to the latest, as a hardware key does
  /// (H3). Null while no stage is mounted.
  void Function()? termSent;

  /// A terminal stage takes a direct-typing stroke (soft keyboard, 直打) as a hardware key. Null while no stage is mounted.
  void Function(DirectStroke stroke)? termDirect;

  /// Where the inline bar goes now (inline-ime §4.1), in window coordinates: a terminal stage's cursor cell, or a
  /// picture's marked text box or last click. Set by the stage that is mounted; null (or a null answer): the
  /// writing panel's own place.
  BarAnchor? Function()? barAnchor;

  /// Bars opened in this launch, for the key hint under the first few.
  static int barsOpened = 0;

  /// 「用远端输入法」 (inline-ime §4.7): every key goes to A as it is and A's input method composes; no inline bar,
  /// and A is not switched to English before a key. Starts as the app's profile says.
  bool get remoteIme => _remoteIme ?? profile.remoteIme;
  bool? _remoteIme;

  void setRemoteIme(bool on) {
    if (remoteIme == on && _remoteIme != null) return;
    _remoteIme = on;
    setAutoEnglish(!on);
    if (on && composer.barShown) composer.collapse();
    notifyListeners();
  }

  /// A key typed with a Chinese local input method (inline-ime §4.3 rule 6): the bar opens at [barAnchor] (or, the
  /// app set to 「打开写作版」, the writing panel), takes the caret, and the held key is replayed into it. The local
  /// input method is left as the user set it. [tag]: the input method's label, when known.
  void openInline({String tag = barLocalTag}) {
    onComposeKey?.call();
    composer.keepImeOnFocus = true;
    if (profile.chinese == ChineseOnPicture.panel) {
      composer.open = true;
    } else {
      // 上屏就发 is not built yet: the bar, as 就地写作条 (inline-ime, 实现偏差).
      composer.openBar(
          InlineBar(anchor: barAnchor?.call() ?? const BarAtRest(), tag: tag, hint: barsOpened++ < barHintTimes));
    }
    composer.wantFocus();
  }

  /// A terminal stage takes the files dropped on it or on its writing panel. Null while no stage is mounted.
  FileDropTarget? termDrop;

  /// A terminal's key bar modifiers (⌃ ⌘, sticky); the app's live in [MainState.appLatch].
  final keyLatch = ModifierLatch();

  /// Whether a typed letter opens the writing panel. A panel opened by a letter and closed unused means the
  /// user wants the app's own keys (vim, y/n, a password): off until they open the panel themselves.
  bool composeArmed = true;

  bool _wasOpen = false;

  /// The panel opened (button, key, a clip's 「插入」, a compose letter): A goes to English now, so
  /// Chinese is composed on B (type-to-compose §1.1). [prepareInput] still checks before sending.
  void _composerChanged() {
    final open = composer.open;
    if (open && !_wasOpen) {
      // The bar is not the user opening the panel: a letter-opened panel's decline stands.
      if (!composeArmed && !composer.openedByLetter && !composer.barShown) {
        composeArmed = true;
        notifyListeners();
      }
      final s = inputSource;
      if (s != null && !s.ascii) selectInput('');
    }
    // A held letter is for the open that asked for it; the runner has dropped it by the next one.
    if (!open) composer.replayPending = false;
    _wasOpen = open;
  }

  /// The app this session runs (the profile's key); empty when unknown.
  final String appId;

  /// Where the after-send Return goes (the runner presses key [returnKeyCode]).
  final VoidCallback? onReturn;

  /// Where the Return goes that follows what the composer sent; null: [onReturn]. A terminal's goes into the tab that has the
  /// text, which need not be the one in view.
  final VoidCallback? onSentReturn;

  /// A letter on the picture is about to open the panel (type-to-compose): a voice tidy stops first, so its
  /// original is in the draft before the letter (spec 2026-11-20-rapp-voice-ai-tidy-design.md §8.2).
  final VoidCallback? onComposeKey;

  /// The composer's draft and whether it is open; kept per session (R18).
  late final ComposerModel composer;

  /// Where an input source switch goes (the runner's `select_input`; '' = English).
  final void Function(String id)? onSelectInput;
  final void Function(bool on)? onAutoEnglish;

  /// Where the click on the marked text box goes: a left click at A point [at] of [window].
  final void Function(int window, Offset at)? onClick;

  /// Where a view range goes (the runner's `set_view`): window, rect in content points, zoom.
  final void Function(int window, Rect rect, double zoom)? onView;

  /// When A is told which part of a window is seen.
  late final ViewLink view = ViewLink((w, r, z) => onView?.call(w, r, z));

  final Map<int, ZoomView> _zoomViews = {};
  final _Zooms _zooms = _Zooms();

  /// Notifies when any window's zoom does.
  Listenable get zooms => _zooms;

  /// The zoom of window [id], made on first use.
  ZoomView zoomOf(int id) => _zoomViews.putIfAbsent(id, () => ZoomView()..addListener(_zooms.ping));
  ZoomView? zoomIfAny(int id) => _zoomViews[id];

  bool get currentZoomed {
    final c = currentWindow;
    return c != null && zoomIfAny(c)?.zoomed == true;
  }

  /// The current window goes back to its whole view, and A is told.
  void restoreCurrent() {
    final c = currentWindow;
    if (c != null) zoomIfAny(c)?.restore();
    view.unlimited();
  }

  /// A reconnect's new session takes over [old]'s zoomed windows.
  void adoptZoom(RemoteSession old) {
    // Every zoomed one: the fresh table may not be here yet (the old sid can close first); the next
    // WindowsEvent drops those whose window is gone.
    for (final e in old._zoomViews.entries) {
      if (e.value.zoomed) zoomOf(e.key).adopt(e.value);
    }
  }

  void _dropZooms() {
    final ids = {for (final w in windows) w.id};
    _zoomViews.removeWhere((id, z) {
      if (ids.contains(id)) return false;
      z.removeListener(_zooms.ping);
      z.dispose();
      return true;
    });
  }

  /// Everything is in A. With only the soft keyboard (iPad, no hardware keyboard) the editor lets the caret go, so
  /// the keyboard goes down and the panel with it; a hardware keyboard keeps typing.
  /// 「直接回车且隐藏」: then the Return goes and the panel hides (the text stays, W6; the picture takes the keys back).
  void _allSent() {
    final pressReturn = onSentReturn ?? onReturn;
    // A 常用语 always ends with Return and leaves the panel and the keyboard as they were (phrases spec §4).
    if (composer.lastDone?.phrase == true || composer.lastDone?.command == true) {
      pressReturn?.call();
      return;
    }
    if (!hardwareKeyboard()) composer.releaseFocus();
    if (composer.barShown) {
      // The bar (inline-ime §4.4): Return as the app says, and the bar folds unless the next words are already in it.
      if (profile.afterSend == AfterSend.pressReturn) pressReturn?.call();
      if (composer.empty) composer.collapse();
      return;
    }
    if (profile.afterSend != AfterSend.pressReturn) return;
    pressReturn?.call();
    composer.collapse();
  }

  /// A's screen is locked, as its host last said; null until told (an older host never says).
  bool? screenLocked;

  /// When A's host last said another macOS account has its screen (`inputBlocked` `other user`, multi-account
  /// §4.3); MainState clears it a while after the last one. Null: not so.
  DateTime? otherUserAt;

  /// View only: another account has A's screen, so nothing is sent from the stage or the writing panel.
  bool get viewOnly => otherUserAt != null;

  void setOtherUser(DateTime? at) {
    if (otherUserAt == at) return;
    otherUserAt = at;
    notifyListeners();
  }

  /// What the host's state rules read off the app's screen on this link; null until it says, and after the link drops.
  AppState? appState;

  /// The program status the inferred state shows as: null without one, and for a block from rules that
  /// may be out of date (they must not light a waiting lamp).
  TermPs? get inferredPs {
    final a = appState;
    if (a == null || (a.stale && a.state == 'blocked')) return null;
    return a.ps;
  }

  /// A sure block of rules that still fit: the only inferred state that is 需要你.
  bool get inferredNeed => appState != null && !appState!.stale && appState!.state == 'blocked' && appState!.sure;

  /// A's input source as its host last said (null: an older host that never says).
  ({String id, String name, bool ascii})? inputSource;

  /// The last input method (not a plain layout) A had: what 「切回」 selects.
  ({String id, String name, bool ascii})? lastInputMethod;

  /// Whether A is switched to English before a key-down (paused by 「切回」 until the writing panel opens).
  bool autoEnglish = true;

  void setAutoEnglish(bool on) {
    if (autoEnglish == on) return;
    autoEnglish = on;
    onAutoEnglish?.call(on);
    notifyListeners();
  }

  /// Switches A's input source: '' for English, else a source id it reported.
  void selectInput(String id) {
    if (inputSource == null) return; // the host would not understand
    onSelectInput?.call(id);
  }

  /// Right before text or a Return goes to A: English input on A (so its input method cannot
  /// eat what comes), and a click on the marked text box (so it has the focus).
  void prepareInput() {
    final s = inputSource;
    if (s != null && !s.ascii) onSelectInput?.call('');
    final c = inputClick();
    if (c != null) onClick?.call(c.window, c.at);
  }

  /// The user sent with an empty composer: a Return for A's app.
  void pressReturn() {
    prepareInput();
    onReturn?.call();
  }

  /// Where the marked text box is now, in A points of the main window; null without a mark, or
  /// while another window is the current tab (a click would bring the main one over it).
  ({int window, Offset at})? inputClick() {
    final p = profile.input;
    final m = _main;
    if (p == null || m == null) return null;
    final cur = currentWindow;
    if (cur != null && cur != m) return null;
    final w = windows.where((w) => w.id == m).firstOrNull;
    if (w == null) return null;
    final size = contentSize(w);
    if (size.width <= 0 || size.height <= 0) return null;
    final o = p.inContent(size);
    return (window: m, at: Offset(o.dx, w.titleBar + o.dy));
  }

  ResolvedProfile _profile = ResolvedProfile.generic;
  ResolvedProfile get profile => _profile;

  /// A new profile for this session: windows are filtered again.
  void setProfile(ResolvedProfile p) {
    // Not changed by hand in this session: the app's default for 用远端输入法 holds, and with it the English switch.
    if (_remoteIme == null && p.remoteIme != _profile.remoteIme) setAutoEnglish(!p.remoteIme);
    _profile = p;
    _refilter();
    notifyListeners();
  }

  final MainWindowTracker _mainTracker = MainWindowTracker();
  int? _main;
  final Set<int> _showOnce = {};
  List<RemoteWindow> _shown = const [];
  List<RemoteWindow> _hidden = const [];

  /// What the tabs and popups are built from: [windows] minus what a `hide` rule hid.
  List<RemoteWindow> get shown => _shown;
  List<RemoteWindow> get hidden => _hidden;

  /// Ids in [windows] that are not in [shown] (the runner keeps them off a detached stage).
  Set<int> get hiddenIds {
    final s = {for (final w in _shown) w.id};
    return {for (final w in windows) if (!s.contains(w.id)) w.id};
  }

  bool isMain(int id) => _main == id;

  /// A hidden window has A's focus (keys would go to something not shown).
  bool get hiddenFocused => _hidden.any((w) => w.focused);

  /// Show hidden window [id] for this session only.
  void showOnce(int id) {
    _showOnce.add(id);
    _refilter();
    tabs.select(id);
    notifyListeners();
  }

  /// What is sent to this app goes into the input record (the app's own switch).
  bool get recordsInput => profile.recordInput;

  /// A's keyboard focus is in a password field, as its host last said (v13; false before that):
  /// type-to-compose does not open the panel and nothing sent is recorded (InputRecorder).
  bool secureFocus = false;

  /// The composer is on for the app and the current tab is not a `noComposer` one.
  bool get composerAllowed {
    if (!profile.composer) return false;
    final c = currentWindow;
    if (c == null) return true;
    for (final w in _shown) {
      if (w.id == c) return actionFor(profile.windows, w, isMain: isMain(c)) != RuleAction.noComposer;
    }
    return true;
  }

  void _refilter() {
    _main = _mainTracker.update(windows);
    final ids = {for (final w in windows) w.id};
    _showOnce.retainAll(ids);
    final r = applyHide(windows, profile.windows, main: _main, showOnce: _showOnce);
    _shown = r.shown;
    _hidden = r.hidden;
    tabs.update(_shown);
  }

  /// The upload strip's text (`上传 1/2 · a.txt`); null when nothing is uploading.
  String? transferStatus;

  /// Decides when the stage size becomes A's window size.
  final ResizePolicy policy;

  /// Where a tab pick goes (A raises that window).
  final void Function(int window)? onSelect;

  /// Where a new stream choice goes (the runner's `set_stream`).
  final void Function(StreamChoice choice)? onStream;

  /// What the user chose for this session's stream; kept per session (R18), not saved.
  StreamChoice choice = startChoice;

  /// The user picked a stream choice by hand: A never changes it on its own (kept for the session's life).
  bool streamPinned = false;

  /// A lowered the stream below the choice (any saving level).
  bool weak = false;

  /// How far A lowered it: 0, 1 (frame rate) or 2 (the floor).
  int saving = 0;

  /// The last ping round trip over the whole path; null before one (or from a v8 A).
  int? rttMs;

  /// The whole path looks broken.
  bool stalled = false;

  /// [c] is the new choice; [manual] when the user picked it in the stream menu.
  void setChoice(StreamChoice c, {bool manual = false}) {
    choice = c;
    if (manual) streamPinned = true;
    onStream?.call(c);
    notifyListeners();
  }

  /// The decorated windows and which one is current.
  final WindowTabs tabs;

  final Object sid;
  String appName;
  bool ready = false;
  List<RemoteWindow> windows = const [];
  int? get currentWindow => tabs.current;
  bool detached = false;

  /// Whether its detached windows can be seen; a new detach starts visible.
  bool windowVisible = true;

  /// Whether MainState hid its detached windows for being outside the scope (scope spec §4.4); a new detach
  /// starts shown.
  bool scopeHidden = false;
  int bytesPerSecond = 0;

  /// Whether a picture frame has arrived yet, and how many seconds have passed since the last.
  bool sawFrame = false;
  int quietSeconds = 0;
  bool get idle => sawFrame && quietSeconds >= idleAfter;
  List<ClipRow> clips = const [];
  List<MenuEntry> menu = const [];

  /// Set once the runner reported the session closed.
  String? endReason;

  /// The window an attach named as current (R21) before it was a tab here: selected when a
  /// window table brings it, dropped by a tab pick or the next detach.
  int? _pendingCurrent;

  /// Prefer window [id] when a window table brings it (like an attach's current window).
  void preferWindow(int? id) => _pendingCurrent = id;

  bool _isTab(int id) => tabs.tabs.any((w) => w.id == id);

  void apply(SessionEvent e) {
    switch (e) {
      case StreamChoiceEvent():
        setChoice(StreamChoice(e.mode, e.density, e.fps, smart: e.smart), manual: true);
      case ReadyEvent():
        ready = true;
        appName = e.appName;
        view.resend();
      case WindowsEvent():
        final old = windows;
        windows = e.windows;
        _dropZooms();
        if (focus != null) {
          final f = focus!;
          final now = windows.where((w) => w.id == f.window).firstOrNull;
          final before = old.where((w) => w.id == f.window).firstOrNull;
          // Gone, or resized: the rects are in the old size's points. Clear until A sends fresh ones
          // (extra colour meanwhile, never wrong gray). Moving or a title bar change is harmless.
          if (now == null || (before != null && before.rect.size != now.rect.size)) focus = null;
        }
        _refilter();
        final p = _pendingCurrent;
        if (p != null && _isTab(p)) {
          _pendingCurrent = null;
          tabs.select(p);
        }
      case FocusRegionEvent():
        // A late one (smart left) must not paint gray on a session that is not asking. Otherwise kept
        // as A said it, window 0 (no focus window) and not-yet-listed windows included: the drawing
        // only acts on the current window with rects.
        if (!_focusWanted) return;
        focus = (window: e.window, rects: e.rects);
      case WeakEvent():
        weak = e.on;
        saving = e.on ? e.level : 0;
      case RttEvent():
        rttMs = e.ms;
      case StalledEvent():
        stalled = e.on;
      case TrafficEvent():
        bytesPerSecond = e.bytes;
        if (e.frames > 0) {
          sawFrame = true;
          quietSeconds = 0;
        } else if (sawFrame) {
          quietSeconds++;
        }
      case DisconnectedEvent():
        linkDown();
        return;
      case ClipsEvent():
        clips = e.clips;
        composer.clipArrived();
      case ComposerStateEvent():
        if (e.sending != null) composer.setSending(e.sending!);
        final d = e.done;
        if (d != null) composer.done(d.sent, d.failure);
      case ComposerDraftEvent():
        // Linux native drafts preserve inline marks; legacy native drafts carry plain text and
        // report removed chips separately. Attached drafts always use their marks.
        if (e.text != null) {
          if (detached) {
            composer.setDetachedDraft(e.text!, inline: e.inline);
          } else {
            composer.setDraft(e.text!);
          }
        }
        if (e.drop != null) composer.removeBlock(e.drop!);
      case ComposerInsertEvent():
        // A clip's 「插入」: into the draft, which opens to show it. Type-to-compose letters go to the built-in
        // input method when the editor has one in use (Android with a hardware keyboard).
        // With the panel off here (the tab just became noComposer) no editor comes to take held letters: text.
        if (e.letter && remoteIme) break;
        if (e.letter && !composer.open) onComposeKey?.call();
        if (e.letter && composerAllowed) {
          composer.typeLetters(e.insert.text ?? '');
        } else {
          composer.apply(e.insert);
        }
        if (e.letter) {
          composer.keepImeOnFocus = true;
          composer.openByLetter();
        } else {
          composer.open = true;
        }
        composer.wantFocus();
      case ComposeKeyEvent(ime: true):
        // A key typed with a Chinese local input method: the bar (or the panel) opens and the key goes into it.
        // Not when no panel is allowed here, A's focus is in a password field, or the remote input method is in use.
        if (!composerAllowed || secureFocus || remoteIme) break;
        composer.replayPending = true;
        openInline();
      case ComposeKeyEvent():
        // A letter on the picture (type-to-compose): the panel opens, takes the caret, then asks for the letter.
        // Not when the panel is off here (the tab just became noComposer): the runner drops its hold when
        // MainState sends compose:false for that picture.
        if (!composerAllowed || !composeArmed || secureFocus || remoteIme) break;
        onComposeKey?.call();
        composer.replayPending = true;
        composer.openByLetter();
        composer.wantFocus();
      case TransferStatusEvent():
        transferStatus = e.status;
      case AttachComingEvent():
        composer.attachmentsComing(e.of);
      case TransferProgressEvent():
        break; // MainState's.
      case MenuEvent():
        menu = e.items;
      case WindowVisibleEvent():
        windowVisible = e.visible;
      case DetachedEvent():
        detached = e.detached;
        windowVisible = true;
        scopeHidden = false;
        final c = e.current;
        _pendingCurrent = null;
        if (!detached && c != null) {
          // The runner names a window it had, but its table may not have reached us yet.
          _isTab(c) ? tabs.select(c) : _pendingCurrent = c;
        }
      case InputBlockedEvent():
        break; // MainState's hint.
      case InputSourceEvent():
        inputSource = (id: e.id, name: e.name, ascii: e.ascii);
        if (!e.ascii) lastInputMethod = inputSource;
      case ScreenLockedEvent():
        screenLocked = e.locked;
      case SecureFocusEvent():
        secureFocus = e.on;
      case AppStateEvent():
        final a = AppState.parse(e.json);
        if (a != null) appState = a; // a bad or oversized report is skipped
      case CoveredEvent():
      case AppOpenedEvent():
      case HostNoticeActionEvent():
        break; // MainState's notice.
      case LatchUsedEvent():
      case KeyTypedEvent():
      case VoiceKeyEvent():
        break; // the key bar's latch and fold, and the voice hotkey.
      case ClosedEvent():
        endReason = e.reason;
    }
    notifyListeners();
  }

  /// The rules changed or went off: what was inferred under them no longer stands.
  void clearAppState() {
    if (appState == null) return;
    appState = null;
    notifyListeners();
  }

  /// The link is gone: no transfer or send round is running any more.
  void linkDown() {
    appState = null; // a new link's host says it again
    focus = null;
    secureFocus = false; // a new link's host says it again when it is still so
    _focusWanted = false;
    transferStatus = null;
    rttMs = null;
    stalled = false;
    weak = false;
    saving = 0;
    composer.done(0, null);
    notifyListeners();
  }

  /// A's focus region (§6 of the focus-pane spec): null until A says, and again when it can no longer
  /// be true (link down, its window gone, smart off). Empty rects mean the whole window.
  ({int window, List<Rect> rects})? focus;

  bool _focusWanted = false;

  /// Whether A is being asked for the focus region (MainState sets it with each `set_stream`).
  /// While false, focus events are ignored; turning it off clears [focus].
  bool get focusWanted => _focusWanted;
  set focusWanted(bool v) {
    if (_focusWanted == v) return;
    _focusWanted = v;
    if (!v) clearFocus();
  }

  /// Forgets the focus region (smart left, or A is no longer asked) and tells the listeners.
  void clearFocus() {
    if (focus == null) return;
    focus = null;
    notifyListeners();
  }

  /// The user picked tab [id]: A raises it, and the stage size is judged for it at once (not while
  /// detached: then the session is not on the stage).
  void selectWindow(int id) {
    if (!_isTab(id)) return;
    _pendingCurrent = null;
    tabs.select(id);
    onSelect?.call(id);
    if (!detached) {
      for (final w in windows) {
        if (w.id == id) policy.current(w);
      }
    }
    notifyListeners();
  }

  @override
  void dispose() {
    for (final z in _zoomViews.values) {
      z.removeListener(_zooms.ping);
      z.dispose();
    }
    _zooms.dispose();
    keyLatch.dispose();
    policy.dispose();
    composer.removeListener(_composerChanged);
    composer.dispose();
    super.dispose();
  }
}
