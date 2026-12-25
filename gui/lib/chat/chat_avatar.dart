// A Host's avatar with the mark of its state (round-table spec §5.3): the Host's own picture or its maze (ProfileHostAvatar),
// a ring round it, the mark in the middle. One widget for every small avatar of the chat: the phone's chat list, the chat
// page's top bar, the round table's row of covered Hosts, its card and its narrow list ([RtAvatar] wraps it). The canvas
// draws the same marks in CSS (gui/pages/static/canvas.css, .mark.*): a mark is a shape, not only a colour.
//
// | state    | middle                          | ring                         |
// | 等你     | accent diamond, blinks (lamp)    | accent, thick                |
// | 有话说   | three active dots                | brighter, thicker            |
// | 在干活   | active dot (lamp)                | as it is                     |
// | 空着     | a dim small dot                  | as it is                     |
// | 离线     | accent triangle (已断开's lamp)  | as it is; picture and ring dimmed (Paper: grey) |
import 'package:flutter/material.dart';

import '../host_profile_model.dart' show HostProfilesScope;
import '../l10n/words.dart';
import '../ui/host_avatar.dart' show ProfileHostAvatar;
import '../ui/lamp.dart';
import '../ui/tokens.dart';
import 'chat_model.dart';
import 'chat_words.dart';

/// How far in from a 32 px or smaller avatar's edge its picture sits: room for the ring at its thickest. The 28 px avatars
/// (the row over a chat, the card) get the 22 px maze of the Host card, whose walls still show that small.
const chatAvatarInset = 3.0;

/// The picture's inset for an avatar [size] wide; the same whatever the state, so the picture never moves (U8).
double chatAvatarInsetOf(double size) => size <= 32 ? chatAvatarInset : size * .11;

/// Paper's offline picture: grey, as the canvas does (`filter: grayscale(1)`); e-ink cannot dim.
const _grey = ColorFilter.matrix(<double>[
  .2126, .7152, .0722, 0, 0, //
  .2126, .7152, .0722, 0, 0, //
  .2126, .7152, .0722, 0, 0, //
  0, 0, 0, 1, 0,
]);

/// The ring's colour and width for [s].
(Color, double) chatRingOf(RappTokens t, ChatStatus s, double size) {
  final small = size <= 32;
  return switch (s) {
    ChatStatus.needsYou => (t.attention, t.eink ? 4 : (small ? 2.5 : 3)),
    ChatStatus.news => (t.on, t.eink ? 3.5 : (small ? 2 : 2.5)),
    _ => (t.eink ? t.line : t.fade(t.on, .55), t.stroke),
  };
}

class ChatAvatar extends StatelessWidget {
  const ChatAvatar({super.key, required this.host, this.size = 40, this.label = true});
  final ChatHost host;
  final double size;

  /// Says its state to a screen reader; false where the words are beside it already.
  final bool label;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final s = host.status;
    final offline = s == ChatStatus.offline;
    final (ring, width) = chatRingOf(t, s, size);
    final inset = chatAvatarInsetOf(size);
    final photo = HostProfilesScope.maybeOf(context)?.avatarOf(host.device) != null;
    Widget picture = ProfileHostAvatar(name: host.name, id: host.device, size: size - 2 * inset);
    if (offline && t.eink) picture = ColorFiltered(colorFilter: _grey, child: picture);
    // Dimmed: the picture and the ring; the triangle stays as loud as on the canvas.
    final body = Container(
      width: size,
      height: size,
      alignment: Alignment.center,
      decoration: BoxDecoration(shape: BoxShape.circle, color: t.raise.first, border: Border.all(color: ring, width: width)),
      child: picture,
    );
    final mark = _mark(t, s);
    final out = SizedBox.square(
      dimension: size,
      child: Stack(alignment: Alignment.center, children: [
        if (offline && !t.eink) Opacity(opacity: .45, child: body) else body,
        // A picture of its own gets a small well of the ground under the mark, so the mark reads on any picture.
        if (photo && mark != null)
          Container(
            key: const Key('chat-avatar-well'),
            width: size * .32,
            height: size * .32,
            decoration: BoxDecoration(shape: BoxShape.circle, color: t.eink ? t.bg : t.bg.withValues(alpha: .8)),
          ),
        ?mark,
      ]),
    );
    if (!label) return ExcludeSemantics(child: out);
    return Semantics(label: chatStatusWord(context.chatWords, s), excludeSemantics: true, child: out);
  }

  /// The shape in the middle; the lamps of the design language where it has one (等你 ◆ blinks, 已断开 ▲, 在干活 ●).
  Widget? _mark(RappTokens t, ChatStatus s) {
    final lamp = (size * .22).clamp(6.0, 14.0);
    switch (s) {
      case ChatStatus.needsYou:
        return StatusLamp(Lamp.waiting, key: const Key('chat-mark-needs-you'), size: lamp);
      case ChatStatus.offline:
        return StatusLamp(Lamp.disconnected, key: const Key('chat-mark-offline'), size: lamp);
      case ChatStatus.working:
        return StatusLamp(Lamp.active, key: const Key('chat-mark-working'), size: lamp * .8);
      case ChatStatus.idle:
        final d = (size * .08).clamp(3.0, 6.0);
        return Container(
          key: const Key('chat-mark-idle'),
          width: d,
          height: d,
          decoration: BoxDecoration(shape: BoxShape.circle, color: t.muted),
        );
      case ChatStatus.news:
        final d = (size * .08).clamp(3.0, 6.0);
        return Row(key: const Key('chat-mark-news'), mainAxisSize: MainAxisSize.min, children: [
          for (var i = 0; i < 3; i++) ...[
            if (i > 0) SizedBox(width: d * .6),
            Container(width: d, height: d, decoration: BoxDecoration(shape: BoxShape.circle, color: t.on)),
          ],
        ]);
    }
  }
}
