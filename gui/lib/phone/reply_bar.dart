/// The phone session's reply bar (V1c Task 14): 「按住说话，回一句」 across the bottom. Tokens only.
/// Phone fit-and-voice 8b (2026-12-04): voice only; typing is the small ⌨ in the session's top corner.
library;

import 'package:flutter/material.dart';

import '../embed/voice_button.dart';
import 'phone_voice.dart';
import 'widgets.dart';

const replyBarVoiceLabel = '按住说话，回一句';

/// A picture's bar: what is said is typed into the app, not a reply.
const replyBarPictureLabel = '按住说话';

/// [hold] is null without a recogniser (V6): then the bar shows nothing.
class PhoneReplyBar extends StatelessWidget {
  const PhoneReplyBar({super.key, required this.hold, this.label = replyBarVoiceLabel});
  final VoiceHold? hold;
  final String label;

  @override
  Widget build(BuildContext context) {
    final h = hold;
    if (h == null) return const SizedBox.shrink();
    return SizedBox(height: phonePrimaryTap, child: phoneVoiceButton(h, label));
  }
}
