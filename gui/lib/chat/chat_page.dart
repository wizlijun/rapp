// One Host's chat (round-table spec §6, §7.2): the lines said to it, each with its last answer, one turn after another; what
// it waits on pinned over the reply bar; what came of each line said here. The phone (S3) and the round table (S4) show the
// same page; what differs comes in by the slots: the answer card, hold to talk, the terminal, the round table's own row.
import 'dart:async';
import 'dart:math' as math;

import 'package:clock/clock.dart';
import 'package:flutter/material.dart';

import '../l10n/chat/chat_l10n.dart';
import '../l10n/words.dart';
import '../ui/lamp.dart';
import '../ui/tokens.dart';
import 'chat_avatar.dart';
import 'chat_drafts.dart';
import 'chat_project_names.dart';
import 'chat_model.dart';
import 'chat_pinned_ask.dart';
import 'chat_reply_bar.dart';
import 'chat_source.dart';
import 'chat_words.dart';
import 'metric_bar.dart';

/// How many lines of an answer show before 「看全文」 (spec §17).
const chatAnswerLines = 6;

/// How often an open chat is asked again; the Host's state comes with every third.
const chatRefresh = Duration(seconds: 5);

/// How often 「等它空了再送」 tries again.
const chatWaitGap = Duration(seconds: 3);

/// How many turns are asked for at a time; opened at a turn older than those, one page more is asked (rt-handle).
const chatLogPage = 20;

/// Opened at one turn (rt-handle): where it is brought to in the list (0 its top at the top, 1 its bottom at the bottom: a
/// little below the middle), and how long it is lit.
const chatTurnAlign = .6;
const chatTurnLit = Duration(milliseconds: 1500);

/// The slack between two devices' clocks when a line said here is looked for among the turns.
const _slack = 5;

class ChatPage extends StatefulWidget {
  const ChatPage({
    super.key,
    required this.source,
    required this.device,
    this.host,
    this.top,
    this.onClose,
    this.draft,
    this.draftWhy,
    this.askCard,
    this.hold,
    this.onTerminal,
    this.answer,
    this.metrics,
    this.refresh = chatRefresh,
    this.queueFirst,
    this.closeAtEnd = false,
    this.turnAt,
    this.drafts,
  });

  /// Where the words in the input wait while the app lives (phone-offline spec: memory only); null: they go with the
  /// page.
  final ChatDrafts? drafts;

  /// The turn to open at (rt-handle, 东家 12-26): the `at` of one of [device]'s turns, as its chat_log and the group chat
  /// both have it (a bubble on the desk, a line's card). It is brought to a little below the middle ([chatTurnAlign]) and
  /// lit for a moment ([chatTurnLit]; not with 减少动画 or Paper). Older than the turns that came: one page more is asked;
  /// still not there, the end, no error. Null (a seat, a row of the list, a name): the end, the latest line.
  final int? turnAt;

  /// [onClose] as an × at the right end of the top bar, right of 「进终端」, and no ← on the left: the round table, where
  /// the chat covers part of the table (sketch 06). False: a ← on the left (the phone).
  final bool closeAtEnd;

  /// 全局设置 「干活时发的话」 (spec §12), read when used: true, words to it while it works go behind its turn (the tap on
  /// 「说」 and hold to talk; a long press on 「说」 still offers both). Null: as soon as it can.
  final bool Function()? queueFirst;

  final ChatSource source;

  /// The device whose Host it is.
  final String device;

  /// What the list knew of it; asked again either way.
  final ChatHost? host;

  /// Over the top bar: the round table's row of the Hosts it covers (S4, sketch 06).
  final Widget? top;
  final VoidCallback? onClose;

  /// Words that did not go, put in the input, and why ([draftWhy], shown over it).
  final String? draft, draftWhy;

  /// The buttons of what it waits on (the phone's reply card); null: the question and 「进终端」 only.
  final Widget Function(BuildContext context, ChatHost host)? askCard;

  /// Hold to talk, given what to do with the words; null: none.
  final Widget Function(BuildContext context, void Function(String text) say)? hold;

  /// Answers what it waits on with words (the way answers go, with its status number: spec §9 rule 4); whether they
  /// went. Null: while it waits there is no input, only [askCard].
  final Future<bool> Function(ChatHost host, String text)? answer;

  /// Goes to the Host's terminal; false: there is none to go to (「找不到 … 的终端。」). Null: no 「进终端」.
  final bool Function()? onTerminal;

  /// The bars over avatars (`metric_ls`); null: two empty places.
  final MetricBoard? metrics;
  final Duration refresh;

  @override
  State<ChatPage> createState() => _ChatPageState();
}

class _ChatPageState extends State<ChatPage> {
  final _input = TextEditingController();
  final _scroll = ScrollController();
  final _landing = GlobalKey();
  ChatHost? _host;
  ChatLog? _log;
  String? _error;
  bool _notFound = false;
  bool _landed = false, _seenSent = false;
  Timer? _timer;
  int _tick = 0;

  /// How many turns are asked for: one page, two once opened at a turn older than the first page held (kept from then on,
  /// so the turn stays).
  int _limit = chatLogPage;

  /// The turn opened at, once found (its row is [_landing]); the one lit for a moment.
  int? _goTo, _lit;
  Timer? _litTimer;

  /// Lines said here that went and are not among the turns yet.
  final List<ChatSend> _sends = [];

  /// The turns lines said here went in as: 「它读到了」 under them.
  final Set<int> _readAt = {};

  /// The last line that did not go: its words are back in the input.
  ChatSend? _failed;
  String? _why;

  /// 「等它空了再送」 runs for this line.
  String? _waiting;
  Timer? _waitTimer;
  String? _stopNot;

  /// Words on their way: shown while 「说」 waits for its answer; when they were said.
  String? _saying;
  int _sayingAt = 0;

  /// Held lines being taken back (「撤」), by number; the last take-back did not go.
  final Set<int> _unsaying = {};
  bool _unsayNot = false;

  final Set<int> _open = {};

  @override
  void initState() {
    super.initState();
    _host = widget.host;
    final drafts = widget.drafts;
    if (drafts != null) {
      _input.text = drafts.opening(_draftKey, widget.draft);
      _input.addListener(_keepDraft);
      _keepDraft();
    } else if (widget.draft case final d? when d.isNotEmpty) {
      _input.text = d;
    }
    _why = widget.draftWhy;
    unawaited(_load(all: true));
    _timer = Timer.periodic(widget.refresh, (_) => _load(all: ++_tick % 3 == 0));
  }

  @override
  void dispose() {
    _timer?.cancel();
    _waitTimer?.cancel();
    _litTimer?.cancel();
    _input.dispose();
    _scroll.dispose();
    super.dispose();
  }

  bool get _offline => (_host?.status == ChatStatus.offline) || _log?.staleAt != null;

  String get _draftKey => ChatDrafts.chat(widget.device);

  /// What waits in [ChatPage.drafts]: the input, and words on their way (cleared from it, back in it if they do not go).
  void _keepDraft() =>
      widget.drafts?.put(_draftKey, [_saying ?? '', _input.text].where((t) => t.trim().isNotEmpty).join('\n'));

  /// This phone or tablet does not reach its device (rt-reach): its seat and what [ChatSource.log] could read show, the
  /// reply bar shows unusable, and why; no error over it.
  bool get _notReached => _host?.notReached ?? false;
  String get _deviceName => _host?.deviceName ?? _log?.deviceName ?? widget.device;
  String get _name => _host?.name ?? _log?.name ?? _deviceName;

  Future<void> _load({bool all = false}) async {
    if (all) {
      try {
        final b = await widget.source.ls();
        final h = b.hosts.where((h) => h.device == widget.device).firstOrNull;
        if (mounted && h != null) setState(() => _host = h);
      } catch (_) {
        // The chat itself says what is wrong.
      }
    }
    try {
      final pending = [for (final s in _sends) if (s.result != ChatResult.failed) s];
      final log = await widget.source.log(widget.device, limit: _limit, sent: pending);
      if (!mounted) return;
      setState(() {
        _log = log;
        _error = null;
        _match(log);
      });
      _land(log);
    } on ChatException catch (e) {
      if (mounted) setState(() => _error = e.code);
    } catch (e) {
      if (mounted) setState(() => _error = '$e');
    }
  }

  /// The lines said here that the log has now: out of [_sends], 「它读到了」 under their turn. Each turn once.
  void _match(ChatLog log) {
    final taken = <int>{..._readAt};
    for (final s in [..._sends]) {
      final turn = log.rows.whereType<ChatTurn>().where((r) =>
          !taken.contains(r.at) && r.at + _slack >= s.at && (r.read || r.who.owner) && (r.text ?? '').trim() == s.text.trim()).firstOrNull;
      if (turn == null) continue;
      taken.add(turn.at);
      _readAt.add(turn.at);
      _sends.remove(s);
    }
  }

  /// Opens once (spec §6, rt-handle): at [ChatPage.turnAt] when it is among the turns (one page more first when it is
  /// older than they are), else at the end. Seen from then on.
  void _land(ChatLog log) {
    if (_landed || log.rows.isEmpty) return;
    final at = widget.turnAt;
    final i = at == null ? -1 : log.rows.indexWhere((r) => r is ChatTurn && r.at == at);
    if (at != null && i < 0 && log.more && _limit == chatLogPage) {
      _limit += chatLogPage;
      unawaited(_load());
      return;
    }
    _landed = true;
    if (i >= 0) {
      setState(() => _goTo = at);
      WidgetsBinding.instance.addPostFrameCallback((_) => _bring(at!, i, log.rows.length));
    } else {
      _toEnd();
    }
    if (!_seenSent && log.staleAt == null) {
      _seenSent = true;
      unawaited(widget.source.seen(widget.device).then((_) {}, onError: (_) {}));
    }
  }

  Future<void> _say(String text, {bool queue = false, bool again = false}) async {
    text = text.trim();
    if (text.isEmpty) return;
    if (!again) {
      setState(() {
        _saying = text;
        _sayingAt = clock.now().millisecondsSinceEpoch ~/ 1000;
        _failed = null;
        _why = null;
        _stopNot = null;
        _unsayNot = false;
        _input.clear();
      });
      _toEnd();
    }
    final s = await widget.source.say(widget.device, text, queue: queue);
    if (!mounted) return;
    // 「等它空了再送」: still busy, try again later; cancelled meanwhile, nothing more.
    if (again && (_waiting == null || (s.result == ChatResult.failed && s.reason == 'working'))) return;
    setState(() {
      _saying = null;
      _stopWaiting();
      if (s.result == ChatResult.failed) {
        // Never sent again by itself (spec §9 rule 3): the words wait in the input, and why.
        _failed = s;
        final now = _input.text;
        _input.text = now.trim().isEmpty ? s.text : '${s.text}\n$now';
        _input.selection = TextSelection.collapsed(offset: _input.text.length);
      } else {
        _sends.add(s);
      }
    });
    _keepDraft();
    // What came of it shows at the end, where it was said: the line under it, or 「没送到」 over the input (it takes room
    // from the list, which would otherwise hide half of the last line).
    _toEnd();
    if (s.result == ChatResult.failed && s.reason == 'blocked') unawaited(_load(all: true));
    if (s.result != ChatResult.failed) unawaited(_load());
  }

  /// Brings the turn at [at] (row [i] of [n]) into sight, a little below the middle, and lights it unless animations are
  /// off. A row far off is not built yet: the list goes about where it is first, then again (a few times at most; then the
  /// end).
  void _bring(int at, int i, int n, [int tries = 0]) {
    if (!mounted) return;
    final c = _landing.currentContext;
    if (c != null && c.mounted) {
      Scrollable.ensureVisible(c, alignment: chatTurnAlign);
      if (!MediaQuery.disableAnimationsOf(context)) {
        setState(() => _lit = at);
        _litTimer?.cancel();
        _litTimer = Timer(chatTurnLit, () {
          if (mounted) setState(() => _lit = null);
        });
      }
      return;
    }
    if (!_scroll.hasClients || tries >= 4) return _toEnd();
    _scroll.jumpTo(_scroll.position.maxScrollExtent * i / math.max(1, n - 1));
    WidgetsBinding.instance.addPostFrameCallback((_) => _bring(at, i, n, tries + 1));
  }

  /// Scrolls to the end of the chat once this frame is laid out (the list may have just grown, or lost room).
  void _toEnd() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && _scroll.hasClients) _scroll.jumpTo(_scroll.position.maxScrollExtent);
    });
  }

  bool _answerNot = false;

  /// Words that answer what it waits on: never 「说」 (it would be refused, `blocked`), never taken for 「好」. Not gone: back
  /// in the input.
  Future<void> _reply(ChatHost host, String text) async {
    text = text.trim();
    final go = widget.answer;
    if (text.isEmpty || go == null) return;
    setState(() {
      _answerNot = false;
      _input.clear();
    });
    final ok = await go(host, text);
    if (!mounted) return;
    if (!ok) {
      setState(() {
        _answerNot = true;
        if (_input.text.trim().isEmpty) _input.text = text;
      });
      _toEnd();
    } else {
      unawaited(_load(all: true));
    }
  }

  Widget _barLineText(BuildContext context, String text, Key key) => Padding(
      padding: const EdgeInsets.fromLTRB(12, 4, 12, 0),
      child: Text(text, key: key, style: Theme.of(context).textTheme.bodySmall!.copyWith(color: RappTokens.of(context).muted)));

  /// 「等它空了再送」: tries every [chatWaitGap] here, where it is seen and can be cancelled, until it went or was refused
  /// for another reason.
  void _waitFree() {
    if (_failed == null) return;
    final text = _input.text.trim();
    if (text.isEmpty) return;
    setState(() {
      _waiting = text;
      _failed = null;
      _input.clear();
    });
    _waitTimer?.cancel();
    _waitTimer = Timer.periodic(chatWaitGap, (_) {
      final t = _waiting;
      if (t != null) unawaited(_say(t, again: true));
    });
  }

  void _stopWaiting() {
    _waitTimer?.cancel();
    _waitTimer = null;
    _waiting = null;
  }

  void _cancelWait() {
    final t = _waiting;
    setState(() {
      _stopWaiting();
      if (t != null && _input.text.trim().isEmpty) _input.text = t;
    });
  }

  Future<void> _stop() async {
    setState(() => _stopNot = null);
    try {
      await widget.source.stop(widget.device);
      unawaited(_load(all: true));
    } on ChatException catch (e) {
      if (mounted) setState(() => _stopNot = e.code);
    } catch (e) {
      if (mounted) setState(() => _stopNot = '$e');
    }
  }

  /// 「撤」: the line held for the end of the turn, number [id], is not sent; its words come back to an empty input. Gone in
  /// meanwhile (or the device cannot be asked): said under the input, and the chat shows where it is.
  Future<void> _unsay(int id, String text) async {
    if (!_unsaying.add(id)) return;
    setState(() => _unsayNot = false);
    try {
      await widget.source.unsay(widget.device, id);
      if (!mounted) return;
      setState(() {
        _sends.removeWhere((s) => s.heldId == id);
        if (_input.text.trim().isEmpty) {
          _input.text = text;
          _input.selection = TextSelection.collapsed(offset: _input.text.length);
        }
      });
    } catch (_) {
      if (mounted) setState(() => _unsayNot = true);
    } finally {
      _unsaying.remove(id);
      unawaited(_load());
    }
  }

  void _terminal() {
    final go = widget.onTerminal;
    if (go == null) return;
    final found = go();
    if (mounted) setState(() => _notFound = !found);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final host = _host;
    final waits = host != null && host.status == ChatStatus.needsYou && host.ask != null && !_offline;
    final log = _log;
    final error = _error;
    return Material(
      color: t.bg,
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        ?widget.top,
        _top(context),
        if (_notFound)
          _banner(context, w.chatTermNotFound(_name), key: const Key('chat-not-found'), action: (w.chatTryAgain, _terminal), alert: true),
        if (_notReached)
          _banner(context, w.chatNotReachedHere, key: const Key('chat-not-reached'), alert: true)
        else if (_offline)
          _banner(context, w.chatOfflineSeen, key: const Key('chat-offline'), alert: true),
        if (log != null && log.oldDevice) _banner(context, w.chatOldDevice, key: const Key('chat-old-device')),
        if (error != null && !_notReached && (log == null || log.rows.isEmpty))
          _banner(context, w.chatLogFailed(chatWhyWord(w, error, device: _deviceName)),
              key: const Key('chat-error'), action: (w.chatTryAgain, () => _load(all: true))),
        Expanded(child: _list(context, log)),
        if (waits)
          ChatPinnedAsk(
            ask: host.ask!,
            who: _name,
            child: widget.askCard?.call(context, host) ??
                Align(
                  alignment: Alignment.centerLeft,
                  child: widget.onTerminal == null
                      ? const SizedBox.shrink()
                      : TextButton(key: const Key('chat-ask-terminal'), onPressed: _terminal, child: Text(w.chatGoTerminal)),
                ),
          ),
        if (waits && widget.answer != null) ...[
          _barLineText(context, w.chatAnswering(host.ask!.msg), const Key('chat-answering')),
          if (_answerNot) _barLineText(context, context.chatWords.chatAnswerNot, const Key('chat-answer-not')),
          Padding(
            key: const Key('chat-reply-bar'),
            padding: EdgeInsets.fromLTRB(12, 8, 12, 8 + MediaQuery.viewInsetsOf(context).bottom),
            child: ChatReplyBar(
              input: _input,
              working: false,
              hint: w.chatAnswerHint,
              onSay: ({required queue}) => _reply(host, _input.text),
              onStop: () {},
              hold: widget.hold?.call(context, (text) => _reply(host, text)),
            ),
          ),
        ],
        if (!_offline && !waits) ...[
          if (_failed != null || _why != null || _waiting != null || _stopNot != null || _unsayNot) _barLine(context),
          Padding(
            key: const Key('chat-reply-bar'),
            padding: EdgeInsets.fromLTRB(12, 8, 12, 8 + MediaQuery.viewInsetsOf(context).bottom),
            child: ChatReplyBar(
              input: _input,
              working: host?.status == ChatStatus.working,
              queueFirst: widget.queueFirst?.call() ?? false,
              onSay: ({required queue}) => _say(_input.text, queue: queue),
              onStop: _stop,
              hold: widget.hold?.call(
                  context, (text) => _say(text, queue: (widget.queueFirst?.call() ?? false) && _host?.status == ChatStatus.working)),
            ),
          ),
        ],
        if (_notReached)
          Padding(
            key: const Key('chat-reply-bar'),
            padding: EdgeInsets.fromLTRB(12, 8, 12, 8 + MediaQuery.paddingOf(context).bottom),
            child: ChatReplyBar(
              input: _input,
              working: false,
              enabled: false,
              hint: w.chatNotReached,
              onSay: ({required queue}) {},
              onStop: () {},
              hold: widget.hold?.call(context, (_) {}),
            ),
          )
        else if ((waits && widget.answer == null) || _offline)
          SizedBox(height: MediaQuery.paddingOf(context).bottom),
      ]),
    );
  }

  Widget _top(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final style = Theme.of(context).textTheme.bodyMedium!;
    final small = Theme.of(context).textTheme.bodySmall!.copyWith(color: t.muted);
    final roles = chatRoleWords(w, _host?.roles ?? const [], projectName: ChatProjectNames.of(context));
    final slots = (widget.metrics ?? const MetricBoard()).slots(widget.device);
    final host = _host;
    final close = widget.onClose;
    return Container(
      padding: const EdgeInsets.fromLTRB(4, 4, 4, 8),
      decoration: BoxDecoration(border: Border(bottom: t.side(t.line))),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(children: [
          if (close != null && !widget.closeAtEnd)
            IconButton(key: const Key('chat-close'), onPressed: close, icon: Icon(Icons.arrow_back, color: t.text))
          else
            const SizedBox(width: 12),
          // Who it is, at a glance (sketches 06, 11): its avatar with the mark of its state.
          if (host != null) ...[ChatAvatar(key: const Key('chat-top-avatar'), host: host, size: 36), const SizedBox(width: 10)],
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              Text(_name,
                  key: const Key('chat-title'),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: style.copyWith(color: t.text, fontWeight: FontWeight.w600)),
              // The device, then each role as a small tag; what does not fit goes to the next line, never cut off.
              Wrap(
                key: const Key('chat-subtitle'),
                spacing: 6,
                runSpacing: 2,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  Text(_deviceName, maxLines: 1, overflow: TextOverflow.ellipsis, style: t.monoOf(small)),
                  for (final r in roles)
                    Container(
                      key: Key('chat-role-$r'),
                      padding: const EdgeInsets.symmetric(horizontal: 6),
                      decoration: BoxDecoration(border: Border.fromBorderSide(t.side(t.line)), borderRadius: BorderRadius.circular(t.r)),
                      child: Text(r, maxLines: 1, overflow: TextOverflow.ellipsis, style: small),
                    ),
                ],
              ),
            ]),
          ),
          if (widget.onTerminal != null)
            TextButton(key: const Key('chat-terminal'), onPressed: _terminal, child: Text(w.chatGoTerminal, style: style.copyWith(color: t.on))),
          if (close != null && widget.closeAtEnd)
            IconButton(key: const Key('chat-close'), tooltip: w.chatCloseToTable, onPressed: close, icon: Icon(Icons.close, color: t.muted)),
        ]),
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 4, 12, 0),
          child: LayoutBuilder(
            builder: (context, box) {
              final each = ((box.maxWidth - 16) / 2).clamp(0.0, 200.0);
              return Row(children: [
                MetricBar(key: const Key('chat-metric-0'), slot: slots[0], width: each),
                const SizedBox(width: 16),
                MetricBar(key: const Key('chat-metric-1'), slot: slots[1], width: each),
              ]);
            },
          ),
        ),
      ]),
    );
  }

  /// A line over the chat. [alert]: what stops the owner (「找不到 … 的终端。」「离线 · 上次看到的」, sketch 07): ▲, an
  /// accent border and a faint accent fill; else a plain grey line.
  Widget _banner(BuildContext context, String text, {required Key key, (String, VoidCallback)? action, bool alert = false}) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    return Container(
      key: key,
      padding: EdgeInsets.fromLTRB(12, action == null ? 8 : 4, 8, action == null ? 8 : 4),
      decoration: alert
          ? BoxDecoration(color: chatTint(t, t.attention, .13), border: Border.fromBorderSide(t.side(t.attention)))
          : BoxDecoration(color: chatTint(t, t.muted, .12), border: t.eink ? Border(bottom: t.side(t.line)) : null),
      child: Row(children: [
        if (alert) ...[
          StatusLamp(Lamp.disconnected, key: const Key('chat-banner-mark'), size: 8),
          const SizedBox(width: 8),
        ],
        Expanded(child: Text(text, style: style.copyWith(color: t.text))),
        if (action != null)
          OutlinedButton(
            onPressed: action.$2,
            style: alert ? OutlinedButton.styleFrom(side: t.side(t.attention), foregroundColor: t.text) : null,
            child: Text(action.$1),
          ),
      ]),
    );
  }

  Widget _barLine(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final style = Theme.of(context).textTheme.bodySmall!.copyWith(color: t.muted);
    final f = _failed, stopNot = _stopNot;
    final Widget line;
    if (_waiting != null) {
      line = Row(children: [
        Expanded(child: Text(w.chatWaitingFree, key: const Key('chat-waiting'), style: style)),
        TextButton(key: const Key('chat-wait-cancel'), onPressed: _cancelWait, child: Text(w.chatCancel)),
      ]);
    } else if (f != null) {
      line = Row(children: [
        Expanded(child: Text(chatSendWord(w, f, device: _deviceName), key: const Key('chat-failed'), style: style)),
        if (f.reason == 'working') TextButton(key: const Key('chat-wait-free'), onPressed: _waitFree, child: Text(w.chatWaitFree)),
      ]);
    } else if (_unsayNot) {
      line = Text(w.chatUnsayFailed, key: const Key('chat-unsay-not'), style: style);
    } else if (stopNot != null) {
      line = Text(w.chatStopNot(chatWhyWord(w, stopNot, device: _deviceName)), key: const Key('chat-stop-not'), style: style);
    } else {
      line = Text(_why ?? '', key: const Key('chat-draft-why'), style: style);
    }
    return Padding(padding: const EdgeInsets.fromLTRB(12, 4, 12, 0), child: line);
  }

  Widget _list(BuildContext context, ChatLog? log) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final style = Theme.of(context).textTheme.bodyMedium!;
    if (log == null) return const SizedBox.shrink();
    // Held for the end of the turn: as the Host's device has it, once it says; one that went nowhere until a newer turn.
    final heldIds = {for (final h in log.held) h.id};
    final lastAt = log.rows.isEmpty ? 0 : log.rows.last.at;
    (String, VoidCallback)? undo(int id, String text) => (w.chatUnsay, () => unawaited(_unsay(id, text)));
    final items = <Widget>[
      for (final r in log.rows) KeyedSubtree(key: r is ChatTurn && r.at == _goTo ? _landing : null, child: _row(context, w, r)),
      for (final s in _sends)
        if (s.result != ChatResult.held || !heldIds.contains(s.heldId))
          _said(context, s.text, chatSendWord(w, s, device: _deviceName),
              at: s.at, action: s.result == ChatResult.held && s.heldId != null ? undo(s.heldId!, s.text) : null),
      for (final h in log.held)
        if ((h.waiting || (h.ended ?? h.at) >= lastAt) && chatHeldWord(w, h) != null)
          _said(context, h.text, chatHeldWord(w, h),
              key: Key('chat-held-${h.id}'), at: h.at, action: h.waiting ? undo(h.id, h.text) : null),
      if (_saying case final s?) _said(context, s, null, at: _sayingAt),
    ];
    if (items.isEmpty) {
      return Center(child: Text(w.chatNoHistory, key: const Key('chat-empty'), style: style.copyWith(color: t.muted)));
    }
    return ListView(
        key: const Key('chat-list'), controller: _scroll, padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8), children: items);
  }

  Widget _row(BuildContext context, ChatL10n w, ChatRow r) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    switch (r) {
      case ChatNew():
        return Padding(
          padding: const EdgeInsets.symmetric(vertical: 8),
          child: Row(children: [
            Expanded(child: Divider(color: t.line)),
            Padding(padding: const EdgeInsets.symmetric(horizontal: 8), child: Text(w.chatNewConvo, style: style.copyWith(color: t.muted))),
            Expanded(child: Divider(color: t.line)),
          ]),
        );
      case ChatTurn():
        final mark = chatWhoWord(w, r.who);
        final said = r.text ?? (r.who.kind == ChatWhoKind.keys ? w.chatTypedInTerm : '');
        // The turn opened at (rt-handle): a faint wash of the accent for a moment, going as it came.
        return AnimatedContainer(
          key: Key('chat-turn-${r.at}'),
          duration: const Duration(milliseconds: 300),
          decoration: BoxDecoration(color: chatTint(t, t.on, _lit == r.at ? .16 : 0), borderRadius: BorderRadius.circular(t.r)),
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            if (r.who.owner)
              _said(context, said, _readAt.contains(r.at) ? w.chatRead : null, key: Key('chat-said-${r.at}'), at: r.at)
            else
              Padding(
                key: Key('chat-said-${r.at}'),
                padding: const EdgeInsets.only(top: 8),
                // Where it came from, the words, when (sketch 11: 「来自 小布 帮看一下 relay 的日志 10:31」).
                child: Text.rich(
                  TextSpan(children: [
                    TextSpan(text: [?mark, said].join(' ')),
                    const TextSpan(text: '  '),
                    TextSpan(text: chatClock(r.at), style: t.monoOf(Theme.of(context).textTheme.bodySmall!.copyWith(color: t.muted))),
                  ]),
                  key: Key('chat-time-${r.at}'),
                  style: style.copyWith(color: t.muted),
                ),
              ),
            if (r.answer case final a?) _answer(context, w, r.at, a),
          ]),
        );
    }
  }

  /// A line said by the owner: on the right, with what came of it under it.
  Widget _said(BuildContext context, String text, String? outcome, {Key? key, required int at, (String, VoidCallback)? action}) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    final small = Theme.of(context).textTheme.bodySmall!.copyWith(color: t.muted);
    return Padding(
      key: key,
      padding: const EdgeInsets.only(top: 8, left: 48),
      child: Column(crossAxisAlignment: CrossAxisAlignment.end, children: [
        // Who and when (sketch 11): 「你 · 10:12」.
        Padding(
          padding: const EdgeInsets.only(bottom: 2),
          child: Text.rich(TextSpan(children: [TextSpan(text: '${context.chatWords.chatYou} · '), TextSpan(text: chatClock(at), style: t.monoOf(small))]),
              key: key == null ? null : Key('chat-time-$at'), style: small),
        ),
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
          decoration: BoxDecoration(
              color: chatTint(t, t.on, .14), border: t.eink ? Border.fromBorderSide(t.side(t.line)) : null, borderRadius: BorderRadius.circular(t.r)),
          child: Text(text, style: style.copyWith(color: t.text)),
        ),
        if (outcome != null)
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              Flexible(child: Text(outcome, style: Theme.of(context).textTheme.bodySmall!.copyWith(color: t.muted))),
              if (action != null)
                TextButton(
                    key: const Key('chat-unsay'),
                    style: TextButton.styleFrom(visualDensity: VisualDensity.compact),
                    onPressed: action.$2,
                    child: Text(action.$1)),
            ]),
          ),
      ]),
    );
  }

  Widget _answer(BuildContext context, ChatL10n w, int at, ChatAnswer a) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    final all = a.text.split('\n');
    final open = _open.contains(at);
    final long = all.length > chatAnswerLines;
    final shown = long && !open ? all.take(chatAnswerLines).join('\n') : a.text;
    return Padding(
      padding: const EdgeInsets.only(top: 6, right: 24),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(shown, key: Key('chat-answer-$at'), style: style.copyWith(color: t.text)),
        Row(children: [
          if (long)
            TextButton(
              key: Key('chat-show-all-$at'),
              onPressed: () => setState(() => open ? _open.remove(at) : _open.add(at)),
              child: Text(open ? w.chatShowLess : w.chatShowAll),
            ),
          if (widget.onTerminal != null)
            TextButton(key: Key('chat-process-$at'), onPressed: _terminal, child: Text(w.chatProcess, style: style.copyWith(color: t.muted))),
        ]),
      ]),
    );
  }
}
