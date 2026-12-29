// The group chat's page (round-table spec §7.3; plan Task 20): every Host on duty in one chat, by time, with the
// suggestions others put in; what waits for the owner pinned over the input, each marked with who waits; a line goes to the
// Host named with @ at its start, else to whoever takes up unnamed lines. The phone's chat list opens it from its top row,
// the round table from the owner's seat (and from a faint line, with only what those two said). Its bar has 「说」 only:
// no 「停」, no 「排到后面」 (to stop one, open its own chat).
import 'dart:async';

import 'package:flutter/material.dart';

import '../l10n/chat/chat_l10n.dart';
import '../l10n/words.dart';
import '../ui/tokens.dart';
import '../user_input.dart';
import 'chat_drafts.dart';
import 'chat_model.dart';
import 'chat_page.dart' show chatAnswerLines, chatRefresh;
import 'chat_pinned_ask.dart';
import 'chat_reply_bar.dart' show chatTap;
import 'chat_source.dart';
import 'chat_words.dart';
import 'everyone_model.dart';

/// The group chat as asked of the service or the hub (`chat_log {all}`).
typedef EveryoneLoad = Future<Everyone> Function({(String, String)? pair, List<Map<String, Object?>> sent});

/// How [source] asks for the group chat: this computer's service, or the device the hub asks for everyone's chats. Null
/// for any other source (nothing to ask).
EveryoneLoad? everyoneOf(ChatSource source) {
  Everyone read(Map<String, dynamic> m) {
    if (m['ok'] == false) throw ChatException('${m['error'] ?? 'unknown'}');
    return Everyone.fromJson(m);
  }

  if (source is ServiceChatSource) {
    return ({pair, sent = const []}) async {
      final c = await source.connect();
      try {
        return read(await c.requestRaw(everyoneLogCmd(pair: pair, sent: sent)));
      } finally {
        unawaited(c.close());
      }
    };
  }
  if (source is HubChatSource) {
    return ({pair, sent = const []}) async {
      final via = source.via() ?? (throw ChatException('offline'));
      return read(await source.hub.chat(via, 'log', everyoneLogCmd(pair: pair, sent: sent)..remove('cmd')));
    };
  }
  return null;
}

/// 10:02, in this device's time.
String everyoneTime(int at) {
  final d = DateTime.fromMillisecondsSinceEpoch(at * 1000);
  String two(int n) => n.toString().padLeft(2, '0');
  return '${two(d.hour)}:${two(d.minute)}';
}

/// The row that opens the group chat: on top of the phone's chat list, on top of a narrow round table's list.
class EveryoneRow extends StatelessWidget {
  const EveryoneRow({super.key, required this.onDuty, required this.onTap});

  /// How many Hosts are on duty.
  final int onDuty;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final style = Theme.of(context).textTheme.bodyMedium!;
    return InkWell(
      key: const Key('everyone-row'),
      onTap: onTap,
      child: Container(
        constraints: const BoxConstraints(minHeight: 64),
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
        decoration: BoxDecoration(border: Border(bottom: t.side(t.line))),
        child: Row(children: [
          Container(
            width: 40,
            height: 40,
            alignment: Alignment.center,
            decoration: BoxDecoration(shape: BoxShape.circle, border: Border.all(color: t.muted, width: 1.5)),
            child: Icon(Icons.groups_outlined, color: t.text, size: 22),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              Text(w.everyoneTitle, style: style.copyWith(color: t.text, fontWeight: FontWeight.w600)),
              Text(w.everyoneOnDuty(onDuty), maxLines: 1, overflow: TextOverflow.ellipsis, style: style.copyWith(color: t.muted)),
            ]),
          ),
        ]),
      ),
    );
  }
}

/// A line said here, until it is among the turns.
class _Sent {
  _Sent(this.device, this.name, this.send, {required this.unnamed});
  final String device, name;
  final ChatSend send;

  /// It named nobody: the one who takes up unnamed lines got it.
  final bool unnamed;
}

/// The slack between two devices' clocks when a line said here is looked for among the turns.
const _slack = 5;

class EveryonePage extends StatefulWidget {
  const EveryonePage({
    super.key,
    required this.load,
    required this.say,
    this.pair,
    this.onClose,
    this.answer,
    this.askCard,
    this.hold,
    this.refresh = chatRefresh,
    this.draft,
    this.draftWhy,
    this.drafts,
  });

  /// Where the words in the input wait while the app lives (phone-offline spec: memory only); null: they go with the
  /// page.
  final ChatDrafts? drafts;

  /// Words that did not go elsewhere, put in the input, and why ([draftWhy], shown over it until the next line is said).
  final String? draft, draftWhy;

  /// Asks for the group chat; null: there is nothing to ask (said so on the page).
  final EveryoneLoad? load;

  /// Says [text] to [device]'s Host (`chat_say`), never behind its turn.
  final Future<ChatSend> Function(String device, String text) say;

  /// Only what these two devices' Hosts said to each other (a faint line on the round table).
  final (String, String)? pair;
  final VoidCallback? onClose;

  /// Words that answer what [device]'s Host waits on (spec §9 rule 4); whether they went. Null: such a line cannot go.
  final Future<bool> Function(String device, String text)? answer;

  /// The buttons of what [device]'s Host waits on; null: the question only.
  final Widget? Function(BuildContext context, String device)? askCard;

  /// Hold to talk, given what to do with the words; null: none.
  final Widget Function(BuildContext context, void Function(String text) say)? hold;
  final Duration refresh;

  @override
  State<EveryonePage> createState() => _EveryonePageState();
}

class _EveryonePageState extends State<EveryonePage> {
  final _input = TextEditingController();
  final _scroll = ScrollController();
  Everyone? _g;
  String? _error;
  Timer? _timer;
  bool _landed = false;
  final List<_Sent> _sends = [];

  /// The turns lines said here went in as (`device/at`): 「它读到了」 under them from then on.
  final Set<String> _readAt = {};

  /// Words on their way.
  String? _saying;

  /// The last line that did not go (its words back in the input), and to whom.
  ChatSend? _failed;
  String? _failedTo;
  bool _answerNot = false;
  final Set<String> _open = {};

  /// Why [EveryonePage.draft] is in the input.
  String? _why;

  @override
  void initState() {
    super.initState();
    final drafts = widget.drafts;
    if (drafts != null) {
      _input.text = drafts.opening(ChatDrafts.everyone, widget.draft);
      _input.addListener(_keepDraft);
      _keepDraft();
    } else if (widget.draft case final d? when d.trim().isNotEmpty) {
      _input.text = d;
    }
    _why = widget.draftWhy;
    unawaited(_load());
    _timer = Timer.periodic(widget.refresh, (_) => _load());
  }

  @override
  void dispose() {
    _timer?.cancel();
    _input.dispose();
    _scroll.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final load = widget.load;
    if (load == null) {
      if (mounted && _error == null) setState(() => _error = 'old version');
      return;
    }
    try {
      final g = await load(pair: widget.pair, sent: [
        for (final s in _sends) {'device': s.device, 'text': s.send.text, 'sent_at': s.send.at},
      ]);
      if (!mounted) return;
      setState(() {
        _g = g;
        _error = null;
        _match(g);
      });
      if (!_landed && g.lines.isNotEmpty) {
        _landed = true;
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (_scroll.hasClients) _scroll.jumpTo(_scroll.position.maxScrollExtent);
        });
      }
    } on ChatException catch (e) {
      if (mounted) setState(() => _error = e.code);
    } catch (e) {
      if (mounted) setState(() => _error = '$e');
    }
  }

  /// The lines said here that the chat has now leave [_sends].
  void _match(Everyone g) {
    final taken = <String>{..._readAt};
    for (final s in [..._sends]) {
      final turn = g.lines.whereType<EveryoneTurn>().where((r) =>
          !taken.contains('${r.device}/${r.at}') &&
          r.device == s.device &&
          r.byOwner &&
          r.at + _slack >= s.send.at &&
          (r.text ?? '').trim() == s.send.text.trim()).firstOrNull;
      if (turn == null) continue;
      taken.add('${turn.device}/${turn.at}');
      _readAt.add('${turn.device}/${turn.at}');
      _sends.remove(s);
    }
  }

  /// Says [typed]; [held]: the words of hold to talk, which leave what is typed alone and, when they cannot go, wait in
  /// the input (never lost).
  Future<void> _say(String typed, {bool held = false}) async {
    final g = _g;
    final route = g == null ? null : routeOf(typed, g);
    final host = route?.host;
    if (route == null || host == null || route.text.isEmpty || _saying != null || (route.answers != null && widget.answer == null)) {
      if (held && typed.trim().isNotEmpty) setState(() => _keep(typed));
      return;
    }
    _going = typed;
    setState(() {
      _failed = null;
      _failedTo = null;
      _answerNot = false;
      _why = null;
      if (!held) _input.clear();
    });
    if (route.answers != null) {
      final go = widget.answer;
      final ok = go != null && await go(host.device, route.text);
      if (!mounted) return;
      _going = null;
      setState(() {
        if (!ok) {
          _answerNot = true;
          _keep(typed);
        }
      });
      _keepDraft();
      if (ok) unawaited(_load());
      return;
    }
    final cmd = route.sayCmd;
    if (cmd == null) {
      _going = null;
      _keepDraft();
      return;
    }
    setState(() => _saying = route.said);
    final s = await widget.say(host.device, route.said);
    if (!mounted) return;
    _going = null;
    setState(() {
      _saying = null;
      if (s.result == ChatResult.failed) {
        // Never sent again by itself (spec §9 rule 3): the words wait in the input, and why.
        _failed = s;
        _failedTo = host.deviceName.isEmpty ? host.name : host.deviceName;
        _keep(typed);
      } else {
        _sends.add(_Sent(host.device, host.name, s, unnamed: !route.named));
      }
    });
    _keepDraft();
    // Refused as it waits now (since the last ask): asked again at once, so the next line answers it.
    if (s.result != ChatResult.failed || s.reason == 'blocked') unawaited(_load());
  }

  /// Words on their way: cleared from the input, kept in [EveryonePage.drafts] until they went or are back in it.
  String? _going;

  void _keepDraft() =>
      widget.drafts?.put(ChatDrafts.everyone, [_going ?? '', _input.text].where((t) => t.trim().isNotEmpty).join('\n'));

  /// [typed] back in the input, before what is there now.
  void _keep(String typed) {
    final now = _input.text, t = typed.trim();
    if (now.trim() == t) return;
    _input.text = now.trim().isEmpty ? t : '$t\n$now';
    _input.selection = TextSelection.collapsed(offset: _input.text.length);
  }

  /// Puts `@name ` at the input's start, in place of any name there.
  void _name(String name) {
    final g = _g, now = _input.text;
    final r = g == null ? null : routeOf(now, g);
    final rest = r != null && r.named
        ? r.text
        : now.trimLeft().replaceFirst(RegExp(r'^[@＠][^\s,，:：]*[\s,，:：]*'), '').trim();
    _input.text = '@$name $rest';
    _input.selection = TextSelection.collapsed(offset: _input.text.length);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final g = _g;
    final error = _error;
    final style = Theme.of(context).textTheme.bodySmall!.copyWith(color: t.muted);
    return Material(
      key: const Key('everyone-page'),
      color: t.bg,
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        _top(context, w, g),
        if (g != null)
          for (final (name, device) in g.offline)
            _banner(context, w.everyoneOffline(name, device), key: Key('everyone-offline-$name')),
        if (g != null && g.pair == null && g.notes == 'no_center') _banner(context, w.everyoneNoNotes, key: const Key('everyone-no-notes')),
        if (error != null && (g == null || g.lines.isEmpty))
          _banner(context, w.chatLogFailed(chatWhyWord(w, error, device: '')), key: const Key('everyone-error')),
        Expanded(child: _list(context, w, g)),
        if (g != null && g.waiting.isNotEmpty)
          ConstrainedBox(
            constraints: const BoxConstraints(maxHeight: 280),
            child: SingleChildScrollView(
              child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                for (final h in g.waiting)
                  KeyedSubtree(
                    key: Key('everyone-waits-${h.device}'),
                    child: ChatPinnedAsk(
                      ask: ChatAsk(msg: h.ask!.msg, kind: h.ask!.kind, seq: h.ask!.seq),
                      who: h.name,
                      child: widget.askCard?.call(context, h.device) ?? const SizedBox.shrink(),
                    ),
                  ),
              ]),
            ),
          ),
        if (g != null && g.pair == null) ...[
          ValueListenableBuilder<TextEditingValue>(
            valueListenable: _input,
            builder: (context, v, _) {
              final line = _routeLine(w, v.text, g);
              final f = _failed;
              final shown = f != null
                  ? chatSendWord(w, f, device: _failedTo ?? '')
                  : _answerNot
                      ? w.chatAnswerNot
                      : _why ?? line;
              if (shown == null) return const SizedBox.shrink();
              return Padding(
                padding: const EdgeInsets.fromLTRB(12, 4, 12, 0),
                child: Text(shown, key: const Key('everyone-route'), style: style),
              );
            },
          ),
          Padding(
            key: const Key('everyone-bar'),
            padding: EdgeInsets.fromLTRB(12, 8, 12, 8 + MediaQuery.viewInsetsOf(context).bottom),
            child: _bar(context, w, g),
          ),
        ] else
          SizedBox(height: MediaQuery.paddingOf(context).bottom),
      ]),
    );
  }

  /// Over the input: where the line goes. Null when it is plain (named, or nothing typed).
  String? _routeLine(ChatL10n w, String typed, Everyone g) {
    if (typed.trim().isEmpty) return null;
    final r = routeOf(typed, g);
    if (r.unknown != null) return w.everyoneUnknownName(r.unknown!);
    final h = r.host;
    if (h == null) return w.everyoneNoLead;
    if (r.answers case final a?) return w.everyoneAnswering(h.name, a.msg);
    if (!r.named) return w.everyoneTakesIt(h.name);
    return null;
  }

  Widget _bar(BuildContext context, ChatL10n w, Everyone g) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    return ValueListenableBuilder<TextEditingValue>(
      valueListenable: _input,
      builder: (context, v, _) {
        final r = routeOf(v.text, g);
        final can = _saying == null && (r.sayCmd != null || (r.answers != null && widget.answer != null && r.text.isNotEmpty));
        return Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
          if (widget.hold case final hold?) ...[hold(context, (text) => _say(text, held: true)), const SizedBox(width: 8)],
          Expanded(
            child: TextField(
              key: const Key('everyone-input'),
              controller: _input,
              minLines: 1,
              maxLines: 5,
              style: style.copyWith(color: t.text),
              decoration: InputDecoration(hintText: w.chatInputHint, hintMaxLines: 1),
              onChanged: (_) => userInput(),
            ),
          ),
          const SizedBox(width: 8),
          // 「说」 only: one line to one Host, never behind its turn; no 「停」 here (spec §7.3).
          Semantics(
            button: true,
            enabled: can,
            child: InkWell(
              key: const Key('everyone-say'),
              onTap: can ? () => _say(_input.text) : null,
              borderRadius: BorderRadius.circular(t.r),
              child: Container(
                constraints: const BoxConstraints(minWidth: chatTap, minHeight: chatTap),
                alignment: Alignment.center,
                padding: const EdgeInsets.symmetric(horizontal: 12),
                decoration: can
                    ? BoxDecoration(color: t.on, borderRadius: BorderRadius.circular(t.r))
                    : BoxDecoration(border: Border.fromBorderSide(t.side(t.line)), borderRadius: BorderRadius.circular(t.r)),
                child: Text(w.chatSay, style: style.copyWith(color: can ? t.bg : t.muted, fontWeight: FontWeight.w600)),
              ),
            ),
          ),
        ]);
      },
    );
  }

  Widget _top(BuildContext context, ChatL10n w, Everyone? g) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    final pair = widget.pair;
    String nameOf(String d) => g?.host(d)?.name ?? d;
    return Container(
      padding: const EdgeInsets.fromLTRB(4, 4, 4, 8),
      decoration: BoxDecoration(border: Border(bottom: t.side(t.line))),
      child: Row(children: [
        if (widget.onClose != null)
          IconButton(key: const Key('everyone-close'), onPressed: widget.onClose, icon: Icon(Icons.arrow_back, color: t.text))
        else
          const SizedBox(width: 12),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
            Text(w.everyoneTitle,
                key: const Key('everyone-title'), style: style.copyWith(color: t.text, fontWeight: FontWeight.w600)),
            Text(pair != null ? w.everyonePair(nameOf(pair.$1), nameOf(pair.$2)) : w.everyoneOnDuty(g?.hosts.length ?? 0),
                key: const Key('everyone-subtitle'), maxLines: 1, overflow: TextOverflow.ellipsis, style: style.copyWith(color: t.muted)),
          ]),
        ),
      ]),
    );
  }

  Widget _banner(BuildContext context, String text, {required Key key}) {
    final t = RappTokens.of(context);
    return Container(
      key: key,
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      decoration: BoxDecoration(color: chatTint(t, t.muted, .12), border: t.eink ? Border(bottom: t.side(t.line)) : null),
      child: Text(text, style: Theme.of(context).textTheme.bodyMedium!.copyWith(color: t.text)),
    );
  }

  Widget _list(BuildContext context, ChatL10n w, Everyone? g) {
    final t = RappTokens.of(context);
    if (g == null) return const SizedBox.shrink();
    final items = <Widget>[
      for (final l in g.lines) _line(context, w, g, l),
      for (final s in _sends)
        _said(context, w, w.everyoneSaidTo(w.rtYou, s.name), s.send.at, s.send.text,
            [if (s.unnamed) w.everyoneTakesIt(s.name), chatSendWord(w, s.send, device: g.host(s.device)?.deviceName ?? s.name)].join(' · ')),
      if (_saying case final s?) _said(context, w, w.rtYou, null, s, null),
    ];
    if (items.isEmpty) {
      return Center(
          child: Text(w.chatNoHistory, key: const Key('everyone-empty'), style: Theme.of(context).textTheme.bodyMedium!.copyWith(color: t.muted)));
    }
    return ListView(
        key: const Key('everyone-list'), controller: _scroll, padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8), children: items);
  }

  /// A small line over what was said: who, to whom, when; a tap on a Host's name puts it in the input.
  Widget _head(BuildContext context, List<Widget> parts, int? at, {String? name, Key? key}) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodySmall!.copyWith(color: t.muted);
    final row = Wrap(spacing: 6, crossAxisAlignment: WrapCrossAlignment.center, children: [
      ...parts,
      if (at != null) Text(everyoneTime(at), style: style),
    ]);
    return Padding(
      key: key,
      padding: const EdgeInsets.only(top: 10, bottom: 2),
      child: name == null || _g?.pair != null ? row : InkWell(onTap: () => _name(name), child: row),
    );
  }

  Widget _who(BuildContext context, String text) =>
      Text(text, style: Theme.of(context).textTheme.bodySmall!.copyWith(color: RappTokens.of(context).text, fontWeight: FontWeight.w600));

  Widget _tag(BuildContext context, String text, {Key? key}) {
    final t = RappTokens.of(context);
    return Container(
      key: key,
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
      decoration: BoxDecoration(border: Border.fromBorderSide(t.side(t.muted)), borderRadius: BorderRadius.circular(t.r)),
      child: Text(text, style: Theme.of(context).textTheme.bodySmall!.copyWith(color: t.muted)),
    );
  }

  Widget _line(BuildContext context, ChatL10n w, Everyone g, EveryoneLine l) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    switch (l) {
      case EveryoneNote():
        return Column(key: Key('everyone-note-${l.id}'), crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          _head(context, [_tag(context, w.everyoneNote, key: Key('everyone-note-tag-${l.id}')), _who(context, l.name)], l.at),
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            decoration: BoxDecoration(
                border: Border(left: BorderSide(color: t.muted, width: 2)), color: chatTint(t, t.muted, .08)),
            child: Text(l.text, style: style.copyWith(color: t.text)),
          ),
        ]);
      case EveryoneTurn():
        final said = l.text ?? (l.byOwner ? w.chatTypedInTerm : '');
        final Widget asked;
        if (l.byOwner) {
          asked = _said(context, w, w.everyoneSaidTo(w.rtYou, l.name), l.at, said, l.read || _readAt.contains('${l.device}/${l.at}') ? w.chatRead : null,
              key: Key('everyone-said-${l.device}-${l.at}'));
        } else {
          final from = switch (l.who) {
            EveryoneWho.host || EveryoneWho.term => w.everyoneSaidTo(l.fromName ?? '?', l.name),
            EveryoneWho.own => '${l.name} ${w.chatFromOwn}',
            _ => '${l.name} ${w.chatFromAuto}',
          };
          asked = Column(key: Key('everyone-said-${l.device}-${l.at}'), crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            _head(context, [_who(context, from)], l.at),
            Text(said, style: style.copyWith(color: t.muted)),
          ]);
        }
        return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          asked,
          if (l.answer case final a?) _answer(context, w, l, a),
        ]);
    }
  }

  /// A line said by the owner: on the right, who it went to over it, what came of it under it.
  Widget _said(BuildContext context, ChatL10n w, String head, int? at, String text, String? outcome, {Key? key}) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    return Padding(
      key: key,
      padding: const EdgeInsets.only(left: 48),
      child: Column(crossAxisAlignment: CrossAxisAlignment.end, children: [
        _head(context, [Text(head, style: Theme.of(context).textTheme.bodySmall!.copyWith(color: t.muted))], at),
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
          decoration: BoxDecoration(
              color: chatTint(t, t.on, .14), border: t.eink ? Border.fromBorderSide(t.side(t.line)) : null, borderRadius: BorderRadius.circular(t.r)),
          child: Text(text, style: style.copyWith(color: t.text)),
        ),
        if (outcome != null && outcome.isNotEmpty)
          Padding(
              padding: const EdgeInsets.only(top: 2),
              child: Text(outcome, style: Theme.of(context).textTheme.bodySmall!.copyWith(color: t.muted))),
      ]),
    );
  }

  Widget _answer(BuildContext context, ChatL10n w, EveryoneTurn l, String a) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    final id = '${l.device}-${l.at}';
    final all = a.split('\n');
    final open = _open.contains(id);
    final long = all.length > chatAnswerLines;
    final shown = long && !open ? all.take(chatAnswerLines).join('\n') : a;
    return Padding(
      padding: const EdgeInsets.only(right: 24),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        _head(context, [
          _who(context, l.name),
          if (l.inCharge) _tag(context, w.everyoneInCharge, key: Key('everyone-in-charge-$id')),
        ], l.answerAt, name: l.name),
        Text(shown, key: Key('everyone-answer-$id'), style: style.copyWith(color: t.text)),
        if (long)
          TextButton(
            key: Key('everyone-show-all-$id'),
            onPressed: () => setState(() => open ? _open.remove(id) : _open.add(id)),
            child: Text(open ? w.chatShowLess : w.chatShowAll),
          ),
      ]),
    );
  }
}
