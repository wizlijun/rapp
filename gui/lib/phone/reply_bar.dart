/// The phone session's reply bar (V1c Task 14): 「按住说话，回一句」 and a 「打字」 square beside it. Tokens only.
library;

import 'package:flutter/material.dart';

import '../embed/voice_button.dart';
import '../ui/tokens.dart';
import 'phone_voice.dart';
import 'widgets.dart';

const replyBarVoiceLabel = '按住说话，回一句';

/// [hold] is null without a recogniser (V6): then only the square shows. [label] and [icon] are the square's
/// (`composerToggle`'s: 「打字输入」, 「收起」 while open, 「收键盘」 in 直打).
class PhoneReplyBar extends StatelessWidget {
  const PhoneReplyBar(
      {super.key, required this.hold, this.onType, this.label = '打字输入', this.icon = Icons.keyboard_outlined});
  final VoiceHold? hold;

  /// Null hides the square (the session takes no typed input).
  final VoidCallback? onType;
  final String label;
  final IconData icon;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final h = hold;
    return Row(
      crossAxisAlignment: CrossAxisAlignment.end,
      children: [
        if (h != null) ...[
          Expanded(
            child: SizedBox(height: phonePrimaryTap, child: phoneVoiceButton(h, replyBarVoiceLabel)),
          ),
          const SizedBox(width: 12),
        ] else
          const Spacer(),
        if (onType != null)
          Semantics(
            button: true,
            label: label,
            excludeSemantics: true,
            onTap: onType,
            child: GestureDetector(
              key: const Key('composer-open'),
              behavior: HitTestBehavior.opaque,
              onTap: onType,
              child: Container(
                width: phonePrimaryTap,
                height: phonePrimaryTap,
                alignment: Alignment.center,
                decoration: t.raiseBox(),
                child: Icon(icon, color: t.text),
              ),
            ),
          ),
      ],
    );
  }
}
