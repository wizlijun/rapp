// Hold to talk (iOS, Android): the voice button, what a press, a slide and a release do, and where the words go
// (voice-input spec §5.1, §5.2). The drawing is in voice_overlay.dart.
import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../l10n/embed/embed_words.dart';
import '../l10n/words.dart';
import '../mobile_channel.dart';
import '../term/term_session_port.dart';
import '../ui/controls.dart';
import '../ui/main_state.dart';
import '../ui/tokens.dart';
import 'composer_model.dart';
import 'remote_session.dart';
import 'session_port.dart';
import 'stage_buttons.dart';
import 'voice_fix.dart';
import 'voice_input.dart';
import 'voice_ring.dart';

String get voiceNoResponse => embedNow.voiceButtonNoResponse;
String get linuxVoicePreparing => embedNow.voiceButtonLinuxPreparing;
String get linuxVoiceUnavailable => embedNow.voiceButtonLinuxUnavailable;
String get linuxVoiceLanguageHint => embedNow.voiceButtonLinuxLanguageHint;
String get windowsVoiceLanguageHint => embedNow.voiceButtonWindowsLanguageHint;
bool get _linux => defaultTargetPlatform == TargetPlatform.linux;
bool get _windows => defaultTargetPlatform == TargetPlatform.windows;

String get voiceBlank => embedNow.voiceButtonBlank;

/// The microphone did not come on for this press.
String get voiceNoMic => embedNow.voiceButtonNoMic;
String get voiceTooEarly => embedNow.voiceButtonTooEarly;

/// The bubble before any words: 「准备中…」 until audio comes in (say nothing yet), then 「正在听…」.
String voiceWaiting(VoiceInput voice) => voice.ready ? embedNow.voiceButtonListening : embedNow.voiceButtonGettingReady;
String get voiceBlocked => embedNow.voiceButtonBlocked;
String get voiceBusy => embedNow.voiceButtonBusy;
String get voiceKept => embedNow.voiceButtonKept;
String get voiceOfflineMissed => embedNow.voiceButtonOfflineMissed;
String get voiceWithAttachments => embedNow.voiceButtonWithAttachments;
String get voiceDenied => embedNow.voiceButtonDenied;
String get voicePreparing => embedNow.voiceButtonPreparing;
String get voiceUnavailable => embedNow.voiceButtonUnavailable;
String get voiceLanguageHint => embedNow.voiceButtonLanguageHint;

/// What the hint's 「去设置」 opens (and whether it shows at all).
enum VoiceSettings { none, privacy, language }

const _microphoneUrl = 'x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone';
const _languageUrl = 'x-apple.systempreferences:com.apple.Localization-Settings.extension';

/// What [openVoiceSettings] runs by default; tests replace it to see the button's tap arrive.
@visibleForTesting
Future<ProcessResult> Function(String, List<String>) voiceSettingsRunner = Process.run;

/// Opens System Settings (macOS) at the pane [s] names, as `openSettingsPane` does. [run] is for tests.
Future<void> openVoiceSettings(
  VoiceSettings s, {
  Future<ProcessResult> Function(String, List<String>)? run,
}) async {
  run ??= voiceSettingsRunner;
  if (_windows) {
    switch (s) {
      case VoiceSettings.none:
        return;
      case VoiceSettings.privacy:
        await run('explorer.exe', ['ms-settings:privacy-microphone']);
      case VoiceSettings.language:
        await run('explorer.exe', ['ms-settings:regionlanguage']);
    }
    return;
  }
  switch (s) {
    case VoiceSettings.none:
      return;
    case VoiceSettings.privacy:
      await run('open', [_microphoneUrl]);
    case VoiceSettings.language:
      await run('open', [_languageUrl]);
  }
}

bool get _touch => touchPlatform(defaultTargetPlatform);

/// What is said waits in [c], the writing panel of [port]'s session: it holds attachments, is still getting one, or is sending
/// some (the words would be there before them).
bool voiceWaits(SessionPort port, ComposerModel c) =>
    c.holdsAttachments || (port is TermSessionPort && c.bringing) || (c.inFlight?.attaches ?? false);

/// Sends [text] the way the writing panel does (spec §5.2). Returns the hint to show, or null when it went.
/// A blocked or busy session keeps the text at the end of the draft instead; the panel stays as it is. A terminal whose
/// panel holds attachments, or is still getting one, keeps it there too, and the panel opens: they go together
/// (session-resources spec §15).
/// [ownSend] false: not to the key's own destination ([MainState.voiceSends]), which is asking.
String? sendVoice({
  required MainState state,
  required RemoteSession session,
  required SessionPort port,
  required String text,
  VoiceOrigin voice = const VoiceOrigin(),
  bool ownSend = true,
}) {
  final t = text.trim();
  if (t.isEmpty) return voiceBlank;
  final c = session.composer;
  String keep(String hint) {
    unawaited(c.keep(t, said: true));
    if (voice.ai != null) c.pendingAi = voice.ai; // sent from the panel later, it is still the AI's text
    // And still what was heard; not from a password field, even once the focus has left it (D7).
    if (voice.ai == null && voice.heard != null) c.pendingHeard = session.secureFocus ? null : voice.heard;
    return hint;
  }

  // The app locked: nothing goes, not even to a key's own destination; the words wait in the draft (voice-keep).
  if (state.appLocked) return keep(voiceBlocked);
  // The bar is up (inline-ime §4.5): the words go in at its caret, after a composition ends (the editor queues them),
  // and go with the rest on ⏎. Offline too: they wait there.
  if (c.barShown && !state.isDetaching(session.sid)) {
    c.insert(t);
    if (voice.ai != null) c.pendingAi = voice.ai;
    if (voice.ai == null && voice.heard != null) c.pendingHeard = session.secureFocus ? null : voice.heard;
    return null;
  }
  // A key with its own destination (a phone card's reply path) takes the words as they are.
  final own = ownSend ? state.voiceSends[session.sid] : null;
  if (own != null) return own(t, voice);

  if (state.isDetaching(session.sid)) return keep(voiceBlocked);
  if (state.sendBlocked(session.sid)) {
    c.open = true; // offline: the words wait where they can be seen, and go from there once it is back (voice-keep)
    return keep(voiceBlocked);
  }
  if (c.busy) return keep(voiceBusy);
  if (voiceWaits(port, c)) {
    c.open = true;
    return keep(voiceWithAttachments);
  }
  switch (c.submitText(t, voice: voice)) {
    case SubmitPieces(:final pieces):
      session.prepareInput();
      port.composerSend(session.sid, pieces);
      return null;
    case _:
      return keep(voiceBusy);
  }
}

/// How long each hint stays once it shows (plan Global Constraints; the preparing and unavailable ones as long
/// as a put-back).
/// An engine's own hints ([VoiceInput.deniedText] / [VoiceInput.unavailableText]) stay like the denied one and
/// like a language hint, unless they are the system engine's, which keep their times.
/// The hints are words in the app's language now, not constants, so they are matched with guards (same order as before).
Duration _life(String hint, VoiceInput voice) => switch (hint) {
  _ when hint == voiceBlank => const Duration(milliseconds: 1500),
  _ when hint == voiceDenied => _windows ? const Duration(seconds: 10) : const Duration(seconds: 4),
  _ when hint == voiceLanguageHint || hint == linuxVoiceLanguageHint => const Duration(seconds: 6),
  _ when hint == linuxVoicePreparing || hint == linuxVoiceUnavailable || hint == voiceNoResponse =>
    const Duration(seconds: 4),
  _ when hint == voiceUnavailable || hint == voiceNoMic => const Duration(seconds: 2),
  _ when hint == voice.deniedText => _windows ? const Duration(seconds: 10) : const Duration(seconds: 4),
  _ when hint == voice.unavailableText => _windows ? const Duration(seconds: 8) : const Duration(seconds: 6),
  _ when hint == voice.languageHint => const Duration(seconds: 6),
  _ => const Duration(seconds: 2),
};

/// The stack's fade back in after a hold (stage_buttons.dart): a hint set then is fully there this much later.
const _stackFadeIn = Duration(milliseconds: 120);

/// One hold on the voice button: from the press, through the slide over the panel (send, 取消, 编辑), to the release.
/// Points are in the stage's coordinates (the box under [stageKey], which the overlay puts on its root).
class VoiceHold extends ChangeNotifier {
  VoiceHold({
    required this.voice,
    required this.send,
    required this.edit,
    required this.composer,
    this.onEnd,
    this.languageHintDue,
    this.languageHintShown,
    this.tidy,
    this.wouldTidy,
    this.onPress,
    this.prefetch,
    this.fix,
    this.log,
    this.keeper,
    this.offline,
    this.backup,
    this.pauseFor = const Duration(milliseconds: 800),
    this.backupEvery = const Duration(milliseconds: 500),
  });

  /// Read at each press: where this press's words go when the hold ends without being handed on — the recogniser
  /// stopped, the system took the pointer, the hotkey lost the keyboard, the widget went (a session switch, the stage
  /// turning over). It must outlive the widget: it finds the draft the words belong to when they come. Null (or
  /// a null result): [composer] as it was at the press, its panel opened.
  final void Function(String text)? Function()? keeper;

  /// The session's link is down: a recogniser that fails says the words were not taken down ([voiceOfflineMissed]).
  final bool Function()? offline;

  /// Read at each press: takes the words so far while they are said (at most every [backupEvery]), and null once
  /// they are handed on or dropped. The app quit in the middle of a sentence finds them there on its next start.
  final void Function(String? text)? Function()? backup;
  final Duration backupEvery;

  /// On-device fixing (spec D5): every word this hold shows or hands on goes through it — the bubble
  /// ([fixedText]), [prefetch], [wouldTidy], [tidy], [send], [edit] and a draft kept after a session switch.
  /// Null: the words as heard.
  final FixResult Function(String text)? fix;

  /// One line per release that was not a cancel (D14 first step, D20): native's timing, the fix's count and
  /// time, and the release to the hand-off. Counts and milliseconds only, never words.
  final void Function(String line)? log;

  /// 边说边整理 (user 2026-11-21): the words so far, for the tidy to start on unseen while they are still being
  /// said — after each [pauseFor] without new words while holding, and at once at a release (松手立刻发), before
  /// the stop is back. Null: drop it (a cancel, a release the tidy did not take). The tidy takes it at [tidy]
  /// when the final words are the same.
  final void Function(String? text)? prefetch;
  final Duration pauseFor;

  /// Offered each non-blank text a release gives (send or edit pick, the fixed words) and where the bubble stood
  /// ([bubbleAt]), with what was heard; true means it took the text (the AI tidy runs and ends the send or edit
  /// itself), and nothing else happens here.
  final bool Function(String text, VoicePick pick, Rect? at, VoiceHeard heard)? tidy;

  /// At the release, on the words so far as [fixedText] has them: true when [tidy] is likely to take them. The bubble then stays
  /// up as it is ([handingOver]) until the stop is back, so the tidy card takes its place without a gap.
  final bool Function(String text)? wouldTidy;

  /// Called at each press, before the recognizer starts (a tidy still running gives way to it).
  final VoidCallback? onPress;

  /// Called once per press when it is over: with the pick after a release has finished, with null when the start
  /// did not give `ok`, on a quick tap, or when [dispose] cuts a press short.
  final void Function(VoicePick? pick)? onEnd;

  /// True the first time a release has no other hint to show (on macOS a send only: an 编辑 hides it at once);
  /// [languageHintShown] then says it was shown.
  final bool Function()? languageHintDue;
  final void Function()? languageHintShown;

  final VoiceInput voice;

  /// The session's composer, read at each press: words that come back after this hold is gone (a session
  /// switch while the stop is out) still go to the draft they were said for.
  final ComposerModel Function() composer;

  /// Sends the text (the fixed words; [VoiceHeard] says what was heard); returns a hint to show, or null.
  final String? Function(String text, VoiceHeard heard) send;

  /// Puts the text (the fixed words) in the draft and opens the panel.
  final void Function(String text, VoiceHeard heard) edit;

  /// The overlay's root: the stage the panel is laid out in.
  final stageKey = GlobalKey();

  /// From an `ok` start until the release (or the 5 minute cap, an interruption, a pointer cancel).
  bool holding = false;
  VoicePick pick = VoicePick.send;
  String? hint;

  /// The hint offers 「去设置」.
  VoiceSettings settings = VoiceSettings.none;
  VoicePanel? panel;

  /// The voice button's own opacity, which the overlay drives while it morphs.
  final buttonOpacity = ValueNotifier<double>(1);

  /// The words bubble's global rect, set by the UI at the release, handed to [tidy].
  Rect? bubbleAt;

  /// From a release [wouldTidy] said yes to until the stop is back: the bubble stays as it is.
  bool get handingOver => _handingOver;
  bool _handingOver = false;

  /// The last release's text was taken by [tidy] (its card now stands where the bubble was).
  bool get handedOver => _handedOver;
  bool _handedOver = false;

  bool _pressed = false;
  bool _open = false; // a press whose onEnd has not been called
  bool _showing = false;
  bool _disposed = false;
  int? _pointer;
  Timer? _hintTimer;
  Timer? _pauseTimer;
  String _said = ''; // the fixed words a pause last saw
  void Function(String text)? _keep; // where this press's words go if they are not handed on
  void Function(String? text)? _backup;
  Timer? _backupTimer;
  String? _fixIn;
  FixResult? _fixOut;

  /// The words so far ([VoiceInput.text]) through [fix]; the words themselves without one. What the bubble shows.
  String get fixedText => _fixed(voice.text).text;

  // [fix] on [text], kept for the next ask of the same text (the bubble asks at each frame).
  FixResult _fixed(String text) {
    final f = fix;
    if (f == null) return FixResult(text, const []);
    if (text != _fixIn || _fixOut == null) {
      _fixOut = f(text);
      _fixIn = text;
    }
    return _fixOut!;
  }

  /// The overlay is up or still animating.
  bool get showing => _showing;
  set showing(bool v) {
    if (_showing == v) return;
    _showing = v;
    // A hint set during the release starts its time now, as the stack fades back in with it.
    final h = hint;
    if (!active && h != null && _hintTimer == null) _hintTimer = Timer(_life(h, voice) + _stackFadeIn, _clearHint);
    notifyListeners();
  }

  /// Holding, or the panel still on its way out: the rest of the stack stays hidden.
  bool get active => holding || _showing;

  /// A press on the control at [anchor] (stage coordinates); [right]: the thumb is on the stage's right half.
  /// [visible]: the part of the stage the user sees; [need]: the words' greatest height (see [VoicePanel]).
  Future<void> down(Rect anchor, Size stage, bool right, {Rect? visible, double need = 0}) async {
    if (_pressed || holding || voice.phase != VoicePhase.idle) return;
    panel = VoicePanel(stage: stage, anchor: anchor, right: right, visible: visible, need: need);
    await start();
  }

  /// The press without a panel (the Mac button and hotkey).
  Future<void> start() async {
    if (_pressed || holding || voice.phase != VoicePhase.idle) return;
    _pressed = true;
    onPress?.call();
    _open = true;
    final pressed = composer();
    _keep = keeper?.call() ??
        (t) {
          unawaited(pressed.keep(t, said: true));
          pressed.open = true;
        };
    _backup = backup?.call();
    _fixIn = _fixOut = null; // the rules may have changed since the last hold (a lesson applies at once)
    pick = VoicePick.send;
    _setHint(null);
    final r = await voice.start();
    if (_disposed) return;
    // Let go while the start was on its way: still surface a permission denial with 「去设置」.
    if (!_pressed) {
      if (r == VoiceStart.denied) {
        _setHint(voice.deniedText ?? voiceDenied, settings: VoiceSettings.privacy);
      }
      _end(null);
      return;
    }
    switch (r) {
      case VoiceStart.ok:
        holding = true;
        voice.onMaxLength = _release;
        voice.onError = interrupt;
        _said = fixedText;
        if (prefetch != null || _backup != null) voice.addListener(_onWords);
        // The haptic says 「说吧」: it waits for the audio, not for the recogniser's start (voice-ready design §3.1).
        voice.onReady = _onReady;
        notifyListeners();
        if (voice.ready) _onReady();
      case VoiceStart.asked:
        _pressed = false;
        _end(null);
      case VoiceStart.cancelled:
        _pressed = false;
        _end(null);
      case VoiceStart.denied:
        _pressed = false;
        _setHint(voice.deniedText ?? voiceDenied, settings: VoiceSettings.privacy);
        _end(null);
      case VoiceStart.preparing:
        _pressed = false;
        _setHint(_linux ? linuxVoicePreparing : voicePreparing);
        _end(null);
      case VoiceStart.unavailable:
        _pressed = false;
        if (offline?.call() ?? false) {
          _setHint(voiceOfflineMissed); // a recogniser that needs the network: plainly, nothing is being taken down
        } else {
          _setHint(
            voice.unavailableText ?? (_linux ? linuxVoiceUnavailable : voiceUnavailable),
            settings: _windows ? VoiceSettings.privacy : VoiceSettings.none,
          );
        }
        _end(null);
      case VoiceStart.noResponse:
        _pressed = false;
        _setHint((offline?.call() ?? false) ? voiceOfflineMissed : voiceNoResponse);
        _end(null);
    }
  }

  void _end(VoicePick? p) {
    if (!_open) return;
    _open = false;
    onEnd?.call(p);
  }

  /// While holding, moves the pick (a key or the mouse on a band). No haptics.
  void choose(VoicePick p) {
    if (!holding || p == pick) return;
    pick = p;
    notifyListeners();
  }

  /// Ends the press on [p]: while holding, a release on it; before the hold, 取消 cancels and the rest is a release.
  void finish(VoicePick p) {
    if (holding) {
      pick = p;
      unawaited(_release());
    } else if (_pressed) {
      if (p == VoicePick.cancel) {
        cancel();
      } else {
        up();
      }
    }
  }

  void move(Offset p) {
    final r = panel;
    if (!holding || r == null) return;
    final n = r.pick(p);
    if (n == pick) return;
    pick = n;
    if (_touch) unawaited(HapticFeedback.selectionClick());
    notifyListeners();
  }

  void up() {
    if (holding) {
      _release();
    } else if (_pressed) {
      // A quick tap: the start is still pending; this stop makes it cancel the recogniser.
      _pressed = false;
      if (voice.phase == VoicePhase.starting) unawaited(voice.stop());
    }
  }

  /// The user's own 取消 (or a press that never started): what was said goes.
  void cancel() {
    if (holding) {
      pick = VoicePick.cancel;
      _release();
    } else if (_pressed) {
      _pressed = false;
      if (voice.phase == VoicePhase.starting) unawaited(voice.cancel());
    }
  }

  /// The hold ends without the user's say: the recogniser stopped by itself ([code] its word; a call or leaving the
  /// app is `interrupted`), the system took the pointer, the hotkey lost the keyboard. Nothing is sent; the words
  /// heard so far go to the draft ([keeper]) and the hint says so. With none heard: a failed recogniser says 没听清
  /// (断线中，这段没记下 while the link is down), the rest nothing. Before the start is back it is a plain [cancel].
  void interrupt([String code = 'interrupted']) {
    if (!holding) return cancel();
    final said = fixedText.trim();
    if (said.isNotEmpty) _keep?.call(said);
    pick = VoicePick.cancel;
    unawaited(_release());
    if (said.isNotEmpty) {
      _setHint(voiceKept);
    } else if (code != 'interrupted' && (offline?.call() ?? false)) {
      _setHint(voiceOfflineMissed);
    } else if (code != 'interrupted') {
      _setHint(code == 'mic' ? voiceNoMic : voiceBlank);
    }
  }

  // Audio is coming in: 「准备中…」 turns 「正在听…」 and a touch press feels it.
  void _onReady() {
    if (!holding) return;
    if (_touch) unawaited(HapticFeedback.mediumImpact());
    notifyListeners();
  }

  // New words while holding: the prefetch waits for the next pause; the backup takes them a moment later.
  void _onWords() {
    if (!holding) return;
    final said = fixedText;
    if (said == _said) return;
    _said = said;
    if (_backup != null && said.trim().isNotEmpty) {
      _backupTimer ??= Timer(backupEvery, () {
        _backupTimer = null;
        if (holding && _said.trim().isNotEmpty) _backup?.call(_said);
      });
    }
    if (prefetch == null) return;
    _pauseTimer?.cancel();
    _pauseTimer = Timer(pauseFor, () {
      _pauseTimer = null;
      if (holding && _said.trim().isNotEmpty) prefetch?.call(_said);
    });
  }

  void _stopListening() {
    _pauseTimer?.cancel();
    _pauseTimer = null;
    _backupTimer?.cancel();
    _backupTimer = null;
    voice.removeListener(_onWords);
  }

  // The words of this press are handed on (sent, in a draft) or dropped: the backup has nothing to keep.
  void _unbackup() {
    final b = _backup;
    _backup = null;
    b?.call(null);
  }

  Future<void> _release() async {
    if (!holding) return;
    final released = Stopwatch()..start();
    holding = false;
    _pressed = false;
    voice.onMaxLength = null;
    voice.onError = null;
    voice.onReady = null;
    _stopListening();
    // Let go (to send or edit) before any audio came in: nothing was heard, and what was said is lost. A cancel,
    // and a hint on when to start (voice-ready design §3.1). A 取消 or an interruption keeps its own way.
    final early = !voice.ready && pick != VoicePick.cancel;
    final heldMs = voice.sinceStart.inMilliseconds;
    if (early) pick = VoicePick.cancel;
    final which = pick;
    final said = fixedText;
    if (which == VoicePick.cancel) {
      prefetch?.call(null);
    } else if (said.trim().isNotEmpty) {
      prefetch?.call(said);
    }
    final keep = _keep;
    _handedOver = false;
    _handingOver = which != VoicePick.cancel && tidy != null && (wouldTidy?.call(said) ?? false);
    notifyListeners();
    switch (which) {
      case VoicePick.cancel:
        _unbackup();
        await voice.cancel();
        if (early) {
          log?.call('voice: released before any audio, ${heldMs}ms after the press');
          _setHint(voiceTooEarly);
        }
      case VoicePick.send || VoicePick.edit:
        final words = await voice.stop();
        // Run once more on the final words, timed for the log (the last partial's result is not reused).
        final fixing = Stopwatch()..start();
        final r = fix?.call(words) ?? FixResult(words, const []);
        fixing.stop();
        if (fix != null) {
          _fixIn = words;
          _fixOut = r;
        }
        final text = r.text;
        // Trimmed like the text that goes (sendVoice trims it): else the recorder sees heard ≠ sent and writes a
        // fix.heard for words nothing fixed (D19).
        final heard = VoiceHeard(heard: words.trim(), fixed: text.trim());
        // The words are handed on from here: the release to now is the log's `out`.
        final out = released.elapsedMilliseconds;
        if (_disposed) {
          // The session switched meanwhile: keep the words in its draft rather than lose them.
          prefetch?.call(null);
          if (text.trim().isNotEmpty) keep?.call(text);
          _unbackup();
          _logRelease(r, fixing, out);
          return;
        }
        // Taken by the tidy: it sends or edits when it is done, and no language hint shows over its card.
        final taken = text.trim().isNotEmpty && (tidy?.call(text, which, bubbleAt, heard) ?? false);
        if (!taken) prefetch?.call(null);
        _handedOver = taken;
        if (_handingOver) {
          _handingOver = false;
          notifyListeners();
        }
        if (taken) {
        } else if (which == VoicePick.send) {
          _setHint(send(text, heard));
        } else if (text.trim().isEmpty) {
          _setHint(voiceBlank);
        } else {
          edit(text, heard);
        }
        _unbackup();
        _logRelease(r, fixing, out);
        // R14, narrowed on macOS: an 编辑 opens the panel, which takes the stage row in the same frame, so the
        // hint could never paint there; it stays due for the next send. iOS and Android share the mobile shells, where it paints.
        final mobile = defaultTargetPlatform == TargetPlatform.iOS || defaultTargetPlatform == TargetPlatform.android;
        if (!taken && hint == null && (which == VoicePick.send || mobile) && (languageHintDue?.call() ?? false)) {
          final own = voice.languageHint;
          _setHint(
              own ?? (_linux ? linuxVoiceLanguageHint : (_windows ? windowsVoiceLanguageHint : voiceLanguageHint)),
              settings: own != null || _linux || _windows ? VoiceSettings.none : VoiceSettings.language);
          languageHintShown?.call();
        }
    }
    if (!_disposed) _end(which);
  }

  // [out]: the release to the hand-off (the call to [tidy], [send] or [edit], the draft, or 没听清), in ms.
  void _logRelease(FixResult r, Stopwatch fixing, int out) {
    final l = log;
    if (l == null) return;
    final t = voice.lastTiming;
    final fixMs = (fixing.elapsedMicroseconds / 1000).toStringAsFixed(2);
    final ready = voice.lastReady;
    l('voice: ready ${ready == null ? '-' : '${ready.ms}ms${ready.fallback ? ' (fallback)' : ''}'}, '
        'first ${t?.firstPartialMs ?? '-'}ms, tail ${voice.lastTail.inMilliseconds}ms, final ${t?.finalMs ?? '-'}ms, '
        'fix ${r.changes.length} in ${fixMs}ms, out ${out}ms');
  }

  /// While the stack is hidden (a hold, its release) the hint waits; its time starts when it shows.
  void _setHint(String? h, {VoiceSettings settings = VoiceSettings.none}) {
    _hintTimer?.cancel();
    _hintTimer = null;
    if (h == null && hint == null) return;
    hint = h;
    this.settings = h != null ? settings : VoiceSettings.none;
    if (h != null && !active) _hintTimer = Timer(_life(h, voice), _clearHint);
    notifyListeners();
  }

  void _clearHint() => _setHint(null);

  @override
  void dispose() {
    _disposed = true;
    _hintTimer?.cancel();
    _stopListening();
    if (holding || _pressed) prefetch?.call(null);
    if (holding || _pressed) {
      // Cut short by the widget going (a session switch, the stage turning over): what was said so far stays, in
      // the draft it was said for. A finger still down finds nothing to release.
      final said = holding ? fixedText.trim() : '';
      if (said.isNotEmpty) _keep?.call(said);
      _unbackup();
      holding = false;
      _pressed = false;
      voice.onMaxLength = null;
      voice.onError = null;
      voice.onReady = null;
      unawaited(voice.cancel());
    }
    _end(null);
    buttonOpacity.dispose();
    super.dispose();
  }
}

/// The square voice button ([stageButtonSize]) at the bottom of the stage stack. It feeds [hold] and fades out as the panel's send bar takes its place.
Widget voiceButton(VoiceHold hold) => voiceHoldArea(
  hold,
  child: ValueListenableBuilder<double>(
    valueListenable: hold.buttonOpacity,
    builder: (context, o, child) => Opacity(opacity: o, child: child),
    child: Builder(
      builder: (context) => RappButton.stage(
        key: const Key('voice-hold'),
        label: context.embedWords.voiceButtonVoice,
        icon: Icons.mic_none,
        size: stageButtonSize,
        // A no-op keeps the enabled look; the Listener above does the work.
        onPressed: () {},
      ),
    ),
  ),
);

/// The pointer handling of a voice button, around [child]: a press starts [hold], a slide moves its pick, a release
/// or a cancel ends it. Points are taken in the stage's coordinates; the panel stands on the button's own box, or on
/// [around]'s (the row the button shares, so the panel is the same whatever stands beside it).
Widget voiceHoldArea(VoiceHold hold, {BuildContext? around, required Widget child}) => Builder(
  builder: (context) {
    RenderBox? stage() => hold.stageKey.currentContext?.findRenderObject() as RenderBox?;
    return Listener(
      onPointerDown: (e) {
        if (hold._pointer != null) return;
        final s = stage();
        final me = (around ?? context).findRenderObject() as RenderBox?;
        if (s == null || me == null || !s.hasSize) return;
        hold._pointer = e.pointer;
        final anchor = s.globalToLocal(me.localToGlobal(Offset.zero)) & me.size;
        unawaited(hold.down(anchor, s.size, anchor.center.dx > s.size.width / 2,
            visible: voiceVisibleIn(context, s), need: voiceTouchNeed(MediaQuery.textScalerOf(context))));
      },
      onPointerMove: (e) {
        final s = stage();
        if (e.pointer == hold._pointer && s != null) hold.move(s.globalToLocal(e.position));
      },
      onPointerUp: (e) {
        if (e.pointer != hold._pointer) return;
        hold._pointer = null;
        hold.up();
      },
      // The system took the pointer (a call, a pull-down): not the user's 取消, so the words stay.
      onPointerCancel: (e) {
        if (e.pointer != hold._pointer) return;
        hold._pointer = null;
        hold.interrupt();
      },
      child: child,
    );
  },
);

/// The part of [box] (a stage) the user can see, in its own coordinates: less the status bar, the keyboard and
/// whatever of it lies off the screen (SF-261213-19).
/// [size]: the box's size when it is being laid out (its own may not be read then).
Rect voiceVisibleIn(BuildContext context, RenderBox box, [Size? size]) {
  final all = Offset.zero & (size ?? box.size);
  final mq = MediaQuery.maybeOf(context);
  if (mq == null || !box.attached) return all;
  final screen = voiceScreen(mq.size, mq.padding, mq.viewInsets);
  final at = box.localToGlobal(Offset.zero);
  final v = screen.shift(-at).intersect(all);
  return v.width <= 0 || v.height <= 0 ? all : v;
}

/// The touch bubble's greatest height: four lines, the level bars, 12 above and below.
double voiceTouchNeed(TextScaler scaler) => voiceBubbleHeight(voiceLineHeight(scaler));

/// The small bubble after a release (spec §5.1 「松手后的提示」): 没听清, a put-back, a permission or a not-yet.
/// With [maxWidth] (the Mac's stage row) the text wraps to fit, so 「去设置」 always stays in view.
Widget voiceHint(VoiceHold hold, {double? maxWidth}) => Builder(
  builder: (context) {
    final t = RappTokens.of(context);
    // iOS only has a pane for the permission; the language one is a hint to read.
    final button = hold.settings == VoiceSettings.privacy || (hold.settings == VoiceSettings.language && !_touch);
    final text = Text(hold.hint ?? '', style: TextStyle(color: t.text));
    final box = DecoratedBox(
      key: const Key('voice-hint'),
      decoration: BoxDecoration(
        // The raise colour on the opaque float surface, as the stage buttons: no picture shows through.
        color: Color.alphaBlend(t.raise.first, t.float.first),
        border: t.frame(),
        borderRadius: BorderRadius.circular(t.r),
      ),
      child: Padding(
        padding: EdgeInsets.fromLTRB(12, button ? 4 : 8, button ? 4 : 12, button ? 4 : 8),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (maxWidth != null) Flexible(child: text) else text,
            if (button) ...[
              const SizedBox(width: 8),
              RappButton.secondary(
                key: const Key('voice-settings'),
                label: context.embedWords.voiceButtonOpenSettings,
                onPicture: true,
                onPressed: () => unawaited(_touch ? mobileChannel.openSettings() : openVoiceSettings(hold.settings)),
              ),
            ],
          ],
        ),
      ),
    );
    return maxWidth == null ? box : ConstrainedBox(constraints: BoxConstraints(maxWidth: maxWidth), child: box);
  },
);
