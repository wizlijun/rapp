// The chat page's reply bar (round-table spec §9 rule 1, sketch 08-detail-reply-bar): hold to talk, the input, 「说」 (held
// long: 「现在说」「排到后面」 while it works), 「停」 (lit only while it works).
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../ui/popup_motion.dart';
import '../ui/tokens.dart';
import '../user_input.dart';

/// The height of the bar's buttons.
const chatTap = 48.0;

/// The width of 「说」, the same whatever it says (「排到后面」 under it does not push the input to two lines).
const chatSayWidth = 72.0;

/// The long press's menu: two items of [kMinInteractiveDimension] and the menu's own padding.
const chatMenuHeight = 2 * kMinInteractiveDimension + 16;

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
    this.enabled = true,
  });

  /// False: shown, nothing in it can be used (a seat this phone does not reach, rt-reach); [hint] says why.
  final bool enabled;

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

  /// [b] as it is, or faded when nothing in the bar can be used: plainly not a button now, whatever the theme.
  Widget _off(Widget b) => enabled ? b : Opacity(opacity: .38, child: b);

  Future<void> _menu(BuildContext context) async {
    final w = context.chatWords;
    final box = context.findRenderObject() as RenderBox?;
    final overlay = Overlay.maybeOf(context)?.context.findRenderObject() as RenderBox?;
    if (box == null || overlay == null) return;
    final at = box.localToGlobal(Offset.zero, ancestor: overlay);
    // Over the button, its right edge on the button's (sketch 08): the two items never cover 「说」 or 「停」.
    final top = at.dy - chatMenuHeight - 16;
    final pick = await showMenu<bool>(
      context: context,
      popUpAnimationStyle: popupMotion(context),
      position: RelativeRect.fromLTRB(
          at.dx + box.size.width, top, overlay.size.width - at.dx - box.size.width, overlay.size.height - top),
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
    Widget button(Key key, String label, VoidCallback? onTap,
            {VoidCallback? onLong, bool primary = false, double? width, String? under, Widget? leading}) =>
        Semantics(
          button: true,
          enabled: onTap != null,
          child: InkWell(
            key: key,
            onTap: onTap,
            onLongPress: onLong,
            borderRadius: BorderRadius.circular(t.r),
            child: Container(
              constraints: BoxConstraints(minWidth: width ?? chatTap, maxWidth: width ?? double.infinity, minHeight: chatTap),
              alignment: Alignment.center,
              padding: EdgeInsets.symmetric(horizontal: width == null ? 12 : 4),
              decoration: primary && onTap != null
                  ? BoxDecoration(color: t.on, borderRadius: BorderRadius.circular(t.r))
                  : BoxDecoration(border: Border.fromBorderSide(t.side(onTap == null ? t.line : t.muted)), borderRadius: BorderRadius.circular(t.r)),
              child: () {
                final ink = onTap == null ? t.muted : (primary ? t.bg : t.text);
                final word = Text(label, maxLines: 1, style: style.copyWith(color: ink, fontWeight: primary ? FontWeight.w600 : null));
                final top = leading == null ? word : Row(mainAxisSize: MainAxisSize.min, children: [leading, const SizedBox(width: 6), word]);
                if (under == null) return top;
                return Column(mainAxisSize: MainAxisSize.min, children: [
                  top,
                  FittedBox(
                    fit: BoxFit.scaleDown,
                    child: Text(under, key: const Key('chat-say-under'), maxLines: 1, style: style.copyWith(color: ink, fontSize: t.textSize * .7, height: 1.1)),
                  ),
                ]);
              }(),
            ),
          ),
        );
    return ValueListenableBuilder<TextEditingValue>(
      valueListenable: input,
      builder: (context, v, _) {
        final empty = !enabled || v.text.trim().isEmpty;
        return Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
          if (hold != null) ...[
            enabled ? hold! : ExcludeSemantics(child: IgnorePointer(child: Opacity(key: const Key('chat-hold-off'), opacity: .38, child: hold!))),
            const SizedBox(width: 8),
          ],
          Expanded(
            child: TextField(
              key: const Key('chat-input'),
              controller: input,
              enabled: enabled,
              minLines: 1,
              maxLines: 5,
              style: style.copyWith(color: t.text),
              decoration: InputDecoration(hintText: hint ?? w.chatInputHint, hintMaxLines: 1),
              onChanged: (_) => userInput(),
            ),
          ),
          const SizedBox(width: 8),
          _off(Builder(
            // As wide whatever it says: while it works with 排到后面 first, 「说」 says so in small words under it.
            builder: (context) => button(const Key('chat-say'), w.chatSay, empty ? null : () => onSay(queue: working && queueFirst),
                // It is free: 「说」 and 「排到后面」 are the same, so only 「说」 (spec §9 rule 1).
                onLong: empty || !working ? null : () => _menu(context),
                primary: true,
                width: chatSayWidth,
                under: working && queueFirst ? w.chatQueue : null),
          )),
          const SizedBox(width: 8),
          // 「■ 停」 (sketch 08), dim unless it works.
          _off(button(const Key('chat-stop'), w.chatStop, enabled && working ? onStop : null,
              leading: Container(key: const Key('chat-stop-mark'), width: 10, height: 10, color: working ? t.text : t.muted))),
        ]);
      },
    );
  }
}
