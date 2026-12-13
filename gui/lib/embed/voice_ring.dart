import 'dart:math' as math;
import 'dart:ui';

import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart' show EdgeInsets, TextScaler;

/// What the finger is over while the voice panel is up.
enum VoicePick { send, edit, cancel }

/// The geometry of the hold-to-talk panel (voice-bottom design, 2026-12-10): the send bar where the pressed control
/// is, 取消 | 编辑 side by side [gap] above it, and the words above those. It grows upward from the control, so
/// whatever lies under the control (the text area, the keyboard) stays in view. Pure geometry, no widgets.
///
/// SF-261213-19: when the [visible] part of the stage has no room above the control for the pills and the words
/// ([need] tall at most), the panel grows downward instead — 取消 | 编辑 [gap] below the send bar, the words below
/// those — and the slide that picks them goes down. With room on neither side it takes the side with more, and
/// [bubbleRoom] tells the words how tall they may be. The side is chosen once, at the press; [refit] keeps it
/// unless a new [visible] (the keyboard, the window) leaves it too little room.
///
/// [anchor] is the pressed control's box in the stage (a whole row when the button shares one). A narrower one (the
/// Pad's square 语音, a card's half-width 要改) gets a send bar [wide] or the stage less its [margin]s, whichever is
/// less, flush with the anchor's edge on the thumb's side ([right]) and kept in the visible stage.
class VoicePanel {
  VoicePanel({
    required this.stage,
    required this.anchor,
    required this.right,
    Rect? visible,
    this.need = 0,
    bool? below,
  }) : visible = _within(visible, stage) {
    final v = this.visible;
    final w = math.max(anchor.width, math.min(wide, v.width - 2 * margin));
    final double left = (right ? anchor.right - w : anchor.left).clamp(v.left, math.max(v.left, v.right - w));
    send = Rect.fromLTWH(left, anchor.top, w, anchor.height);
    final up = _room(false), down = _room(true);
    this.below = below ?? (up >= need ? false : (down >= need ? true : down > up));
    final half = (w - between) / 2;
    final top = this.below ? send.bottom + gap : send.top - gap - pillHeight;
    cancel = Rect.fromLTWH(send.left, top, half, pillHeight);
    edit = Rect.fromLTWH(send.right - half, top, half, pillHeight);
  }

  static const wide = 420.0;

  /// Kept from the stage's sides when the bar is made wider than the anchor.
  static const margin = 16.0;
  static const gap = 8.0;
  static const between = 12.0;
  static const pillHeight = 56.0;

  /// The stage the panel is drawn on, and the part of it the user can see (less a keyboard, a status bar).
  final Size stage;
  final Rect visible;

  /// The words' greatest height (four lines, the level bars and the padding).
  final double need;

  final Rect anchor;
  final bool right;

  /// The panel grows down from the send bar (no room above it).
  late final bool below;

  /// Where the control was: release here (or anywhere at its height and on the far side from the pills) to send.
  late final Rect send;
  late final Rect cancel;
  late final Rect edit;

  // The words' room on one side of the send bar, past the pills and the gaps.
  double _room(bool down) =>
      (down ? visible.bottom - send.bottom : send.top - visible.top) - 2 * gap - pillHeight;

  /// How tall the words may be on the side the panel took (at least 0).
  double get bubbleRoom => math.max(0.0, _room(below));

  /// The panel's top when it grows up: the words stand [gap] above it.
  double get top => cancel.top;

  /// The edge the words stand on, [gap] past the pills: their bottom when the panel grows up, their top when down.
  double get wordsEdge => below ? cancel.bottom + gap : cancel.top - gap;

  /// The thumb is the anchor's centre.
  Offset get thumb => anchor.center;

  /// This panel for a new [visible] (the keyboard came up, the window changed): the same side while it still has
  /// [need]; otherwise chosen again.
  VoicePanel refit(Rect visible) {
    final v = _within(visible, stage);
    if (v == this.visible) return this;
    final keep = VoicePanel(stage: stage, anchor: anchor, right: right, visible: v, need: need, below: below);
    return keep._room(below) >= need ? keep : VoicePanel(stage: stage, anchor: anchor, right: right, visible: v, need: need);
  }

  /// Past the send bar's edge on the pills' side (less half the gap) the finger picks 取消 on the left half of the
  /// panel, 编辑 on the right; anywhere else it is send. Sideways past the panel still counts, so a wide slide never
  /// falls through. Growing down, a slide up is send.
  VoicePick pick(Offset p) {
    if (below ? p.dy <= send.bottom + gap / 2 : p.dy >= send.top - gap / 2) return VoicePick.send;
    return p.dx < send.center.dx ? VoicePick.cancel : VoicePick.edit;
  }

  @visibleForTesting
  Offset probe(VoicePick which) => switch (which) {
        VoicePick.send => thumb,
        VoicePick.cancel => cancel.center,
        VoicePick.edit => edit.center,
      };

  static Rect _within(Rect? visible, Size stage) {
    final all = Offset.zero & stage;
    if (visible == null) return all;
    final v = visible.intersect(all);
    return v.width <= 0 || v.height <= 0 ? all : v;
  }
}

/// The part of the screen nothing covers, in global coordinates: less the status bar and other system insets
/// ([padding]) and the keyboard ([viewInsets]).
Rect voiceScreen(Size screen, EdgeInsets padding, EdgeInsets viewInsets) => Rect.fromLTRB(
      math.max(padding.left, viewInsets.left),
      math.max(padding.top, viewInsets.top),
      screen.width - math.max(padding.right, viewInsets.right),
      screen.height - math.max(padding.bottom, viewInsets.bottom),
    );

/// One line of the bubble's words (17 at 1.35) under [scaler].
double voiceLineHeight(TextScaler scaler) => scaler.scale(17) * 1.35;

/// The words bubble's greatest height for [lines] lines [lineHeight] tall: the text, 8 then the 20 level bars,
/// and [pad] of vertical padding.
double voiceBubbleHeight(double lineHeight, {int lines = 4, double pad = 24}) => pad + lines * lineHeight + 8 + 20;

/// How many lines (1–4) of words fit in [room] (see [voiceBubbleHeight]).
int voiceBubbleLines(double room, double lineHeight, {double pad = 24}) =>
    ((room - pad - 8 - 20) / lineHeight).floor().clamp(1, 4);
