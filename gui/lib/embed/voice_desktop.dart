// Hold to talk on the Mac stage: the 按住说话 button at the right end of the composer row, the bubble above it,
// the 编辑 / 取消 targets, and the hotkey's events driving the same hold. The hold itself is [VoiceHold].
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/gestures.dart' show kPrimaryButton;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../l10n/words.dart';
import '../ui/controls.dart';
import '../ui/main_state.dart';
import '../ui/tokens.dart';
import 'composer_model.dart' show VoiceOrigin;
import 'remote_session.dart';
import 'session_port.dart';
import 'voice_button.dart';
import 'voice_input.dart';
import 'voice_key_gate.dart';
import 'voice_overlay.dart';
import 'voice_ring.dart';

/// Where the pointer is: on a target (each inflated by 6), else the button, which sends.
VoicePick desktopPick(Offset p, Rect cancel, Rect edit) {
  if (cancel.inflate(6).contains(p)) return VoicePick.cancel;
  if (edit.inflate(6).contains(p)) return VoicePick.edit;
  return VoicePick.send;
}

const _fade = Duration(milliseconds: 120);
const _rise = Duration(milliseconds: 160);
const _bars = 24;

/// What the bubble and the hint keep clear on the stage's left.
const _leftClear = 20.0;

/// The column's distance from the row (above it, or below).
const _above = 8.0;

/// Kept from the window's sides.
const _edge = 8.0;

/// The column (or the hint) at the row's right end: [_above] over the row's [top], or under its [bottom] when
/// [below]; right-aligned to [right] but kept [_edge] inside [visible] (SF-261213-19).
class _Place extends SingleChildLayoutDelegate {
  _Place({required this.right, required this.top, required this.bottom, required this.visible, required this.below});

  final double right, top, bottom;
  final Rect visible;
  final bool below;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints constraints) =>
      BoxConstraints(maxWidth: math.max(0.0, visible.width - 2 * _edge));

  @override
  Offset getPositionForChild(Size size, Size child) {
    final double x = (right - child.width).clamp(visible.left + _edge, math.max(visible.left + _edge, visible.right - _edge - child.width));
    final y = below ? bottom + _above : top - _above - child.height;
    return Offset(x, y.clamp(visible.top, math.max(visible.top, visible.bottom - child.height)));
  }

  @override
  bool shouldRelayout(_Place old) =>
      old.right != right || old.top != top || old.bottom != bottom || old.visible != visible || old.below != below;
}

/// The row's right end: [others] (the rest of the row) then the 按住说话 button. Owns the session's [VoiceHold].
class DesktopVoice extends StatefulWidget {
  const DesktopVoice({
    super.key,
    required this.state,
    required this.session,
    required this.port,
    required this.maxWidth,
    required this.others,
  });

  final MainState state;
  final RemoteSession session;
  final SessionPort port;

  /// The width the row's column may take: the stage less the row's right inset (12, or the key row's).
  /// The bubble and the hint keep 20 clear on the left, so without the key row the bubble is the spec's
  /// `min(stage − 32, 480)`.
  final double maxWidth;

  /// The row's other items, which fade out while a hold is on.
  final List<Widget> others;

  @override
  State<DesktopVoice> createState() => _DesktopVoiceState();
}

class _DesktopVoiceState extends State<DesktopVoice> with SingleTickerProviderStateMixin {
  late final VoiceHold _hold;

  /// Kept: 「内置语音输入」 may go off (`state.voice` null) before this is taken away.
  late final VoiceInput _voice = _state.voice!;
  // Always shown: what it holds (the column, the hint or nothing) is built with the row.
  final _portal = OverlayPortalController()..show();
  StreamSubscription<(Object, VoiceKeyPhase)>? _keys;
  final _editBox = GlobalKey();
  final _cancelBox = GlobalKey();
  final _bubbleBox = GlobalKey();
  bool _handing = false;
  bool _mouse = false;
  int? _pointer;
  List<double> _levels = List.filled(_bars, 0);

  // The column's exit after a release: 1 is fully there. [VoiceHold.showing] holds the rest of the row back meanwhile.
  late final AnimationController _exit = AnimationController(vsync: this, duration: _rise, value: 1);
  bool _up = false;
  bool _gone = false;
  bool _reduced = false;
  VoicePick _released = VoicePick.send;
  String _said = '';

  // The side the column took at this hold's press (SF-261213-19): null until it is placed, then kept unless the
  // window or the keyboard leaves it too little room. [_placedIn]: the visible window it was placed in.
  bool? _below;
  Rect? _placedIn;

  MainState get _state => widget.state;
  Object get _sid => widget.session.sid;

  @override
  void initState() {
    super.initState();
    final voice = _voice;
    _hold = VoiceHold(
      voice: voice,
      // The widget, not the first one: a rebuild may bring a new port for the same session.
      send: (text, heard) => sendVoice(
          state: widget.state, session: widget.session, port: widget.port, text: text, voice: VoiceOrigin(heard: heard)),
      edit: (text, heard) {
        final c = widget.session.composer;
        unawaited(c.keep(text, said: true));
        // Words said into a password field are not learned, even once the focus has left it (D7).
        c.pendingHeard = widget.session.secureFocus ? null : heard;
        c.open = true;
      },
      composer: () => widget.session.composer,
      tidy: (text, pick, at, heard) =>
          widget.state.tidyOf(widget.session.sid).begin(text, pick, at: at, heard: heard.heard),
      fix: (t) => widget.state.voiceFix(widget.session.sid, t),
      log: widget.state.voiceLog,
      keeper: () => widget.state.voiceKeeper(widget.session.sid),
      backup: () => widget.state.voiceBackup(widget.session.sid),
      offline: () => widget.state.linkDown(widget.session.sid),
      wouldTidy: (text) => widget.state.tidyOf(widget.session.sid).would(text),
      onPress: () => widget.state.tidyIfAny(widget.session.sid)?.interrupt(),
      prefetch: (t) => t == null
          ? widget.state.tidyIfAny(widget.session.sid)?.prefetch(null)
          : widget.state.tidyOf(widget.session.sid).prefetch(t),
      onEnd: _ended,
      languageHintDue: () => !widget.state.prefs.voiceLanguageHintShown,
      languageHintShown: widget.state.voiceLanguageHintDone,
    );
    _hold.addListener(_onHold);
    voice.level.addListener(_onLevel);
    _keys = _state.voiceKeys.listen(_onKey);
    _exit.addStatusListener(_onExit);
  }

  @override
  void didUpdateWidget(DesktopVoice old) {
    super.didUpdateWidget(old);
    // A reconnect's new sid under a mouse hold: the terminal stage that swallows the keys meanwhile goes by sid.
    if (_mouse && _state.voiceMouseHold == old.session.sid) _state.voiceMouseHold = _sid;
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _reduced = MediaQuery.disableAnimationsOf(context);
    _eink = Theme.of(context).extension<RappTokens>()?.eink == true;
  }

  /// Paper: the level bars lie still (a live waveform is a smear on e-ink).
  bool _eink = false;

  void _onExit(AnimationStatus s) {
    if (s == AnimationStatus.dismissed && !_up) _hold.showing = false;
  }

  @override
  void dispose() {
    _gone = true;
    _exit.dispose();
    _keys?.cancel();
    HardwareKeyboard.instance.removeHandler(_onKeyEvent);
    _clearMouseHold();
    _voice.level.removeListener(_onLevel);
    _hold.removeListener(_onHold);
    _hold.dispose();
    super.dispose();
  }

  void _ended(VoicePick? p) {
    final mouse = _mouse;
    _mouse = false;
    _pointer = null;
    _clearMouseHold();
    HardwareKeyboard.instance.removeHandler(_onKeyEvent);
    _state.voiceEnd(_sid);
    if (_gone) return; // a dispose cut it short: nothing to give focus back to
    // A mouse press blurred the picture: it gets focus back unless the panel took it (R17).
    // The hotkey never blurred it, so it only refocuses where it did before.
    final panel = p == VoicePick.edit && widget.session.composer.open;
    if (mouse ? !panel : (p == VoicePick.send || p == VoicePick.cancel)) _state.focusPicture(_sid);
  }

  void _clearMouseHold() {
    if (_state.voiceMouseHold == _sid) _state.voiceMouseHold = null;
  }

  void _onHold() {
    if (_hold.holding && !_up) {
      _up = true;
      _levels = List.filled(_bars, 0);
      _said = '';
      _below = null;
      _exit.value = 1;
      if (_hold.showing) _hold.showing = false;
    } else if (!_hold.holding && _up) {
      _up = false;
      _released = _hold.pick;
      _hold.bubbleAt = _rectOf(_bubbleBox);
      if (_hold.handingOver) {
        // The tidy will likely take the words: the bubble stays as it is until its card stands in its place.
        _handing = true;
        _hold.showing = true;
        _exit.value = 1;
      } else {
        _goOut();
      }
    } else if (_handing && !_hold.handingOver) {
      _handing = false;
      if (_hold.handedOver) {
        // The card is in this frame, where the bubble was.
        _exit.value = 0;
        _hold.showing = false;
      } else {
        _goOut();
      }
    }
    if (!_hold.holding) _levels = List.filled(_bars, 0);
  }

  // Instant with reduced motion; else the column stays up, fading (a send also rises), while the row waits.
  void _goOut() {
    if (_reduced) {
      _hold.showing = false;
      return;
    }
    _hold.showing = true;
    _exit.value = 1;
    unawaited(_exit.reverse());
  }

  void _onLevel() {
    if (!_hold.holding || _hold.pick == VoicePick.cancel || _eink) return;
    if (mounted) setState(() => _levels = [..._levels.skip(1), _voice.level.value]);
  }

  void _onKey((Object, VoiceKeyPhase) e) {
    // By session, not sid: a hold that began before a reconnect ends with a phase that names the new sid, or the old.
    if (!_state.sameSession(e.$1, _sid)) return;
    switch (e.$2) {
      case VoiceKeyPhase.start:
        if (_mouse) return; // the text area open or not, as a mouse hold (and iOS)
        unawaited(_hold.start());
      case VoiceKeyPhase.release:
        _hold.finish(VoicePick.send);
      case VoiceKeyPhase.cancel:
        _hold.finish(VoicePick.cancel);
      case VoiceKeyPhase.edit:
        _hold.finish(VoicePick.edit);
      case VoiceKeyPhase.interrupt:
        _hold.interrupt();
    }
  }

  // Only while a mouse hold is on: Esc cancels, Tab edits.
  bool _onKeyEvent(KeyEvent e) {
    if (e is! KeyDownEvent) return false;
    if (e.logicalKey == LogicalKeyboardKey.escape) {
      _hold.finish(VoicePick.cancel);
      return true;
    }
    if (e.logicalKey == LogicalKeyboardKey.tab) {
      _hold.finish(VoicePick.edit);
      return true;
    }
    return false;
  }

  Rect? _rectOf(GlobalKey k) {
    final box = k.currentContext?.findRenderObject() as RenderBox?;
    if (box == null || !box.attached || !box.hasSize) return null;
    return box.localToGlobal(Offset.zero) & box.size;
  }

  void _down(PointerDownEvent e) {
    if (_pointer != null || _mouse || _hold.active || e.buttons & kPrimaryButton == 0) return;
    // A recogniser still busy (an old stop out) would refuse the start and never end the press.
    if (_voice.phase != VoicePhase.idle) return;
    _pointer = e.pointer;
    _mouse = true;
    _state.voiceMouseHold = _sid;
    _state.holdForPanel(widget.session);
    HardwareKeyboard.instance.addHandler(_onKeyEvent);
    unawaited(_hold.start());
  }

  void _move(PointerMoveEvent e) {
    if (e.pointer != _pointer) return;
    final c = _rectOf(_cancelBox), ed = _rectOf(_editBox);
    _hold.choose(c == null || ed == null ? VoicePick.send : desktopPick(e.position, c, ed));
  }

  void _lift(PointerEvent e) {
    if (e.pointer != _pointer) return;
    _pointer = null;
    // The system took the pointer: not the user's 取消, so the words stay (voice-keep).
    if (e is PointerCancelEvent) return _hold.interrupt();
    _hold.finish(_hold.pick);
  }

  @override
  Widget build(BuildContext context) {
    final voice = _voice;
    final reduced = MediaQuery.disableAnimationsOf(context);
    return ListenableBuilder(
      listenable: Listenable.merge([_hold, voice]),
      builder: (context, _) {
        final active = _hold.active;
        // The bubble, the targets and the hint stand 8 above the row's right end, in the overlay: the input block
        // (drawn over the corner row) must not cover them (input-dock final review). With no room above (the row at
        // the window's top), 8 below it instead, in mirror order (SF-261213-19); kept inside the window sideways.
        return OverlayPortal.overlayChildLayoutBuilder(
          controller: _portal,
          overlayChildBuilder: (context, info) {
            if (!active && _hold.hint == null) return const SizedBox.shrink();
            final m = info.childPaintTransform;
            final top = MatrixUtils.transformPoint(m, Offset(info.childSize.width, 0));
            final foot = MatrixUtils.transformPoint(m, Offset(info.childSize.width, info.childSize.height));
            final mq = MediaQuery.of(context);
            final all = Offset.zero & info.overlaySize;
            var visible = voiceScreen(mq.size, mq.padding, mq.viewInsets).intersect(all);
            if (visible.width <= 0 || visible.height <= 0) visible = all;
            final scaler = mq.textScaler;
            final up = top.dy - _above - visible.top, down = visible.bottom - foot.dy - _above;
            final Widget child;
            final bool below;
            if (active) {
              final need = _columnNeed(scaler);
              below = _side(up, down, need, visible);
              final room = below ? down : up;
              final line = voiceLineHeight(scaler);
              final lines = voiceBubbleLines(room - (need - voiceBubbleHeight(line, pad: 32)), line, pad: 32);
              child = _column(context, reduced, below, lines);
            } else {
              final need = 8 + 2 * scaler.scale(14) * 1.4;
              below = up < need && down > up;
              child = voiceHint(_hold, maxWidth: math.max(0.0, widget.maxWidth - _leftClear));
            }
            return CustomSingleChildLayout(
              delegate: _Place(right: top.dx, top: top.dy, bottom: foot.dy, visible: visible, below: below),
              child: KeyedSubtree(key: const Key('voice-above'), child: child),
            );
          },
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              AnimatedOpacity(
                opacity: active ? 0 : 1,
                duration: reduced ? Duration.zero : _fade,
                child: IgnorePointer(
                  ignoring: active,
                  child: Listener(
                    onPointerDown: (_) => _state.holdForPanel(widget.session),
                    child: Row(mainAxisSize: MainAxisSize.min, children: [...widget.others, const SizedBox(width: 8)]),
                  ),
                ),
              ),
              Listener(
                onPointerDown: _down,
                onPointerMove: _move,
                onPointerUp: _lift,
                onPointerCancel: _lift,
                child: Tooltip(
                  message: context.embedWords.voiceDesktopHoldToTalk,
                  triggerMode: TooltipTriggerMode.manual,
                  child: RappButton.secondary(
                    key: const Key('voice-hold'),
                    label: context.embedWords.voiceDesktopHoldToTalk,
                    semanticLabel: context.embedWords.voiceButtonVoice,
                    icon: _hold.holding ? Icons.mic : Icons.mic_none,
                    onPicture: true,
                    seeThrough: true,
                    // A no-op keeps the enabled look; the Listener does the work.
                    onPressed: () {},
                  ),
                ),
              ),
            ],
          ),
        );
      },
    );
  }

  // The column's greatest height: the bubble at four lines, 8, the targets, 4, the hint.
  double _columnNeed(TextScaler s) =>
      voiceBubbleHeight(voiceLineHeight(s), pad: 32) + 8 + (12 + s.scale(15) * 1.4) + 4 + (4 + s.scale(13) * 1.4);

  // Above unless it has less than [need] there: the side is chosen at the press and kept while it still has room.
  bool _side(double up, double down, double need, Rect visible) {
    var b = _below;
    if (b == null || (visible != _placedIn && (b ? down : up) < need)) {
      b = up >= need ? false : (down >= need ? true : down > up);
    }
    _placedIn = visible;
    return _below = b;
  }

  Widget _column(BuildContext context, bool reduced, bool below, int lines) {
    final t = RappTokens.of(context);
    final pick = _hold.holding ? _hold.pick : _released;
    final targets = Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        _target(t, const Key('voice-edit'), _editBox, Icons.edit_outlined, context.embedWords.voiceOverlayEdit, 'Tab', pick == VoicePick.edit),
        const SizedBox(width: 8),
        _target(t, const Key('voice-cancel'), _cancelBox, Icons.close, context.commonWords.cancel, 'Esc', pick == VoicePick.cancel),
      ],
    );
    final hint = DecoratedBox(
      key: const Key('voice-line'),
      decoration: t.floatBox(),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
        child: Text(voiceHintLine(pick, below: below), style: TextStyle(color: t.text, fontSize: 13, height: 1.4)),
      ),
    );
    final width = (widget.maxWidth - _leftClear).clamp(0.0, 480.0);
    final bubble = _bubble(context, t, pick, width, lines);
    return TweenAnimationBuilder<double>(
      tween: Tween(begin: reduced ? 1 : 0, end: 1),
      duration: reduced ? Duration.zero : _rise,
      curve: Curves.easeOut,
      builder: (context, v, child) => AnimatedBuilder(
        animation: _exit,
        builder: (context, _) {
          // Out: a send rises as it fades; 取消 and 编辑 fade where they are.
          final o = _exit.value;
          final rise = _hold.holding || pick != VoicePick.send ? 0.0 : -8 * (1 - o);
          // In: out of the row, up (or down when the column is below it).
          return Opacity(
            opacity: v * o,
            child: Transform.translate(offset: Offset(0, (below ? -8 : 8) * (1 - v) + rise), child: child),
          );
        },
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.end,
        // The hint nearest the row, the bubble farthest, on either side.
        children: below
            ? [hint, const SizedBox(height: 4), targets, const SizedBox(height: 8), bubble]
            : [bubble, const SizedBox(height: 8), targets, const SizedBox(height: 4), hint],
      ),
    );
  }

  Widget _target(RappTokens t, Key key, GlobalKey box, IconData icon, String label, String keyName, bool on) =>
      KeyedSubtree(
        key: key,
        child: Container(
          key: box,
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
          decoration: BoxDecoration(
            color: on ? t.accent : Color.alphaBlend(t.raise.first, t.float.first),
            border: t.frame(on ? t.accent : t.line),
            borderRadius: BorderRadius.circular(t.r),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(icon, size: 16, color: on ? t.accentInk : t.text),
              const SizedBox(width: 4),
              Text(label, style: TextStyle(color: on ? t.accentInk : t.text, fontSize: 15)),
              const SizedBox(width: 6),
              Text(keyName, style: TextStyle(color: on ? t.accentInk : t.muted, fontSize: 12)),
            ],
          ),
        ),
      );

  Widget _bubble(BuildContext context, RappTokens t, VoicePick pick, double width, int lines) {
    final voice = _voice;
    final (fill, ink, border) = switch (pick) {
      VoicePick.send => (t.text, t.bg, null),
      VoicePick.cancel => (t.raise.first, t.muted, t.line),
      VoicePick.edit => (t.float.first, t.text, t.text),
    };
    // Paper: bold, so the four-line cut is measured as it is drawn.
    final style = TextStyle(color: ink, fontSize: 17, height: 1.35, fontWeight: t.eink ? FontWeight.w700 : null);
    // Holding: the live words. Going out: the last of them (a cancel has cleared the recogniser's).
    final said = _hold.holding ? (_said = _hold.fixedText) : _said;
    final words = said.isEmpty ? voiceWaiting(voice) : voiceTail(said, DefaultTextStyle.of(context).style.merge(style), width - 32, MediaQuery.textScalerOf(context), lines: lines);
    return KeyedSubtree(
      key: _bubbleBox,
      child: CustomPaint(
        key: const Key('voice-bubble'),
        painter: VoiceBubbleFrame(
          fill: fill,
          border: border,
          dashed: pick == VoicePick.edit,
          right: true,
          radius: t.r,
          tail: false,
          stroke: t.stroke,
        ),
        child: SizedBox(
          width: width,
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                pick == VoicePick.edit
                    ? Text.rich(
                        TextSpan(
                          text: words,
                          children: [
                            WidgetSpan(
                              alignment: PlaceholderAlignment.middle,
                              child: SizedBox(width: t.eink ? 2 : 1.5, height: 20, child: ColoredBox(color: t.text)),
                            ),
                          ],
                        ),
                        style: style,
                      )
                    : Text(words, style: style),
                const SizedBox(height: 8),
                Align(
                  alignment: Alignment.centerRight,
                  child: CustomPaint(
                    size: const Size(_bars * 4 - 2, 20),
                    painter: VoiceBarsPainter(
                      level: voice.level.value,
                      levels: _levels,
                      color: ink,
                      still: pick == VoicePick.cancel || !voice.ready || t.eink,
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
