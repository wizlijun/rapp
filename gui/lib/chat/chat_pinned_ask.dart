// The question a Host waits on, pinned over the reply bar (round-table spec §5.4, §6): it does not scroll away with the
// chat. Its buttons are the phone card's (`gui/lib/phone/reply_card.dart`, given by the page's owner); they can be pressed
// only [chatAskSettle] after the question came up, so a tap meant for what was there before does not answer it.
import 'dart:async';

import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../ui/tokens.dart';
import 'chat_model.dart';

/// How long after a question comes up before its buttons can be pressed (spec §17: agy's 400 ms).
const chatAskSettle = Duration(milliseconds: 400);

class ChatPinnedAsk extends StatefulWidget {
  const ChatPinnedAsk({super.key, required this.ask, required this.child, this.answering = true});
  final ChatAsk ask;

  /// 「你在回答：…」 before the question: what is typed or said now answers it (the chat page). False: the question
  /// alone (a card that came out of a seat, before anyone answers).
  final bool answering;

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
    return Container(
      key: const Key('chat-pinned-ask'),
      padding: const EdgeInsets.fromLTRB(12, 8, 12, 8),
      decoration: BoxDecoration(color: t.fade(t.attention, .10), border: Border(top: t.side(t.line))),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        Text(widget.answering ? context.chatWords.chatAnswering(widget.ask.msg) : widget.ask.msg,
            key: const Key('chat-answering'), maxLines: 3, overflow: TextOverflow.ellipsis, style: style.copyWith(color: t.text)),
        const SizedBox(height: 8),
        IgnorePointer(key: const Key('chat-ask-settle'), ignoring: !_armed, child: widget.child),
      ]),
    );
  }
}
