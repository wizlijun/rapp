// What lies over the round table's canvas (round-table spec §5.4, §5.6, §13): the card of the one Host the owner keeps
// waiting longest, the layer of hold to talk, the row of small avatars over a chat, and the plain list a narrow window
// shows instead of the table. Every word here about which Host and what it asks comes from the app's own data
// ([ChatHost]), never from the page.
import 'dart:async';

import 'package:flutter/material.dart';

import '../canvas/canvas_link.dart' show CanvasRect;
import '../canvas/canvas_pane.dart' show CanvasHoldEnded;
import '../chat/chat_model.dart';
import '../chat/chat_pinned_ask.dart';
import '../chat/chat_words.dart';
import '../embed/voice_input.dart';
import '../l10n/chat/chat_l10n.dart';
import '../l10n/words.dart';
import '../ui/tokens.dart';
import 'roundtable_scene.dart';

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
  final Future<ChatSend> Function(String device, String text) say;

  /// [text] as the answer to [ask] of [host]; true when it went that way.
  final Future<bool> Function(ChatHost host, ChatAsk ask, String text) answer;
  final void Function(String device, String draft, String why) openChat;

  /// One line for the person (a toast).
  final void Function(String words) tell;
  final ChatHost? Function(String device) hostOf;
  final ChatL10n Function() words;

  String? _device;
  CanvasRect? _at;
  RtVoice? _voice;
  Future<bool>? _started;

  /// The device whose avatar is held; null when none is.
  String? get device => _device;
  RtVoice? get listening => _device == null ? null : _voice;

  /// The press on [device]'s avatar at [r] held.
  Future<void> begin(String device, CanvasRect r) async {
    if (_device != null) return;
    final v = voice();
    if (v == null) {
      tell(words().rtNoVoice);
      return;
    }
    _device = device;
    _at = r;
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
    final s = await say(d, text);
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

/// A small avatar: the Host's first letter in a ring that says its state.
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
        width: size,
        height: size,
        alignment: Alignment.center,
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          color: t.raise.first,
          border: Border.all(color: _ring(t, host.status), width: strong ? 2.5 : t.stroke),
        ),
        child: Text(rtInitial(host.name), style: TextStyle(color: t.text, fontSize: size * .42, fontWeight: FontWeight.w600)),
      ),
    );
  }
}

/// The card that leans out of the seat of the Host waiting longest (spec §5.4): who it is, what it asks in large words, and
/// its buttons ([actions], the phone card's), which cannot be pressed for [chatAskSettle] after the question came up, as
/// on the chat page's pinned question. What does not fit in its lines gets only 「看全文」. Not [ChatPinnedAsk] itself: that
/// one says 「你在回答：…」, and on the card the person has not begun to answer.
class RtAskCard extends StatelessWidget {
  const RtAskCard({super.key, required this.host, required this.actions, required this.onSeeAll});
  final ChatHost host;

  /// The buttons that answer it; null: only a way to its chat.
  final Widget? Function(BuildContext context) actions;
  final VoidCallback onSeeAll;

  /// The question's lines on the card.
  static const lines = 3;

  static TextStyle _askStyle(BuildContext context) {
    final base = Theme.of(context).textTheme.bodyMedium!;
    return base.copyWith(fontSize: (base.fontSize ?? 14) * 1.25, fontWeight: FontWeight.w600, height: 1.3);
  }

  bool _fits(BuildContext context, String text, double width) {
    final p = TextPainter(
      text: TextSpan(text: text, style: _askStyle(context)),
      maxLines: lines,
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
    final ask = host.ask!;
    final style = Theme.of(context).textTheme.bodyMedium!;
    return Container(
      key: Key('rt-card-${host.device}'),
      decoration: t.raiseBox(border: t.attention),
      clipBehavior: Clip.antiAlias,
      child: Material(
        type: MaterialType.transparency,
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 10, 12, 4),
            child: Row(children: [
              RtAvatar(host: host, size: 28),
              const SizedBox(width: 8),
              Expanded(
                child: Text(w.rtWaitsForYou(host.name),
                    key: const Key('rt-card-who'),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: style.copyWith(color: t.muted)),
              ),
              const SizedBox(width: 8),
              Text(host.deviceName, style: style.copyWith(color: t.muted, fontSize: (style.fontSize ?? 14) - 1)),
            ]),
          ),
          LayoutBuilder(builder: (context, box) {
            final fits = _fits(context, ask.msg, box.maxWidth - 24);
            final buttons = fits ? actions(context) : null;
            return Container(
              padding: const EdgeInsets.fromLTRB(12, 4, 12, 10),
              color: t.fade(t.attention, .10),
              child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
                Text(ask.msg,
                    key: const Key('rt-card-ask'),
                    maxLines: lines,
                    overflow: TextOverflow.ellipsis,
                    style: _askStyle(context).copyWith(color: t.text)),
                const SizedBox(height: 8),
                RtSettle(
                  // A new question (a new status number) is a new card, its buttons waiting again.
                  ask: ask,
                  child: buttons ??
                      Align(
                        alignment: Alignment.centerLeft,
                        child: TextButton(
                          key: Key(fits ? 'rt-card-open' : 'rt-card-see-all'),
                          onPressed: onSeeAll,
                          child: Text(fits ? w.rtOpenChat : w.rtSeeAll),
                        ),
                      ),
                ),
              ]),
            );
          }),
        ]),
      ),
    );
  }
}

/// [child] cannot be pressed until [chatAskSettle] after [ask] came up (spec §5.4, §17), as [ChatPinnedAsk]'s buttons;
/// another question waits again.
class RtSettle extends StatefulWidget {
  const RtSettle({super.key, required this.ask, required this.child});
  final ChatAsk ask;
  final Widget child;

  @override
  State<RtSettle> createState() => _RtSettleState();
}

class _RtSettleState extends State<RtSettle> {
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
  void didUpdateWidget(RtSettle old) {
    super.didUpdateWidget(old);
    if (old.ask != widget.ask) _arm();
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) =>
      IgnorePointer(key: const Key('rt-card-settle'), ignoring: !_armed, child: widget.child);
}

/// The layer of a hold on [host]'s avatar: whom it is said to, what has been heard, how to send or not.
class RtTalkLayer extends StatelessWidget {
  const RtTalkLayer({super.key, required this.name, required this.voice});
  final String name;
  final RtVoice voice;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final style = Theme.of(context).textTheme.bodyMedium!;
    return Container(
      key: const Key('rt-talk'),
      constraints: const BoxConstraints(maxWidth: 480),
      padding: const EdgeInsets.all(16),
      decoration: t.floatBox(border: t.select),
      child: ListenableBuilder(
        listenable: voice,
        builder: (context, _) => Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Row(children: [
            Icon(Icons.mic, color: t.text),
            const SizedBox(width: 8),
            Expanded(
              child: Text(w.rtTalkTo(name),
                  key: const Key('rt-talk-to'), style: style.copyWith(color: t.text, fontWeight: FontWeight.w600)),
            ),
          ]),
          if (voice.text.isNotEmpty) ...[
            const SizedBox(height: 8),
            Text(voice.text, key: const Key('rt-talk-heard'), maxLines: 4, overflow: TextOverflow.ellipsis, style: style.copyWith(color: t.text)),
          ],
          const SizedBox(height: 8),
          Text(w.rtHoldHint, style: style.copyWith(color: t.muted, fontSize: (style.fontSize ?? 14) - 1)),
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
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
            color: h.status == ChatStatus.needsYou ? t.fade(t.attention, .10) : null,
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

