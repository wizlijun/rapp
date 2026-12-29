/// The chat over the character table (iOS round-table spec §11): rApp's own chat page, strict. Words typed go only
/// through `say`. While the Host waits there is no input: only the buttons of the phone's answer card, with no sentence
/// on its no and no voice; where the card has no buttons, one line of this page says where it is answered.
library;

import 'package:flutter/material.dart';

import '../chat/chat_model.dart';
import '../chat/chat_page.dart';
import '../chat/chat_source.dart';
import '../hub_client.dart' show TermRow;
import '../l10n/words.dart';
import '../phone/card_kit.dart';
import '../phone/home_model.dart';
import '../phone/home_screen.dart' show phoneHomeModel;
import '../phone/phone_nav.dart';
import '../phone/replies.dart';
import '../phone/reply_card.dart';
import '../phone/reply_model.dart';
import '../ui/main_state.dart';
import '../ui/tokens.dart';

/// One Host's chat over the table: no answering in words ([ChatPage.answer] null), no hold to talk, no way into the
/// terminal. [askCard]: what it waits on, as [charAskCard] gives it.
Widget charChatPage({
  required ChatSource source,
  required String device,
  ChatHost? host,
  VoidCallback? onClose,
  required Widget Function(BuildContext context, ChatHost host) askCard,
  bool closeAtEnd = false,
}) =>
    ChatPage(
      key: ValueKey(('char-chat', device)),
      source: source,
      device: device,
      host: host,
      onClose: onClose,
      askCard: askCard,
      closeAtEnd: closeAtEnd,
      answer: null,
      hold: null,
      onTerminal: null,
    );

/// The [ChatPage.askCard] of [charChatPage]: the card is found as the phone's chat list finds it, by the Host's device
/// and terminal among this phone's terminal rows; its buttons come from that row and the device's `reply`, not from
/// [ChatAsk.kind].
Widget Function(BuildContext context, ChatHost host) charAskCard(MainState state, PhoneNav nav) =>
    (context, host) => ListenableBuilder(
          listenable: state,
          builder: (context, _) => _askCard(context, state, nav, host),
        );

Widget _askCard(BuildContext context, MainState state, PhoneNav nav, ChatHost host) {
  final term = host.term;
  final TermRow? row =
      term == null ? null : state.hub?.termLists[host.device]?.terms.where((r) => r.id == term).firstOrNull;
  // Not reached from here: no row, so no card (and no saying either).
  if (row == null) return const SizedBox.shrink();
  final item = phoneHomeModel(state, nav, words: context.phoneWords)
      .items
      .where((i) => i.kind == HomeKind.waiting && i.termAt?.device == host.device && i.termAt?.term == term)
      .firstOrNull;
  // The row does not wait yet (the list is behind the chat): nothing until it does.
  if (item == null && row.ps?.state != 'blocked') return const SizedBox.shrink();
  final reply = item == null ? const CardReply.none() : PhoneCardKit(state, nav).cardReply(item);
  return CharAskReply(
    item: item,
    reply: reply,
    replies: nav.replies,
    auth: row.ps?.kind == 'auth' || host.ask?.kind == 'auth',
  );
}

/// What a Host waits on, answered here: [reply] without its sentence ([CardReply.withoutWords]) and without voice.
/// No buttons ([ReplyKind.none]): one line, where it is answered ([auth]: in its terminal).
class CharAskReply extends StatelessWidget {
  const CharAskReply({super.key, required this.item, required this.reply, required this.replies, this.auth = false});
  final HomeItem? item;
  final CardReply reply;
  final PhoneReplies replies;
  final bool auth;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final style = Theme.of(context).textTheme.bodyMedium!.copyWith(color: t.text);
    final item = this.item;
    if (item == null || reply.kind == ReplyKind.none) {
      return Align(
        alignment: Alignment.centerLeft,
        child: auth
            ? Text(w.charTableSignInThere, key: const Key('char-chat-sign-in-there'), style: style)
            : Text(w.charTableAnswerElsewhere, key: const Key('char-chat-answer-elsewhere'), style: style),
      );
    }
    final quiet = reply.withoutWords();
    // A command not read whole: 「不要」 only. Said so, since there is no way in from here to read it.
    final refuseOnly = quiet.kind == ReplyKind.approve && quiet.buttons.isEmpty && quiet.allow == null && quiet.deny != null;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
      if (refuseOnly) ...[
        Text(w.charTableRefuseOnly, key: const Key('char-chat-refuse-only'), style: style.copyWith(fontWeight: FontWeight.w600)),
        const SizedBox(height: 8),
      ],
      ReplyActions(
        item: item,
        reply: quiet,
        replies: replies,
        words: (no: w.chatAskNo, yes: w.chatAskYes),
        voice: null,
      ),
    ]);
  }
}
