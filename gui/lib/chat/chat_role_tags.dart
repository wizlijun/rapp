// A Host's name with its roles as filled tags after it (PM · rApp, 畅想家; 东家 12-25 突出他们的角色): one line, for the
// round table's narrow list and the phone's chat list. The words are chatRoleWords', projects by their names.
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../ui/tokens.dart';
import 'chat_model.dart';
import 'chat_project_names.dart';
import 'chat_words.dart';

class ChatNameLine extends StatelessWidget {
  const ChatNameLine({super.key, required this.host, required this.text, required this.style});
  final ChatHost host;

  /// What the line says before the tags (「小布 · mac-mini」).
  final String text;
  final TextStyle style;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final roles = chatRoleWords(context.chatWords, host.roles, projectName: ChatProjectNames.of(context));
    final name = Text(text, maxLines: 1, overflow: TextOverflow.ellipsis, style: style);
    if (roles.isEmpty) return name;
    final tag = style.copyWith(color: t.bg, fontSize: t.textSize * .8, fontWeight: FontWeight.w600, shadows: const []);
    return Row(children: [
      Flexible(child: name),
      for (final r in roles) ...[
        const SizedBox(width: 6),
        Flexible(
          child: Container(
            key: Key('chat-role-tag-${host.device}-$r'),
            padding: const EdgeInsets.symmetric(horizontal: 7),
            decoration: BoxDecoration(color: host.status == ChatStatus.offline ? t.muted : t.on, borderRadius: BorderRadius.circular(9)),
            child: Text(r, maxLines: 1, overflow: TextOverflow.ellipsis, style: tag),
          ),
        ),
      ],
    ]);
  }
}
