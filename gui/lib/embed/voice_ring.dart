import 'dart:math' as math;
import 'dart:ui';

import 'package:flutter/foundation.dart';

/// What the finger is over while the voice panel is up.
enum VoicePick { send, edit, cancel }

/// The geometry of the hold-to-talk panel (voice-bottom design, 2026-12-10): the send bar where the pressed control
/// is, 取消 | 编辑 side by side [gap] above it, and the words above those. It only grows upward from the control, so
/// whatever lies under the control (the text area, the keyboard) stays in view. Pure geometry, no widgets.
///
/// [anchor] is the pressed control's box in the stage (a whole row when the button shares one). A narrower one (the
/// Pad's square 语音, a card's half-width 要改) gets a send bar [wide] or the stage less its [margin]s, whichever is
/// less, flush with the anchor's edge on the thumb's side ([right]) and kept in the stage.
class VoicePanel {
  VoicePanel({required Size stage, required this.anchor, required this.right}) {
    final w = math.max(anchor.width, math.min(wide, stage.width - 2 * margin));
    final double left = (right ? anchor.right - w : anchor.left).clamp(0.0, math.max(0.0, stage.width - w));
    send = Rect.fromLTWH(left, anchor.top, w, anchor.height);
    final half = (w - between) / 2;
    final top = send.top - gap - pillHeight;
    cancel = Rect.fromLTWH(send.left, top, half, pillHeight);
    edit = Rect.fromLTWH(send.right - half, top, half, pillHeight);
  }

  static const wide = 420.0;

  /// Kept from the stage's sides when the bar is made wider than the anchor.
  static const margin = 16.0;
  static const gap = 8.0;
  static const between = 12.0;
  static const pillHeight = 56.0;

  final Rect anchor;
  final bool right;

  /// Where the control was: release here (or anywhere at its height and below) to send.
  late final Rect send;
  late final Rect cancel;
  late final Rect edit;

  /// The panel's top: the words stand [gap] above it.
  double get top => cancel.top;

  /// The thumb is the anchor's centre.
  Offset get thumb => anchor.center;

  /// Above the send bar's top (less half the gap) the finger picks 取消 on the left half of the panel, 编辑 on the
  /// right; anywhere else it is send. Sideways past the panel still counts, so a wide slide never falls through.
  VoicePick pick(Offset p) {
    if (p.dy >= send.top - gap / 2) return VoicePick.send;
    return p.dx < send.center.dx ? VoicePick.cancel : VoicePick.edit;
  }

  @visibleForTesting
  Offset probe(VoicePick which) => switch (which) {
        VoicePick.send => thumb,
        VoicePick.cancel => cancel.center,
        VoicePick.edit => edit.center,
      };
}
