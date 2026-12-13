/// The phone session's reply bar (V1c Task 14): 「按住说话，回一句」 across the bottom. Tokens only.
/// Phone fit-and-voice 8b (2026-12-04): voice only; typing is the small ⌨ in the session's top corner.
/// A terminal's has ＋ on its left: photos and files for the writing panel (session-resources spec §15).
library;

import 'package:flutter/material.dart';

import '../embed/voice_button.dart';
import '../ui/tokens.dart';
import 'phone_voice.dart';
import 'widgets.dart';

const replyBarVoiceLabel = '按住说话，回一句';

/// A picture's bar: what is said is typed into the app, not a reply.
const replyBarPictureLabel = '按住说话';

/// [hold] is null without a recogniser (V6): then there is ＋ alone, or nothing without [onAttach] either.
class PhoneReplyBar extends StatelessWidget {
  const PhoneReplyBar({super.key, required this.hold, this.label = replyBarVoiceLabel, this.onAttach});
  final VoiceHold? hold;
  final String label;

  /// ＋ was tapped; null: no ＋.
  final VoidCallback? onAttach;

  @override
  Widget build(BuildContext context) {
    final h = hold, attach = onAttach;
    if (h == null && attach == null) return const SizedBox.shrink();
    return SizedBox(
      height: phonePrimaryTap,
      child: Builder(
        builder: (row) => Row(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (attach != null) _plus(context, h, attach),
            if (attach != null && h != null) const SizedBox(width: 12), // Q2
            // Keyed: a ＋ that comes or goes leaves a hold in progress alone.
            if (h != null) Expanded(key: const Key('reply-bar-hold'), child: phoneVoiceButton(h, label, around: row)),
          ],
        ),
      ),
    );
  }

  /// It fades with the bar while a hold is on, and a second finger on it does nothing then.
  Widget _plus(BuildContext context, VoiceHold? h, VoidCallback attach) {
    final t = RappTokens.of(context);
    void tap() {
      if (h == null || !h.active) attach();
    }

    final button = Semantics(
      button: true,
      label: '加附件',
      excludeSemantics: true,
      onTap: tap,
      child: GestureDetector(
        key: const Key('phone-attach'),
        behavior: HitTestBehavior.opaque,
        onTap: tap,
        child: Container(width: phonePrimaryTap, decoration: t.raiseBox(), child: Icon(Icons.add, color: t.text)),
      ),
    );
    if (h == null) return button;
    return ValueListenableBuilder<double>(
      valueListenable: h.buttonOpacity,
      // Paper draws nothing see-through: the button is there or gone.
      builder: (context, o, child) => Opacity(opacity: RappTokens.of(context).eink ? (o < .5 ? 0.0 : 1.0) : o, child: child),
      child: button,
    );
  }
}
