// What lies over the round table's canvas (round-table spec §5.4, §5.6, §13): the card of the one Host the owner keeps
// waiting longest, the layer of hold to talk, the row of small avatars over a chat, and the plain list a narrow window
// shows instead of the table. Every word here about which Host and what it asks comes from the app's own data
// ([ChatHost]), never from the page.
import 'dart:async';

import 'package:flutter/material.dart';

import '../canvas/canvas_link.dart' show CanvasRect;
import '../canvas/canvas_pane.dart' show CanvasHoldEnded;
import '../chat/chat_model.dart';
import '../chat/chat_pinned_ask.dart' show chatAskSettle, chatTint;
import '../chat/chat_words.dart';
import '../embed/voice_input.dart';
import '../l10n/chat/chat_l10n.dart';
import '../l10n/words.dart';
import '../ui/host_avatar.dart' show ProfileHostAvatar, hostCardAvatarSize;
import '../ui/tokens.dart';

/// How far outside the held avatar a press may be let go of and still send (contract §4: the hold's r, 24 wider).
const rtHoldSlack = 24.0;

/// Hold to talk as the round table needs it: the press is the page's, so the recogniser is started and ended here.
abstract class RtVoice implements Listenable {
  /// What has been heard so far.
  String get text;

  /// Starts listening; false when it could not.
  Future<bool> start();

  /// Ends listening: what was said.
  Future<String> stop();

  /// Ends listening; nothing is kept.
  Future<void> cancel();
}

/// [RtVoice] by the app's recogniser.
class RtVoiceInput implements RtVoice {
  RtVoiceInput(this.input);
  final VoiceInput input;

  @override
  String get text => input.text;

  @override
  Future<bool> start() async => await input.start() == VoiceStart.ok;

  @override
  Future<String> stop() => input.stop();

  @override
  Future<void> cancel() => input.cancel();

  @override
  void addListener(VoidCallback l) => input.addListener(l);

  @override
  void removeListener(VoidCallback l) => input.removeListener(l);
}

/// Whether the press ended where it still sends: inside [r] made [rtHoldSlack] wider all round. A shell that cannot tell
/// where ([CanvasHoldEnded.x] null) let go on it.
bool rtLetGoInside(CanvasHoldEnded e, CanvasRect r) {
  final x = e.x, y = e.y;
  if (x == null || y == null) return true;
  return x >= r.x - rtHoldSlack &&
      x <= r.x + r.width + rtHoldSlack &&
      y >= r.y - rtHoldSlack &&
      y <= r.y + r.height + rtHoldSlack;
}

/// One hold on a Host's avatar (spec §5.6): listening from the hold until the shell says the press ended; then said
/// (chat_say), or, while it waits for the owner, the answer to what it asks; what did not go opens its chat with the words
/// in the input and why.
class RtTalk extends ChangeNotifier {
  RtTalk({
    required this.voice,
    required this.say,
    required this.answer,
    required this.openChat,
    required this.tell,
    required this.hostOf,
    required this.words,
  });

  /// The recogniser; null: hold to talk is off here.
  final RtVoice? Function() voice;
  /// Says [text] to [device]'s Host; [everyone]: the hold was on the owner's seat (大群, which only says: never behind a turn).
  final Future<ChatSend> Function(String device, String text, {required bool everyone}) say;

  /// [text] as the answer to [ask] of [host]; true when it went that way.
  final Future<bool> Function(ChatHost host, ChatAsk ask, String text) answer;
  final void Function(String device, String draft, String why) openChat;

  /// One line for the person (a toast).
  final void Function(String words) tell;
  final ChatHost? Function(String device) hostOf;
  final ChatL10n Function() words;

  String? _device;
  CanvasRect? _at;
  bool _everyone = false;
  RtVoice? _voice;
  Future<bool>? _started;

  /// The device whose avatar is held; null when none is.
  String? get device => _device;

  /// Where the held seat is in the page's view, as the page said; null when none is held.
  CanvasRect? get at => _device == null ? null : _at;

  /// The hold was on the owner's own seat (said to the group, [device] taking it up).
  bool get everyone => _device != null && _everyone;
  RtVoice? get listening => _device == null ? null : _voice;

  /// The press on [device]'s avatar at [r] held; [everyone]: on the owner's seat, said to [device] as the one who takes up
  /// what is said to everyone (大群: always 「说」, whatever 全局设置 says for a working Host).
  Future<void> begin(String device, CanvasRect r, {bool everyone = false}) async {
    if (_device != null) return;
    final v = voice();
    if (v == null) {
      tell(words().rtNoVoice);
      return;
    }
    _device = device;
    _at = r;
    _everyone = everyone;
    _voice = v;
    notifyListeners();
    final started = _started = v.start();
    final ok = await started;
    if (!ok && identical(_started, started) && _device == device) {
      _device = null;
      _started = null;
      notifyListeners();
      tell(words().rtVoiceFailed);
    }
  }

  /// The press ended: let go on the avatar (or near it) sends; cancelled or let go away from it does not.
  Future<void> end(CanvasHoldEnded e) async {
    final d = _device, r = _at, v = _voice;
    if (d == null || r == null || v == null) return;
    _device = null;
    _at = null;
    final started = _started;
    _started = null;
    notifyListeners();
    if (e.cancelled || !rtLetGoInside(e, r)) {
      await v.cancel();
      return;
    }
    if (started != null && !await started) return;
    final text = (await v.stop()).trim();
    if (text.isEmpty) return;
    final w = words();
    final host = hostOf(d);
    final name = host?.deviceName ?? d;
    final s = await say(d, text, everyone: _everyone);
    switch (s.result) {
      case ChatResult.sent || ChatResult.read || ChatResult.unsure:
        tell(chatSendWord(w, s, device: name));
      case ChatResult.failed when s.reason == 'blocked':
        final ask = s.ask ?? host?.ask;
        if (host != null && ask != null && await answer(host, ask, text)) {
          tell(w.chatSentNow);
        } else {
          openChat(d, text, w.rtAnswerFirst);
        }
      case ChatResult.failed:
        openChat(d, text, chatSendWord(w, s, device: name));
    }
  }

  /// The page goes: a hold still on is dropped.
  Future<void> drop() async {
    final v = _voice;
    if (_device == null || v == null) return;
    _device = null;
    notifyListeners();
    await v.cancel();
  }
}

Color _ring(RappTokens t, ChatStatus s) => switch (s) {
      ChatStatus.needsYou || ChatStatus.offline => t.attention,
      ChatStatus.news => t.text,
      _ => t.line,
    };

/// How far in from a small avatar's edge its picture sits: room for the ring at its thickest (2.5). The 28 px avatars (the
/// row over a chat, the card) get the 22 px maze of the Host card ([hostCardAvatarSize]), whose walls still show that small.
const rtAvatarInset = 3.0;

/// A small avatar: the Host's own picture, or its maze, as everywhere else ([ProfileHostAvatar]), in a ring that says its
/// state; dimmed while offline.
class RtAvatar extends StatelessWidget {
  const RtAvatar({super.key, required this.host, this.size = 32});
  final ChatHost host;
  final double size;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final strong = host.status == ChatStatus.needsYou || host.status == ChatStatus.news;
    return Opacity(
      opacity: host.status == ChatStatus.offline && !t.eink ? .5 : 1,
      child: Container(
        key: Key('rt-avatar-${host.device}'),
        width: size,
        height: size,
        alignment: Alignment.center,
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          color: t.raise.first,
          border: Border.all(color: _ring(t, host.status), width: strong ? 2.5 : t.stroke),
        ),
        // The same size whatever the ring: the picture does not move when the state does (U8).
        child: ProfileHostAvatar(name: host.name, id: host.device, size: size - 2 * rtAvatarInset),
      ),
    );
  }
}

/// The card that leans out of the seat of the Host waiting longest (spec §5.4, sketch 04): one orange frame with whose
/// question it is, the question in large words, and its buttons ([actions], the phone card's), which cannot be pressed for
/// [chatAskSettle] after the question came up (a new status number waits again). What does not fit in its lines gets only
/// 「看全文」. [attached]: it stands out of that Host's seat, joined to it by a line (the page's); otherwise (beside the
/// canvas, or where the seat is not known) it says who and on which device with the Host's avatar.
class RtAskCard extends StatefulWidget {
  const RtAskCard({super.key, required this.host, required this.actions, required this.onSeeAll, this.attached = false});
  final ChatHost host;

  /// The buttons that answer it; null: only a way to its chat.
  final Widget? Function(BuildContext context) actions;
  final VoidCallback onSeeAll;
  final bool attached;

  /// The question's lines on the card.
  static const lines = 3;

  /// The question's words: large (spec §5.4).
  static TextStyle questionStyle(BuildContext context) {
    final t = RappTokens.of(context);
    final base = Theme.of(context).textTheme.bodyMedium!;
    return base.copyWith(color: t.text, fontSize: (base.fontSize ?? t.textSize) * 1.2, height: 1.4);
  }

  @override
  State<RtAskCard> createState() => _RtAskCardState();
}

class _RtAskCardState extends State<RtAskCard> {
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
  void didUpdateWidget(RtAskCard old) {
    super.didUpdateWidget(old);
    // Another question (a new status number), or another Host's: its buttons wait again.
    if (old.host.ask != widget.host.ask || old.host.device != widget.host.device) _arm();
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  bool _fits(BuildContext context, String text, double width) {
    final p = TextPainter(
      text: TextSpan(text: text, style: RtAskCard.questionStyle(context)),
      maxLines: RtAskCard.lines,
      textDirection: Directionality.of(context),
      textScaler: MediaQuery.textScalerOf(context),
    )..layout(maxWidth: width);
    final over = p.didExceedMaxLines;
    p.dispose();
    return !over;
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final host = widget.host;
    final ask = host.ask!;
    final style = Theme.of(context).textTheme.bodyMedium!;
    final small = style.copyWith(fontSize: (style.fontSize ?? t.textSize) - 1.5);
    // One frame: the accent's line round a faint wash of it over the window's own colour (none on Paper: the line says it).
    return Container(
      key: Key('rt-card-${host.device}'),
      decoration: t.floatBox(border: t.attention),
      clipBehavior: Clip.antiAlias,
      child: Container(
        color: chatTint(t, t.attention, .13),
        padding: const EdgeInsets.all(16),
        child: Material(
          type: MaterialType.transparency,
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
            Row(children: [
              if (!widget.attached) ...[RtAvatar(host: host, size: 28), const SizedBox(width: 8)],
              Expanded(
                child: Text(w.chatWaitsFor(host.name),
                    key: const Key('rt-card-who'),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: small.copyWith(color: t.attention, fontWeight: FontWeight.w600)),
              ),
              if (!widget.attached) ...[
                const SizedBox(width: 8),
                Text(host.deviceName, key: const Key('rt-card-device'), style: small.copyWith(color: t.muted)),
              ],
            ]),
            const SizedBox(height: 8),
            LayoutBuilder(builder: (context, box) {
              final fits = _fits(context, ask.msg, box.maxWidth);
              final buttons = fits ? widget.actions(context) : null;
              return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
                Text(ask.msg,
                    key: const Key('rt-card-ask'),
                    maxLines: RtAskCard.lines,
                    overflow: TextOverflow.ellipsis,
                    style: RtAskCard.questionStyle(context)),
                const SizedBox(height: 12),
                IgnorePointer(
                  key: const Key('rt-card-settle'),
                  ignoring: !_armed,
                  child: buttons ??
                      Align(
                        alignment: Alignment.centerLeft,
                        child: TextButton(
                          key: Key(fits ? 'rt-card-open' : 'rt-card-see-all'),
                          onPressed: widget.onSeeAll,
                          child: Text(fits ? w.rtOpenChat : w.rtSeeAll),
                        ),
                      ),
                ),
              ]);
            }),
          ]),
        ),
      ),
    );
  }
}

/// The layer of a hold on [name]'s avatar (sketch 05): to whom it is said, what has been heard (large), how to send or
/// not. It stands by the held avatar; the page draws the rings of sound round it.
class RtTalkLayer extends StatelessWidget {
  const RtTalkLayer({super.key, required this.name, required this.voice});
  final String name;
  final RtVoice voice;

  /// As wide as the card of a question.
  static const width = 300.0;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final style = Theme.of(context).textTheme.bodyMedium!;
    final small = style.copyWith(color: t.muted, fontSize: (style.fontSize ?? t.textSize) - 1.5);
    return Container(
      key: const Key('rt-talk'),
      width: width,
      padding: const EdgeInsets.fromLTRB(14, 10, 14, 10),
      decoration: t.floatBox(border: t.line),
      child: ListenableBuilder(
        listenable: voice,
        builder: (context, _) => Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text(w.rtTalkTo(name), key: const Key('rt-talk-to'), style: small.copyWith(fontSize: (style.fontSize ?? t.textSize) - 1)),
          if (voice.text.isNotEmpty) ...[
            const SizedBox(height: 2),
            Text(voice.text,
                key: const Key('rt-talk-heard'),
                maxLines: 4,
                overflow: TextOverflow.ellipsis,
                style: style.copyWith(color: t.text, fontSize: (style.fontSize ?? t.textSize) * 1.2, height: 1.4)),
          ],
          const SizedBox(height: 4),
          Text(w.rtHoldHint, style: small),
        ]),
      ),
    );
  }
}

/// The row over a chat that covers part of the table (spec §5.6): the Hosts it covers, a tap to switch to one, and the
/// summary button moved up from the table (§5.5).
class RtTopRow extends StatelessWidget {
  const RtTopRow({
    super.key,
    required this.covered,
    required this.onPick,
    required this.summary,
    required this.onSummary,
  });
  final List<ChatHost> covered;
  final void Function(String device) onPick;
  final ({String text, bool enabled}) summary;
  final VoidCallback onSummary;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Container(
      key: const Key('rt-top'),
      padding: const EdgeInsets.fromLTRB(12, 4, 8, 4),
      decoration: BoxDecoration(border: Border(bottom: t.side(t.line))),
      child: Row(children: [
        Expanded(
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: Row(children: [
              for (final h in covered)
                Padding(
                  padding: const EdgeInsets.only(right: 6),
                  child: Tooltip(
                    message: h.name,
                    child: InkWell(
                      key: Key('rt-top-${h.device}'),
                      borderRadius: BorderRadius.circular(t.r),
                      onTap: () => onPick(h.device),
                      // The name under the avatar: on a tablet there is no hover, and 「小布」「小红B」 share a letter.
                      child: SizedBox(
                        width: 60,
                        child: Padding(
                          padding: const EdgeInsets.symmetric(vertical: 2),
                          child: Column(mainAxisSize: MainAxisSize.min, children: [
                            RtAvatar(host: h, size: 28),
                            const SizedBox(height: 2),
                            Text(h.name,
                                key: Key('rt-top-name-${h.device}'),
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                textAlign: TextAlign.center,
                                style: TextStyle(color: t.muted, fontSize: t.textSize * .75, height: 1.1)),
                          ]),
                        ),
                      ),
                    ),
                  ),
                ),
            ]),
          ),
        ),
        RtSummaryButton(summary: summary, onTap: onSummary),
      ]),
    );
  }
}

/// 「N 件等你 · M 位有话说 ›」: 下一件. 「都没事」 cannot be tapped, and has no 「›」.
class RtSummaryButton extends StatelessWidget {
  const RtSummaryButton({super.key, required this.summary, required this.onTap});
  final ({String text, bool enabled}) summary;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => TextButton(
        key: const Key('rt-summary'),
        onPressed: summary.enabled ? onTap : null,
        child: Text(summary.enabled ? '${summary.text} ›' : summary.text),
      );
}

/// A narrow window's table (spec §17: the phone's way): one row per Host, waiting first, then as they sit.
class RtNarrowList extends StatelessWidget {
  const RtNarrowList({super.key, required this.hosts, required this.onOpen});
  final List<ChatHost> hosts;
  final void Function(String device) onOpen;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final style = Theme.of(context).textTheme.bodyMedium!;
    return ListView(key: const Key('rt-narrow'), children: [
      for (final h in chatOrder(hosts))
        InkWell(
          key: Key('rt-row-${h.device}'),
          onTap: () => onOpen(h.device),
          child: Container(
            constraints: const BoxConstraints(minHeight: 64),
            // Paper's line on the left takes its width off the padding: the avatar and the words stay where the other rows have them.
            padding: EdgeInsets.fromLTRB(h.status == ChatStatus.needsYou && t.eink ? 13 : 16, 8, 16, 8),
            // chatTint: no wash on Paper (t.fade does not fade there and turns the row solid); a line there instead.
            decoration: h.status == ChatStatus.needsYou
                ? BoxDecoration(
                    color: chatTint(t, t.attention, .10),
                    border: t.eink ? Border(left: BorderSide(color: t.attention, width: 3)) : null,
                  )
                : null,
            child: Row(children: [
              RtAvatar(host: h, size: 40),
              const SizedBox(width: 12),
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                  Text('${h.name} · ${h.deviceName}',
                      maxLines: 1, overflow: TextOverflow.ellipsis, style: style.copyWith(color: t.text, fontWeight: FontWeight.w600)),
                  Text(
                    h.status == ChatStatus.needsYou && h.ask != null ? h.ask!.msg : (h.last?.text ?? chatStatusWord(w, h.status)),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: style.copyWith(color: h.status == ChatStatus.news ? t.text : t.muted),
                  ),
                ]),
              ),
              const SizedBox(width: 8),
              Text(chatStatusWord(w, h.status), style: style.copyWith(color: t.muted)),
            ]),
          ),
        ),
    ]);
  }
}

