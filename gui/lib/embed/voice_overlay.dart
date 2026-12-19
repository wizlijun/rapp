// The hold-to-talk screen (voice-input spec §5.1, voice-bottom design 2026-12-10): a light scrim, and growing up from
// the pressed control only — the send bar where it was (「松手 …」), 取消 | 编辑 above it, and the bubble with the
// words and the level bars above those. What lies under the control stays in view. Flat fills and 1 px lines.
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../l10n/embed/embed_words.dart';
import '../l10n/words.dart';
import '../ui/tokens.dart';
import 'voice_button.dart';
import 'voice_input.dart';
import 'voice_ring.dart';

const _press = Duration(milliseconds: 240);
const _release = Duration(milliseconds: 200);
const _bars = 24;
const _tail = 6.0;

/// The height [VoiceBubbleFrame]'s tail adds at the bottom.
const voiceBubbleTail = _tail;

/// What the send bar (the Mac's hint) says for [p]. [below]: 取消 and 编辑 are under it, so it says which way they are
/// (SF-261213-19); above, it says only 松手 发送, as before.
String voiceHintLine(VoicePick p, {bool below = false}) => switch (p) {
  VoicePick.send => below ? voiceHintBelow : embedNow.voiceOverlayReleaseSend,
  VoicePick.cancel => embedNow.voiceOverlayReleaseCancel,
  VoicePick.edit => embedNow.voiceOverlayReleaseEdit,
};

/// The send line when 取消 and 编辑 are under it.
String get voiceHintBelow => embedNow.voiceOverlayReleaseSendBelow;

/// Over the whole stage. Shows while [hold] holds and through the release; otherwise it is an empty box
/// that only lends its size and place to the hold (`hold.stageKey`).
class VoiceOverlay extends StatefulWidget {
  const VoiceOverlay({super.key, required this.hold, required this.voice});

  final VoiceHold hold;
  final VoiceInput voice;

  @override
  State<VoiceOverlay> createState() => _VoiceOverlayState();
}

class _VoiceOverlayState extends State<VoiceOverlay> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: _press, reverseDuration: _release);
  bool _up = false;
  bool _releasing = false;
  VoicePick _released = VoicePick.send;
  // Where the release began: the controller's value, and the scrim, the panel and the bubble then. They fade out
  // from there, never jumping back to full.
  double _fromValue = 1;
  (double, double, double) _from = (1, 1, 1);
  bool _reduced = false;
  // Paper: the level bars lie still (a live waveform is a smear on e-ink), no scrim.
  bool _eink = false;
  List<double> _levels = List.filled(_bars, 0);
  // The words as they were when the release began: the bubble keeps them while it fades (a cancel clears them).
  String _said = '';
  (String, double, int, String)? _tailKey;
  final _bubbleBox = GlobalKey();
  // A release the tidy will likely take: the bubble stays as it is (the rest goes out) until its card stands there.
  bool _handing = false;

  VoiceHold get _hold => widget.hold;

  @override
  void initState() {
    super.initState();
    _hold.addListener(_onHold);
    widget.voice.level.addListener(_onLevel);
    _c.addListener(_onTick);
    _c.addStatusListener(_onStatus);
  }

  @override
  void didUpdateWidget(VoiceOverlay old) {
    super.didUpdateWidget(old);
    if (old.hold != widget.hold) {
      old.hold.removeListener(_onHold);
      widget.hold.addListener(_onHold);
    }
    if (old.voice != widget.voice) {
      old.voice.level.removeListener(_onLevel);
      widget.voice.level.addListener(_onLevel);
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _reduced = MediaQuery.disableAnimationsOf(context);
    _eink = Theme.of(context).extension<RappTokens>()?.eink == true;
  }

  @override
  void dispose() {
    _hold.removeListener(_onHold);
    widget.voice.level.removeListener(_onLevel);
    _c.dispose();
    super.dispose();
  }

  void _onHold() {
    if (_hold.holding && !_up) {
      _up = true;
      _releasing = false;
      _levels = List.filled(_bars, 0);
      _said = '';
      _hold.showing = true;
      if (_reduced) {
        _c.value = 1;
      } else {
        _c.forward();
      }
    } else if (!_hold.holding && _up) {
      _up = false;
      _releasing = true;
      _released = _hold.pick;
      _fromValue = _c.value;
      _from = _pressed(_c.value);
      final box = _bubbleBox.currentContext?.findRenderObject() as RenderBox?;
      _hold.bubbleAt = box != null && box.attached && box.hasSize ? box.localToGlobal(Offset.zero) & box.size : null;
      _handing = _hold.handingOver;
      if (_reduced) {
        _c.value = 0;
      } else {
        _c.reverse();
      }
    } else if (_handing && !_hold.handingOver) {
      _handing = false;
      if (_hold.handedOver) {
        // The card is in this frame, where the bubble was: no fade.
        _c.stop();
        _releasing = false;
        _c.value = 0;
        _hold.buttonOpacity.value = 1;
        _hold.showing = false;
      } else if (_c.value == 0) {
        _done();
      }
    }
    if (mounted) setState(() {});
  }

  void _onLevel() {
    // The bars stop while 取消 is picked.
    if (!_up || _hold.pick == VoicePick.cancel || _eink) return;
    setState(() => _levels = [..._levels.skip(1), widget.voice.level.value]);
  }

  void _onTick() {
    final v = _c.value;
    // The release ends the moment the panel is gone (the controller itself reports it a frame later).
    if (_releasing && !_up && v == 0) {
      _c.stop();
      _done();
      return;
    }
    // The icon goes in the first 80 ms of the press and comes back in the last 80 ms of the release.
    _hold.buttonOpacity.value = _releasing
        ? 1 - (v / (80 / 200)).clamp(0.0, 1.0)
        : 1 - (v / (80 / 240)).clamp(0.0, 1.0);
  }

  void _onStatus(AnimationStatus s) {
    if (s == AnimationStatus.dismissed && !_up) _done();
  }

  void _done() {
    if (!_releasing) return;
    if (_handing) {
      // The rest is out; the bubble waits for the stop.
      _hold.buttonOpacity.value = 1;
      return;
    }
    _releasing = false;
    _hold.buttonOpacity.value = 1;
    _hold.showing = false;
    if (mounted) setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    final panel = _hold.panel;
    final shown = (_up || _hold.showing) && panel != null;
    return AbsorbPointer(
      absorbing: shown,
      child: SizedBox.expand(
        key: _hold.stageKey,
        child: shown
            ? ClipRect(
                child: AnimatedBuilder(
                  animation: Listenable.merge([_c, widget.voice]),
                  builder: (context, _) => LayoutBuilder(builder: (context, c) => _frame(context, panel, c.biggest)),
                ),
              )
            : null,
      ),
    );
  }

  Widget _frame(BuildContext context, VoicePanel pressed, Size stage) {
    final t = RappTokens.of(context);
    // The side was chosen at the press; a keyboard or a window change that leaves it too little room chooses again.
    final box = _hold.stageKey.currentContext?.findRenderObject() as RenderBox?;
    final panel = box == null || !box.attached ? pressed : pressed.refit(voiceVisibleIn(context, box, stage));
    if (!identical(panel, pressed)) _hold.panel = panel;
    final below = panel.below;
    final v = _c.value;
    final double scrim, shown, bubble, rise;
    if (_releasing) {
      final k = _fromValue <= 0 ? 0.0 : (v / _fromValue).clamp(0.0, 1.0);
      scrim = _from.$1 * k;
      shown = _from.$2 * k;
      bubble = _handing ? 1 : _from.$3 * k;
      // Sent: the bubble rises as it fades, as if sent off; otherwise it fades where it is.
      rise = _released == VoicePick.send && !_handing ? -8 * (1 - k) : 0;
    } else {
      (scrim, shown, bubble) = _pressed(v);
      rise = 8 * (1 - bubble);
    }
    final pick = _releasing ? _released : _hold.pick;
    // 取消 | 编辑 come out of the send bar (up, or down when the panel grows down).
    final lift = _reduced ? 0.0 : (below ? -8 : 8) * (1 - shown);
    final width = panel.send.width;
    return Stack(
      key: const Key('voice-panel'),
      children: [
        if (!t.eink) Positioned.fill(child: ColoredBox(color: t.bg.withValues(alpha: .45 * scrim))),
        Positioned.fromRect(
          rect: panel.send,
          child: Opacity(opacity: shown, child: _sendBar(t, pick, below)),
        ),
        for (final which in const [VoicePick.cancel, VoicePick.edit])
          Positioned.fromRect(
            rect: (which == VoicePick.cancel ? panel.cancel : panel.edit).translate(0, lift),
            child: Opacity(opacity: shown, child: _pill(t, which, pick == which)),
          ),
        Positioned(
          left: panel.send.left,
          width: width,
          top: below ? panel.wordsEdge : null,
          bottom: below ? null : stage.height - panel.wordsEdge,
          child: Opacity(
            opacity: bubble,
            child: Transform.translate(
              // Growing down, the words come down out of the pills as they come up out of them above.
              offset: Offset(0, _reduced ? 0 : (below && !_releasing ? -rise : rise)),
              child: KeyedSubtree(
                key: const Key('voice-bubble'),
                child: _bubble(context, t, pick, width, panel.right,
                    voiceBubbleLines(panel.bubbleRoom, voiceLineHeight(MediaQuery.textScalerOf(context)))),
              ),
            ),
          ),
        ),
      ],
    );
  }

  // At [v] of the 240 ms press: the scrim (in 160 ms), the panel (in 120 ms), the bubble (80 ms in, over 160 ms).
  (double, double, double) _pressed(double v) {
    final ms = v * _press.inMilliseconds;
    return ((ms / 160).clamp(0.0, 1.0), (ms / 120).clamp(0.0, 1.0), ((ms - 80) / 160).clamp(0.0, 1.0));
  }

  // The raise colour on the opaque float surface, as the stage buttons: nothing shows through.
  Color _plain(RappTokens t) => Color.alphaBlend(t.raise.first, t.float.first);

  /// Where the control was: 「松手 …」, outlined while the finger is on it.
  Widget _sendBar(RappTokens t, VoicePick pick, bool below) {
    final on = pick == VoicePick.send;
    // Paper: the finger on it is a solid black block with white words.
    final block = on && t.eink;
    return DecoratedBox(
      key: const Key('voice-send'),
      decoration: BoxDecoration(
        color: block ? t.pickFill : _plain(t),
        borderRadius: BorderRadius.circular(t.r),
        border: Border.all(color: block ? t.pickFill : (on ? t.text : t.line), width: on ? 2 : t.stroke),
      ),
      child: Center(
        child: Text(
          voiceHintLine(pick, below: below),
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: TextStyle(color: block ? t.pickInk : (on ? t.text : t.muted), fontSize: 15, fontWeight: FontWeight.w600),
        ),
      ),
    );
  }

  Widget _pill(RappTokens t, VoicePick which, bool on) {
    final ink = on ? t.accentInk : t.text;
    return DecoratedBox(
      key: Key(which == VoicePick.cancel ? 'voice-cancel' : 'voice-edit'),
      decoration: BoxDecoration(
        color: on ? t.accent : _plain(t),
        borderRadius: BorderRadius.circular(t.r),
        border: t.frame(on ? t.accent : t.line),
      ),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          Icon(which == VoicePick.cancel ? Icons.close : Icons.edit_outlined, size: 18, color: ink),
          const SizedBox(width: 6),
          Text(which == VoicePick.cancel ? context.commonWords.cancel : context.embedWords.voiceOverlayEdit, style: TextStyle(fontSize: 15, color: ink)),
        ],
      ),
    );
  }

  Widget _bubble(BuildContext context, RappTokens t, VoicePick pick, double width, bool right, int lines) {
    final (fill, ink, border) = switch (pick) {
      VoicePick.send => (t.text, t.bg, null),
      VoicePick.cancel => (t.raise.first, t.muted, t.line),
      VoicePick.edit => (t.float.first, t.text, t.text),
    };
    // Paper: bold, so the four-line cut below is measured as it is drawn.
    final style = TextStyle(color: ink, fontSize: 17, height: 1.35, fontWeight: t.eink ? FontWeight.w700 : null);
    // Holding: the live words. Releasing: the last of them, kept (a native error has already cleared the text).
    final said = _releasing ? _said : (_said = widget.hold.fixedText);
    final words = said.isEmpty ? voiceWaiting(widget.voice) : _tailOf(said, DefaultTextStyle.of(context).style.merge(style), width - 32, MediaQuery.textScalerOf(context), lines);
    return CustomPaint(
      key: _bubbleBox,
      painter: VoiceBubbleFrame(
          fill: fill, border: border, dashed: pick == VoicePick.edit, right: right, radius: t.r, tail: false, stroke: t.stroke),
      child: Padding(
        padding: const EdgeInsets.fromLTRB(16, 12, 16, 12),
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
              alignment: right ? Alignment.centerRight : Alignment.centerLeft,
              child: CustomPaint(
                key: const Key('voice-bars'),
                size: const Size(_bars * 4 - 2, 20),
                painter: VoiceBarsPainter(
                  level: widget.voice.level.value,
                  levels: _levels,
                  color: ink,
                  still: pick == VoicePick.cancel || !widget.voice.ready || t.eink,
                  right: right,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }

  // At most [lines] lines: the end of what was said (see [voiceTail]); the last answer is kept.
  String _tailOf(String s, TextStyle style, double width, TextScaler scaler, int lines) {
    final k = _tailKey;
    if (k != null && k.$1 == s && k.$2 == width && k.$3 == lines) return k.$4;
    final out = voiceTail(s, style, width, scaler, lines: lines);
    _tailKey = (s, width, lines, out);
    return out;
  }
}

/// At most [lines] lines (4 unless the screen has less room): the end of what was said, with … in front when the
/// start is cut.
String voiceTail(String s, TextStyle style, double width, TextScaler scaler, {int lines = 4}) {
  bool fits(int from) {
    final tp = TextPainter(
      text: TextSpan(text: from == 0 ? s : '…${s.substring(from)}', style: style),
      textDirection: TextDirection.ltr,
      textScaler: scaler,
      maxLines: lines,
    )..layout(maxWidth: width);
    final ok = !tp.didExceedMaxLines;
    tp.dispose();
    return ok;
  }

  if (fits(0)) return s;
  var lo = 1, hi = s.length;
  while (lo < hi) {
    final mid = (lo + hi) >> 1;
    if (fits(mid)) {
      hi = mid;
    } else {
      lo = mid + 1;
    }
  }
  // Do not start in the middle of a surrogate pair.
  if (lo < s.length && (s.codeUnitAt(lo) & 0xFC00) == 0xDC00) lo++;
  return '…${s.substring(lo)}';
}

/// The 24 level bars in the bubble: the last 24 microphone levels, newest at the thumb's end ([right]: the
/// right hand, newest rightmost). [still] (取消) lays them flat.
class VoiceBarsPainter extends CustomPainter {
  VoiceBarsPainter({required this.level, required this.levels, required this.color, this.still = false, this.right = true});

  /// The microphone level now, 0–1.
  final double level;
  final List<double> levels;
  final Color color;
  final bool still, right;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()..color = color;
    final n = levels.length;
    for (var i = 0; i < n; i++) {
      // A fixed unevenness, so a steady voice still reads as a waveform.
      final shape = .55 + .45 * (math.sin(i * 1.7)).abs();
      final h = still ? 2.0 : math.max(2.0, size.height * (.12 + .88 * levels[i] * shape));
      final x = (right ? i : n - 1 - i) * 4.0;
      canvas.drawRect(Rect.fromLTWH(x, (size.height - h) / 2, 2, h), paint);
    }
  }

  @override
  bool shouldRepaint(VoiceBarsPainter old) =>
      old.level != level ||
      !identical(old.levels, levels) ||
      old.color != color ||
      old.still != still ||
      old.right != right;
}

/// The bubble's shape: a rounded box with a small tail at the bottom on the thumb's side; filled, with an
/// optional border [stroke] wide (1 px; Paper's 2), dashed for 编辑.
class VoiceBubbleFrame extends CustomPainter {
  VoiceBubbleFrame({
    required this.fill,
    required this.border,
    required this.dashed,
    required this.right,
    required this.radius,
    this.tail = true,
    this.stroke = 1,
  });

  /// The border's width.
  final double stroke;

  final Color fill;
  final Color? border;
  final bool dashed, right;
  final double radius;

  /// The small tail at the bottom; without it the bubble is a plain rounded box (the Mac's).
  final bool tail;

  @override
  void paint(Canvas canvas, Size size) {
    final box = Rect.fromLTWH(0, 0, size.width, size.height - (tail ? _tail : 0));
    final tx = right ? size.width - 24 : 24.0;
    final body = Path()..addRRect(RRect.fromRectAndRadius(box.deflate(this.stroke / 2), Radius.circular(radius)));
    final shape = !tail
        ? body
        : Path.combine(
            PathOperation.union,
            body,
            Path()
              ..moveTo(tx - 6, box.bottom)
              ..lineTo(tx, size.height)
              ..lineTo(tx + 6, box.bottom)
              ..close(),
          );
    canvas.drawPath(shape, Paint()..color = fill);
    final b = border;
    if (b == null) return;
    final stroke = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = this.stroke
      ..color = b;
    if (!dashed) {
      canvas.drawPath(shape, stroke);
      return;
    }
    for (final m in shape.computeMetrics()) {
      for (var at = 0.0; at < m.length; at += 7) {
        canvas.drawPath(m.extractPath(at, math.min(at + 4, m.length)), stroke);
      }
    }
  }

  @override
  bool shouldRepaint(VoiceBubbleFrame old) =>
      old.tail != tail ||
      old.stroke != stroke ||
      old.fill != fill || old.border != border || old.dashed != dashed || old.right != right || old.radius != radius;
}
