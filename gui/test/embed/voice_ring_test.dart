import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/voice_ring.dart';

void main() {
  const stage = Size(400, 900);

  test('a wide control is the send bar itself; 取消 | 编辑 stand 8 above it, split in two', () {
    final p = VoicePanel(stage: stage, anchor: const Rect.fromLTWH(16, 780, 368, 64), right: true);
    expect(p.send, const Rect.fromLTWH(16, 780, 368, 64));
    expect(p.cancel.bottom, 780 - VoicePanel.gap);
    expect(p.edit.bottom, 780 - VoicePanel.gap);
    expect(p.cancel.height, VoicePanel.pillHeight);
    expect(p.cancel.left, 16);
    expect(p.edit.right, 384);
    expect(p.edit.left - p.cancel.right, VoicePanel.between);
    expect(p.top, p.cancel.top);
  });

  test("a narrow control (the Pad's 语音) gets a 420 bar flush with its thumb-side edge", () {
    const pad = Size(1180, 820);
    final r = VoicePanel(stage: pad, anchor: const Rect.fromLTWH(1044, 676, 56, 56), right: true);
    expect(r.send, const Rect.fromLTWH(1100 - VoicePanel.wide, 676, VoicePanel.wide, 56));
    final l = VoicePanel(stage: pad, anchor: const Rect.fromLTWH(80, 676, 56, 56), right: false);
    expect(l.send, const Rect.fromLTWH(80, 676, VoicePanel.wide, 56));
  });

  test("a card's half-width button gets the phone's full bar, from its own edge", () {
    final p = VoicePanel(stage: const Size(390, 844), anchor: const Rect.fromLTWH(28, 700, 161, 64), right: false);
    expect(p.send, const Rect.fromLTWH(28, 700, 358, 64));
  });

  test('on a narrow stage the bar keeps the margins and stays inside', () {
    final p = VoicePanel(stage: const Size(320, 600), anchor: const Rect.fromLTWH(250, 500, 56, 56), right: true);
    expect(p.send.width, 320 - 2 * VoicePanel.margin);
    expect(p.send.left, greaterThanOrEqualTo(0));
    expect(p.send.right, lessThanOrEqualTo(320));
  });

  test('pick: on or below the bar is send, also sideways; above it the left half is 取消, the right 编辑', () {
    final p = VoicePanel(stage: stage, anchor: const Rect.fromLTWH(16, 780, 368, 64), right: true);
    expect(p.pick(p.thumb), VoicePick.send);
    expect(p.pick(const Offset(2, 812)), VoicePick.send);
    expect(p.pick(const Offset(200, 890)), VoicePick.send);
    expect(p.pick(const Offset(100, 740)), VoicePick.cancel);
    expect(p.pick(const Offset(300, 740)), VoicePick.edit);
    // Far up and out past the panel still picks by side.
    expect(p.pick(const Offset(0, 100)), VoicePick.cancel);
    expect(p.pick(const Offset(399, 100)), VoicePick.edit);
  });

  for (final right in [true, false]) {
    test('probe maps back to its own pick (right=$right)', () {
      final p = VoicePanel(stage: stage, anchor: Rect.fromLTWH(right ? 330 : 14, 780, 56, 56), right: right);
      for (final w in VoicePick.values) {
        expect(p.pick(p.probe(w)), w);
      }
    });
  }
}
