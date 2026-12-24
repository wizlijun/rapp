// The chat page's reply bar (round-table spec §9 rule 1, sketch 08-detail-reply-bar): hold to talk, the input, 「说」 (held
// long: 「现在说」「排到后面」 while it works), 「停」 (lit only while it works).
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../ui/popup_motion.dart';
import '../ui/tokens.dart';
import '../user_input.dart';

/// The height of the bar's buttons.
const chatTap = 48.0;

class ChatReplyBar extends StatelessWidget {
  const ChatReplyBar({
    super.key,
    required this.input,
    required this.working,
    required this.onSay,
    required this.onStop,
    this.hold,
    this.hint,
    this.queueFirst = false,
  });

  /// 全局设置 「干活时发的话」 is 「排到后面」: while it works a tap goes behind its turn, and the button says so.
  final bool queueFirst;

  /// The input's hint; null: 「打字…」.
  final String? hint;

  final TextEditingController input;

  /// It is at work: 「停」 is lit, and a long press on 「说」 offers 「排到后面」.
  final bool working;

  /// Says what the input holds; [queue]: behind its turn.
  final void Function({required bool queue}) onSay;
  final VoidCallback onStop;

  /// Hold to talk, left of the input; null without a microphone.
  final Widget? hold;

  Future<void> _menu(BuildContext context) async {
    final w = context.chatWords;
    final box = context.findRenderObject() as RenderBox?;
    if (box == null) return;
    final at = box.localToGlobal(Offset.zero);
    final pick = await showMenu<bool>(
      context: context,
      popUpAnimationStyle: popupMotion(context),
      position: RelativeRect.fromLTRB(at.dx, at.dy - 2 * chatTap, at.dx + box.size.width, at.dy),
      items: [
        PopupMenuItem(key: const Key('chat-say-now'), value: false, child: Text(w.chatSayNow)),
        PopupMenuItem(key: const Key('chat-say-queue'), value: true, child: Text(w.chatQueue)),
      ],
    );
    if (pick != null) onSay(queue: pick);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final style = Theme.of(context).textTheme.bodyMedium!;
    Widget button(Key key, String label, VoidCallback? onTap, {VoidCallback? onLong, bool primary = false}) => Semantics(
          button: true,
          enabled: onTap != null,
          child: InkWell(
            key: key,
            onTap: onTap,
            onLongPress: onLong,
            borderRadius: BorderRadius.circular(t.r),
            child: Container(
              constraints: const BoxConstraints(minWidth: chatTap, minHeight: chatTap),
              alignment: Alignment.center,
              padding: const EdgeInsets.symmetric(horizontal: 12),
              decoration: primary && onTap != null
                  ? BoxDecoration(color: t.on, borderRadius: BorderRadius.circular(t.r))
                  : BoxDecoration(border: Border.fromBorderSide(t.side(onTap == null ? t.line : t.muted)), borderRadius: BorderRadius.circular(t.r)),
              child: Text(label,
                  style: style.copyWith(color: onTap == null ? t.muted : (primary ? t.bg : t.text), fontWeight: primary ? FontWeight.w600 : null)),
            ),
          ),
        );
    return ValueListenableBuilder<TextEditingValue>(
      valueListenable: input,
      builder: (context, v, _) {
        final empty = v.text.trim().isEmpty;
        return Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
          if (hold != null) ...[hold!, const SizedBox(width: 8)],
          Expanded(
            child: TextField(
              key: const Key('chat-input'),
              controller: input,
              minLines: 1,
              maxLines: 5,
              style: style.copyWith(color: t.text),
              decoration: InputDecoration(hintText: hint ?? w.chatInputHint, hintMaxLines: 1),
              onChanged: (_) => userInput(),
            ),
          ),
          const SizedBox(width: 8),
          Builder(
            builder: (context) => button(const Key('chat-say'), working && queueFirst ? w.chatQueue : w.chatSay,
                empty ? null : () => onSay(queue: working && queueFirst),
                // It is free: 「说」 and 「排到后面」 are the same, so only 「说」 (spec §9 rule 1).
                onLong: empty || !working ? null : () => _menu(context), primary: true),
          ),
          const SizedBox(width: 8),
          button(const Key('chat-stop'), w.chatStop, working ? onStop : null),
        ]);
      },
    );
  }
}
