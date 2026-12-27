// What lies over the round table's canvas (round-table spec §5.4, §5.6, §13): the card of the one Host the owner keeps
// waiting longest, the layer of hold to talk, the row of small avatars over a chat, and the plain list a narrow window
// shows instead of the table. Every word here about which Host and what it asks comes from the app's own data
// ([ChatHost]), never from the page.
import 'dart:async';

import 'package:flutter/material.dart';

import '../canvas/canvas_link.dart' show CanvasRect;
import '../canvas/canvas_pane.dart' show CanvasHoldEnded;
import '../chat/chat_avatar.dart';
import '../chat/chat_role_tags.dart';
import '../chat/chat_model.dart';
import '../chat/chat_pinned_ask.dart' show chatAskSettle, chatTint;
import '../chat/chat_source.dart' show ChatException;
import '../chat/chat_words.dart';
import '../embed/voice_input.dart';
import '../l10n/chat/chat_l10n.dart';
import '../l10n/words.dart';
import '../ui/tokens.dart';
import 'rt_say_log.dart';

export 'rt_say_log.dart' show RtSayLog, rtTraceId;

/// How far outside the held avatar a press may be let go of and still send (contract §4: the hold's r, 24 wider).
const rtHoldSlack = 24.0;

/// How long a line said by a hold may take before it is taken as unsure: past the service's own wait for a far device
/// (rust/service/src/term_cmd/far.rs HOST_SEND_ALL, 97 s).
const rtSayWait = Duration(seconds: 110);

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
/// (chat_say), or, while it waits for the owner, the answer to what it asks. Nothing heard is lost without a word
/// (rt-voice-lost 12-27): each line is either said, or its words wait in a chat's input with why ([openChat], or the group
/// chat for a hold on the owner's seat), or the owner is told why nothing went. Each hold has a number ([RtSayLog]): the
/// app, the service and the Host's device note it with the length and how it went, never the words.
class RtTalk extends ChangeNotifier {
  RtTalk({
    required this.voice,
    required this.say,
    required this.answer,
    required this.openChat,
    required this.tell,
    required this.hostOf,
    required this.words,
    this.openGroup,
    this.log,
    this.sayWait = rtSayWait,
  });

  /// The recogniser; null: hold to talk is off here.
  final RtVoice? Function() voice;

  /// Says [text] to [device]'s Host; [everyone]: the hold was on the owner's seat (大群, which only says: never behind a
  /// turn). [trace]: the line's number, for the service and the Host's device to note.
  final Future<ChatSend> Function(String device, String text, {required bool everyone, String? trace}) say;

  /// [text] as the answer to [ask] of [host]; true when it went that way.
  final Future<bool> Function(ChatHost host, ChatAsk ask, String text) answer;
  final void Function(String device, String draft, String why) openChat;

  /// The group chat with [draft] in its input and why; null: [openChat] of the one who takes it up.
  final void Function(String draft, String why)? openGroup;

  /// One line for the person (a toast).
  final void Function(String words) tell;
  final ChatHost? Function(String device) hostOf;
  final ChatL10n Function() words;

  /// Where each hold's steps are noted (no words); null: nowhere.
  final RtSayLog? log;

  /// How long a line may take to be said before it is taken as unsure (the service gives up on a far device by 97 s).
  final Duration sayWait;

  String? _device;
  CanvasRect? _at;
  bool _everyone = false;
  RtVoice? _voice;
  Future<bool>? _started;
  String _trace = '';

  /// The last words the layer showed in this hold: what was seen is what goes, even when the recogniser ends with none
  /// (an error, an interruption, an empty final).
  String _heard = '';

  /// The device whose avatar is held; null when none is.
  String? get device => _device;

  /// Where the held seat is in the page's view, as the page said; null when none is held.
  CanvasRect? get at => _device == null ? null : _at;

  /// The hold was on the owner's own seat (said to the group, [device] taking it up).
  bool get everyone => _device != null && _everyone;
  RtVoice? get listening => _device == null ? null : _voice;

  /// The number of the hold going on, or the last one.
  String get trace => _trace;

  void _hear() {
    final t = _voice?.text.trim() ?? '';
    if (t.isNotEmpty) _heard = t;
  }

  void _note(String step, {int? len, String? result, String? device, bool? everyone}) =>
      log?.note(_trace, step, len: len, result: result, device: device, everyone: everyone);

  /// The press on [device]'s avatar at [r] held; [everyone]: on the owner's seat, said to [device] as the one who takes up
  /// what is said to everyone (大群: always 「说」, whatever 全局设置 says for a working Host).
  Future<void> begin(String device, CanvasRect r, {bool everyone = false}) async {
    if (_device != null) return;
    final v = voice();
    if (v == null) {
      tell(words().rtNoVoice);
      return;
    }
    _voice?.removeListener(_hear);
    _device = device;
    _at = r;
    _everyone = everyone;
    _voice = v;
    _heard = '';
    _trace = rtTraceId();
    v.addListener(_hear);
    _note('hold', device: device, everyone: everyone);
    notifyListeners();
    final started = _started = v.start();
    final ok = await started;
    if (!ok && identical(_started, started) && _device == device) {
      _device = null;
      _started = null;
      v.removeListener(_hear);
      notifyListeners();
      _note('listen', result: 'failed');
      tell(words().rtVoiceFailed);
    }
  }

  /// The words that did not go, back in an input with why: the group chat's for a hold on the owner's seat, else [device]'s
  /// chat.
  void _keep(String device, String text, String why, {required bool everyone}) {
    final g = openGroup;
    if (everyone && g != null) {
      g(text, why);
    } else {
      openChat(device, text, why);
    }
  }

  /// The press ended: let go on the avatar (or near it) sends; let go away from it does not (said so). A press the
  /// system took away (cancelled) keeps what was heard in the input.
  Future<void> end(CanvasHoldEnded e) async {
    final d = _device, r = _at, v = _voice;
    if (d == null || r == null || v == null) return;
    // Read now: another hold may begin while this one is still being said.
    final everyone = _everyone;
    _hear();
    _device = null;
    _at = null;
    final started = _started;
    _started = null;
    notifyListeners();
    final w = words();
    if (e.cancelled || !rtLetGoInside(e, r)) {
      v.removeListener(_hear);
      final heard = _heard;
      await v.cancel();
      if (!e.cancelled) {
        _note('let go', len: heard.length, result: 'slid off');
        if (heard.isNotEmpty) tell(w.rtTalkSlidOff);
        return;
      }
      _note('let go', len: heard.length, result: 'cancelled');
      if (heard.isNotEmpty) _keep(d, heard, w.rtTalkInterrupted, everyone: everyone);
      return;
    }
    if (started != null && !await started) {
      v.removeListener(_hear);
      return;
    }
    final stopped = (await v.stop()).trim();
    v.removeListener(_hear);
    // What the recogniser ended with; when that is nothing (it stopped by itself, was interrupted, or its final came
    // empty), the words the layer last showed.
    final text = stopped.isNotEmpty ? stopped : _heard;
    _note('heard', len: text.length, result: stopped.isNotEmpty ? 'final' : (text.isEmpty ? 'none' : 'shown'));
    if (text.isEmpty) {
      tell(w.rtHeardNothing);
      return;
    }
    final host = hostOf(d);
    final name = host?.deviceName ?? d;
    ChatSend s;
    try {
      s = await say(d, text, everyone: everyone, trace: _trace).timeout(sayWait);
    } on TimeoutException {
      s = ChatSend(text: text, at: DateTime.now().millisecondsSinceEpoch ~/ 1000, result: ChatResult.unsure);
    } catch (x) {
      s = ChatSend.notSent(text, x is ChatException ? x.code : 'error');
    }
    _note('said', len: text.length, result: s.result == ChatResult.failed ? 'failed:${s.reason ?? ''}' : s.result.name);
    switch (s.result) {
      // Held for the end of its turn (排到后面 for Claude Code): 「排着，这一轮完了送」; the chat has 「撤」.
      case ChatResult.sent || ChatResult.read || ChatResult.held:
        tell(chatSendWord(w, s, device: name));
      // It may not have gone: the words wait in the input, to be said again if no answer comes.
      case ChatResult.unsure:
        _keep(d, text, w.rtTalkUnsure, everyone: everyone);
      case ChatResult.failed when s.reason == 'blocked':
        final ask = s.ask ?? host?.ask;
        if (host != null && ask != null && await answer(host, ask, text)) {
          tell(w.chatSentNow);
        } else {
          _keep(d, text, w.rtAnswerFirst, everyone: everyone);
        }
      case ChatResult.failed:
        _keep(d, text, chatSendWord(w, s, device: name), everyone: everyone);
    }
  }

  /// The page goes: a hold still on is dropped; when words were heard, the owner is told they did not go.
  Future<void> drop() async {
    final v = _voice;
    if (_device == null || v == null) return;
    _hear();
    _device = null;
    v.removeListener(_hear);
    notifyListeners();
    _note('dropped', len: _heard.length, result: 'page closed');
    if (_heard.isNotEmpty) tell(words().rtTalkDropped);
    await v.cancel();
  }
}

/// A small avatar of the round table: [ChatAvatar], the same one as the phone's chat list (the picture or its maze, the
/// ring and the mark of its state, dimmed while offline).
class RtAvatar extends StatelessWidget {
  const RtAvatar({super.key, required this.host, this.size = 32});
  final ChatHost host;
  final double size;

  @override
  Widget build(BuildContext context) => ChatAvatar(key: Key('rt-avatar-${host.device}'), host: host, size: size);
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
  const RtNarrowList({super.key, required this.hosts, required this.onOpen, this.onMenu});
  final List<ChatHost> hosts;
  final void Function(String device) onOpen;

  /// A long press on a row: its seat's menu at that point (设为上位); null: none.
  final void Function(String device, Offset global)? onMenu;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final style = Theme.of(context).textTheme.bodyMedium!;
    return ListView(key: const Key('rt-narrow'), children: [
      for (final h in chatOrder(hosts))
        GestureDetector(
          onLongPressStart: onMenu == null ? null : (d) => onMenu!(h.device, d.globalPosition),
          child: InkWell(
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
                    ChatNameLine(host: h, text: '${h.name} · ${h.deviceName}', style: style.copyWith(color: t.text, fontWeight: FontWeight.w600)),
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
        ),
    ]);
  }
}

