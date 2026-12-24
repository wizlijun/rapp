// The question a Host waits on, pinned over the reply bar (round-table spec §5.4, §6): it does not scroll away with the
// chat. Its buttons are the phone card's (`gui/lib/phone/reply_card.dart`, given by the page's owner); they can be pressed
// only [chatAskSettle] after the question came up, so a tap meant for what was there before does not answer it.
import 'dart:async';

import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../ui/tokens.dart';
import 'chat_model.dart';

/// A faint fill of [c]; none in Paper, where a colour is never faded (it would be a solid block): a border says it there.
Color? chatTint(RappTokens t, Color c, double alpha) => t.eink ? null : t.fade(c, alpha);

/// How long after a question comes up before its buttons can be pressed (spec §17: agy's 400 ms).
const chatAskSettle = Duration(milliseconds: 400);

class ChatPinnedAsk extends StatefulWidget {
  const ChatPinnedAsk({super.key, required this.ask, required this.child, this.answering = false, this.who});
  final ChatAsk ask;

  /// 「你在回答：…」 instead of the question alone. The chat page writes that line over its input instead (sketch 11).
  final bool answering;

  /// Whose question: 「◆ 森·太一 等你」 over it; null: no such line.
  final String? who;

  /// The card's buttons, or a plain line when there are none.
  final Widget child;

  @override
  State<ChatPinnedAsk> createState() => _ChatPinnedAskState();
}

class _ChatPinnedAskState extends State<ChatPinnedAsk> {
  bool _armed = false;
  Timer? _timer;

  void _arm() {
    _timer?.cancel();
    _armed = false;
    _timer = Timer(chatAskSettle, () {
      if (mounted) setState(() => _armed = true);
    });
  }

  @override
  void initState() {
    super.initState();
    _arm();
  }

  @override
  void didUpdateWidget(ChatPinnedAsk old) {
    super.didUpdateWidget(old);
    // Another question (a new status number) waits again.
    if (old.ask != widget.ask) _arm();
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    final w = context.chatWords;
    return Container(
      key: const Key('chat-pinned-ask'),
      margin: const EdgeInsets.fromLTRB(8, 4, 8, 4),
      padding: const EdgeInsets.fromLTRB(12, 8, 12, 8),
      decoration: BoxDecoration(
          color: chatTint(t, t.attention, .10), border: Border.fromBorderSide(t.side(t.attention)), borderRadius: BorderRadius.circular(t.r)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        if (widget.who case final who?)
          Padding(
            padding: const EdgeInsets.only(bottom: 4),
            child: Text('◆ ${w.chatWaitsFor(who)}', key: const Key('chat-ask-who'), style: style.copyWith(color: t.attention, fontWeight: FontWeight.w600)),
          ),
        Text(widget.answering ? context.chatWords.chatAnswering(widget.ask.msg) : widget.ask.msg,
            key: const Key('chat-answering'), maxLines: 3, overflow: TextOverflow.ellipsis, style: style.copyWith(color: t.text)),
        const SizedBox(height: 8),
        IgnorePointer(key: const Key('chat-ask-settle'), ignoring: !_armed, child: widget.child),
      ]),
    );
  }
}
