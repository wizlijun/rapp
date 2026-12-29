/// The phone's 「聊天」 (round-table spec §7.1): one row per Host, those that wait for the owner first and tinted, the others
/// as they sit (drag a row to change that); a row opens its chat (§7.2), whose 「进终端」 goes to the session as it is.
library;

import 'dart:async';

import 'package:flutter/material.dart';

import '../chat/chat_avatar.dart';
import '../chat/chat_honor_menu.dart';
import '../chat/chat_role_tags.dart';
import '../chat/chat_model.dart';
import '../chat/chat_page.dart';
import '../chat/chat_pinned_ask.dart' show chatTint;
import '../chat/chat_reach.dart';
import '../chat/chat_source.dart';
import '../chat/chat_words.dart';
import '../chat/everyone_page.dart';
import '../chat/metric_bar.dart';
import '../chat/metric_source.dart';
import '../char_table/entry.dart' show CharTableEntryBuilder, CharTableListRow;
import '../l10n/words.dart';
import '../ui/main_state.dart';
import '../ui/tokens.dart';
import 'card_kit.dart';
import 'home_model.dart';
import 'home_screen.dart' show phoneHomeModel;
import 'phone_nav.dart';
import 'phone_voice.dart';
import 'reply_card.dart';
import 'reply_model.dart';
import 'widgets.dart';

/// The device asked for everyone's chats: one whose terminal list shows a Host on duty, else any that answers.
String? chatViaOf(MainState state) {
  final lists = state.hub?.termLists ?? const {};
  for (final e in lists.entries) {
    if (e.value.terms.any((r) => r.hostAgent)) return e.key;
  }
  return lists.keys.firstOrNull;
}

/// The phone's chats: by the hub.
/// Each Host's state as this phone reaches its device (rt-reach).
ChatSource phoneChatSource(MainState state) => hubChatSourceOf(state, () => chatViaOf(state));

/// The phone's bars (spec §7.1, §10): `rapp metric ls` of the same device, by the hub; an older one gives none (还没接入).
MetricSource phoneMetricSource(MainState state) => HubMetricSource(state.hub!, via: () => chatViaOf(state));

/// The seats after [moved] was put before [before] (null: last), as the list shows them: the order of the others does
/// not change, whatever their state.
List<String> chatSeatsAfterMove(List<ChatHost> hosts, String moved, String? before) {
  final seated = [...hosts]..sort((a, b) => (a.seat ?? 1 << 30).compareTo(b.seat ?? 1 << 30));
  final out = [for (final h in seated) if (h.device != moved) h.device];
  final at = before == null ? -1 : out.indexOf(before);
  out.insert(at < 0 ? out.length : at, moved);
  return out;
}

class ChatListPage extends StatefulWidget {
  const ChatListPage(
      {super.key, required this.state, required this.nav, this.source, this.everyone, this.metrics, this.refresh = const Duration(seconds: 5)});
  final MainState state;
  final PhoneNav nav;

  /// The bars (`metric_ls` through the hub, spec §7.1, §10): two short ones on each row, the owner's two in the title
  /// bar. Null, or an ask that fails: empty places, 「还没接入」, never an old number shown as new.
  final Future<MetricBoard> Function()? metrics;

  /// Null: by the hub.
  final ChatSource? source;

  /// The group chat; null: as [source] asks for it.
  final EveryoneLoad? everyone;
  final Duration refresh;

  @override
  State<ChatListPage> createState() => _ChatListPageState();
}

class _ChatListPageState extends State<ChatListPage> {
  late final ChatSource _source = widget.source ?? phoneChatSource(widget.state);
  late final PhoneCardKit _kit = PhoneCardKit(widget.state, widget.nav);
  ChatBoard? _board;
  MetricBoard _metrics = const MetricBoard();
  String? _error;
  Timer? _timer;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
    _timer = Timer.periodic(widget.refresh, (_) => _load());
    // Words from the home page that did not go: the group chat at once, the words in its input.
    final d = widget.nav.everyoneDraft;
    if (d != null) {
      widget.nav.everyoneDraft = null;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _openEveryone(draft: d.text, why: d.why);
      });
    }
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  Future<void> _load() async {
    final m = widget.metrics;
    if (m != null) {
      unawaited(m().then((b) {
        if (mounted) setState(() => _metrics = b);
      }, onError: (_) {
        // Not this time: what was drawn stays (stale ones grey themselves by their own time).
      }));
    }
    try {
      final b = await _source.ls();
      if (mounted) {
        setState(() {
          _board = b;
          _error = null;
        });
      }
    } on ChatException catch (e) {
      if (mounted) setState(() => _error = e.code);
    } catch (e) {
      if (mounted) setState(() => _error = '$e');
    }
  }

  /// [to] is where it ends up, the others already moved up (`onReorderItem`).
  Future<void> _move(List<ChatHost> shown, int from, int to) async {
    if (from == to) return;
    final moved = shown[from];
    final rest = [...shown]..removeAt(from);
    final before = to < rest.length ? rest[to].device : null;
    final order = chatSeatsAfterMove(_board?.hosts ?? shown, moved.device, before);
    // Shown at once; the next list says what was kept.
    setState(() {
      final seat = {for (final (i, d) in order.indexed) d: i};
      _board = ChatBoard(
        hosts: [
          for (final h in _board?.hosts ?? shown)
            ChatHost.fromJson({..._json(h), 'seat': seat[h.device]})!,
        ],
        honor: _board?.honor,
        lead: _board?.lead,
        local: _board?.local ?? false,
      );
    });
    try {
      await _source.seat(order);
    } catch (_) {}
    unawaited(_load());
  }

  void _open(ChatHost h) {
    final nav = Navigator.of(context);
    unawaited(nav.push(MaterialPageRoute<void>(
      builder: (page) => Scaffold(
        resizeToAvoidBottomInset: false,
        body: SafeArea(
          child: ChatPage(
            source: _source,
            device: h.device,
            host: h,
            onClose: () => Navigator.of(page).pop(),
            askCard: (context, host) => _askCard(context, host),
            answer: (host, text) => _answer(page, host, text),
            hold: widget.state.voice == null ? null : (context, say) => _hold(context, h, say),
            onTerminal: () => _terminal(page, h),
            queueFirst: () => widget.state.prefs.chatQueueBusy,
            metrics: _metrics,
            drafts: widget.state.chatDrafts,
          ),
        ),
      ),
    )).then((_) => _load()));
  }

  /// The group chat (spec §7.3): what is typed while the named Host waits answers it, the way its own chat does.
  void _openEveryone({String? draft, String? why}) {
    final nav = Navigator.of(context);
    ChatHost? hostOf(String device) => _board?.hosts.where((h) => h.device == device).firstOrNull;
    unawaited(nav.push(MaterialPageRoute<void>(
      builder: (page) => Scaffold(
        resizeToAvoidBottomInset: false,
        body: SafeArea(
          child: EveryonePage(
            load: widget.everyone ?? everyoneOf(_source),
            say: (device, text) => _source.say(device, text),
            onClose: () => Navigator.of(page).pop(),
            answer: (device, text) async {
              final h = hostOf(device);
              return h != null && await _answer(page, h, text);
            },
            askCard: (context, device) {
              final h = hostOf(device);
              return h == null ? null : _askCard(context, h);
            },
            hold: widget.state.voice == null ? null : (context, say) => _holdEveryone(context, say),
            draft: draft,
            draftWhy: why,
            drafts: widget.state.chatDrafts,
          ),
        ),
      ),
    )).then((_) => _load()));
  }

  Widget _holdEveryone(BuildContext context, void Function(String text) say) => PhoneVoice(
        key: const ValueKey('chat-hold-everyone'),
        state: widget.state,
        key2: 'chat\neveryone',
        send: (text, _) {
          say(text);
          return null;
        },
        edit: say,
        builder: (context, hold) => phoneVoiceSquare(hold, context.chatWords.chatHold, context.chatWords.chatHold, around: context),
      );

  /// 「进终端」: the Host's session as it is, the reading view (spec §7.2). None there: false.
  bool _terminal(BuildContext page, ChatHost h) {
    final term = h.term;
    if (term == null) return false;
    final key = '${h.device}/$term';
    if (!widget.state.entries.any((e) => e.key == key)) return false;
    Navigator.of(page).pop();
    widget.nav.enter(key);
    return true;
  }

  /// What [device]'s Host is called on this list; null: it is not on it.
  String? _nameOf(String device) => _board?.hosts.where((h) => h.device == device).firstOrNull?.name;

  /// The home page's card of what [host] waits on; none: nothing to answer from here.
  HomeItem? _waitItem(BuildContext context, ChatHost host) => phoneHomeModel(widget.state, widget.nav, words: context.phoneWords)
      .items
      .where((i) => i.kind == HomeKind.waiting && i.termAt?.device == host.device && i.termAt?.term == host.term)
      .firstOrNull;

  /// Words typed while it waits: 「说一句」 of that card, the way its answers go (never 「说」, never taken for 「好」).
  Future<bool> _answer(BuildContext context, ChatHost host, String text) async {
    final item = _waitItem(context, host), term = host.term;
    if (item == null || term == null) return false;
    return widget.nav.replies.say(item.id, ReplyTarget(host.device, term), text);
  }

  /// The phone card's buttons for what the Host waits on: the same card as on the home page.
  Widget _askCard(BuildContext context, ChatHost host) {
    final item = _waitItem(context, host);
    if (item == null) return const SizedBox.shrink();
    final reply = _kit.cardReply(item);
    if (reply.kind == ReplyKind.none) return const SizedBox.shrink();
    final cw = context.chatWords;
    return ReplyActions(
      item: item,
      reply: reply,
      replies: widget.nav.replies,
      words: (no: cw.chatAskNo, yes: cw.chatAskYes),
      voice: _kit.canVoice(item, reply)
          ? (label, use) => _kit.voiceFor(item, reply, label, use, editIn: (_, _) {}, mounted: () => mounted)
          : null,
    );
  }

  /// Hold to talk: the words are said (说); 「编辑」 puts them in the input — here, said as they are.
  Widget _hold(BuildContext context, ChatHost h, void Function(String text) say) => PhoneVoice(
        key: ValueKey('chat-hold-${h.device}'),
        state: widget.state,
        key2: 'chat\n${h.device}',
        send: (text, _) {
          say(text);
          return null;
        },
        edit: say,
        builder: (context, hold) => phoneVoiceSquare(hold, context.chatWords.chatHold, context.chatWords.chatHold, around: context),
      );

  /// The row a long press began on, while it is held (the list's drag); each row's place, for the menu.
  int? _pressed;
  final _rowKeys = <String, GlobalKey>{};

  /// The long press is let go at [to] (the list's insert index): where it began (or just under it, the list's way of
  /// saying the same place) is no drag, so the seat's menu opens on that row.
  void _letGo(List<ChatHost> shown, int to) {
    final from = _pressed;
    _pressed = null;
    if (from == null || (to != from && to != from + 1) || from >= shown.length) return;
    final h = shown[from];
    final box = _rowKeys[h.device]?.currentContext?.findRenderObject() as RenderBox?;
    if (box == null || !mounted) return;
    final at = box.localToGlobal(box.size.center(Offset.zero));
    unawaited(chatSeatMenu(context, host: h, source: _source, at: chatMenuAt(context, at), tell: widget.state.say, done: _load));
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final style = Theme.of(context).textTheme.bodyMedium!;
    final board = _board;
    final shown = chatOrder(board?.hosts ?? const []);
    final notes = widget.nav.assistant.notes.length;
    final Widget body;
    if (board == null && _error == null) {
      body = const SizedBox.shrink();
    } else if (shown.isEmpty) {
      body = Padding(
        padding: const EdgeInsets.all(16),
        child: Text(_error != null ? w.chatListFailed(chatWhyWord(w, _error!, device: chatViaOf(widget.state) ?? '')) : w.chatNoHosts,
            key: const Key('chat-list-empty'), style: style.copyWith(color: t.muted)),
      );
    } else {
      body = ReorderableListView(
        key: const Key('chat-hosts'),
        buildDefaultDragHandles: false,
        onReorderItem: (from, to) => _move(shown, from, to),
        // A long press is a drag to sort (spec §12); one let go where it began is the seat's menu (设为上位, rt-desk).
        onReorderStart: (i) => _pressed = i,
        onReorderEnd: (to) => _letGo(shown, to),
        children: [
          for (final (i, h) in shown.indexed)
            ReorderableDelayedDragStartListener(
              key: ValueKey('chat-row-${h.device}'),
              index: i,
              child: KeyedSubtree(
                key: _rowKeys.putIfAbsent(h.device, GlobalKey.new),
                child: ChatListRow(host: h, onTap: () => _open(h), metrics: _metrics, nameOf: _nameOf),
              ),
            ),
        ],
      );
    }
    return PhonePage(
      title: w.chatTitle,
      onBack: widget.nav.home,
      // The owner's two, short, with their abbreviations (spec §7.1: the owner has no avatar on the phone).
      trailing: Padding(
        padding: const EdgeInsets.only(right: 16),
        child: MetricBars(key: const Key('chat-owner-metrics'), board: _metrics, who: 'me', width: 72, compact: true),
      ),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        // 「圆桌骑士」 above everything once there is one (char-table Task 16); then the group chat (spec §7.3).
        CharTableEntryBuilder(builder: (c, open) => open == null ? const SizedBox.shrink() : CharTableListRow(onTap: () => open(c))),
        if (shown.isNotEmpty)
          EveryoneRow(onDuty: shown.where((h) => h.status != ChatStatus.offline).length, onTap: _openEveryone),
        Expanded(child: body),
        if (notes > 0)
          InkWell(
            key: const Key('chat-earlier-notes'),
            onTap: () => widget.nav.open(PhoneView.assistant, from: PhoneView.chat),
            child: Container(
              constraints: const BoxConstraints(minHeight: phoneTap),
              alignment: Alignment.centerLeft,
              padding: const EdgeInsets.symmetric(horizontal: 16),
              child: Text(w.chatEarlierNotes(notes), style: style.copyWith(color: t.muted)),
            ),
          ),
      ]),
    );
  }
}

Map<String, Object?> _json(ChatHost h) => {
      'device': h.device,
      'device_name': h.deviceName,
      'name': h.name,
      'status': switch (h.status) {
        ChatStatus.needsYou => 'needs_you',
        ChatStatus.news => 'news',
        ChatStatus.working => 'working',
        ChatStatus.idle => 'idle',
        ChatStatus.offline => 'offline',
      },
      'seat': h.seat,
      'local': h.local,
      'honor': h.honor,
      'lead': h.lead,
      'roles': [for (final r in h.roles) {'role': r.role, 'project': r.project}],
      'term': h.term,
      'app': h.app,
      'since': h.since,
      'ask': h.ask == null ? null : {'msg': h.ask!.msg, 'kind': h.ask!.kind, 'seq': h.ask!.seq},
      'last': h.last == null ? null : {'at': h.last!.at, 'text': h.last!.text, 'who': h.last!.fromHost ? 'host' : null},
      'unseen': h.unseen,
      'from_host': h.fromHost,
      'stale_at': h.staleAt,
      'error': h.error,
      'old_device': h.oldDevice,
      'seen_at': h.seenAt,
    };

/// One Host's row: its avatar with the state's mark, its name and device, the latest line; tinted while it waits for the
/// owner (the design language's 等你 row).
class ChatListRow extends StatelessWidget {
  const ChatListRow({super.key, required this.host, required this.onTap, this.metrics = const MetricBoard(), this.nameOf});
  final ChatHost host;
  final VoidCallback onTap;

  /// Its two bars under the avatar: short, no abbreviation (spec §7.1).
  final MetricBoard metrics;

  /// Another Host's name by its device: where a line sent to this one came from.
  final String? Function(String device)? nameOf;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final style = Theme.of(context).textTheme.bodyMedium!;
    final h = host;
    final waits = h.status == ChatStatus.needsYou;
    final offline = h.status == ChatStatus.offline;
    // Offline: says so first (sketch 09), the last line seen after it; not reached from this phone: that, not 「离线」 (rt-reach).
    final line = waits
        ? h.ask?.msg
        : (offline ? [h.notReached ? w.chatNotReached : w.chatStatusOffline, ?h.last?.text].join(' · ') : h.last?.text);
    // 有话说: its line in the body colour (spec §5.3), as on the round table.
    // The latest line is one another Host sent it (an older service: a newer one gives the Host's latest answer to the
    // owner only, 东家 12-25): say from whom (sketch 09, spec §5.7: no faint line on the phone).
    final from = waits || offline ? null : chatListFrom(h, nameOf: nameOf);
    final lineInk = h.status == ChatStatus.news ? t.text : t.muted;
    final tint = waits ? chatTint(t, t.attention, .12) : null;
    return Material(
      type: tint != null ? MaterialType.canvas : MaterialType.transparency,
      color: tint,
      shape: waits ? Border(left: BorderSide(color: t.attention, width: 4)) : null,
      child: InkWell(
        key: Key('chat-open-${h.device}'),
        onTap: onTap,
        child: Container(
          constraints: const BoxConstraints(minHeight: 64),
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
          child: Row(children: [
            // The Host's own picture, or its maze, in the ring and with the mark of its state (spec §5.3), as on the round table.
            Column(mainAxisSize: MainAxisSize.min, children: [
              ChatAvatar(key: Key('chat-mark-${h.device}'), host: h, size: 40),
              const SizedBox(height: 5),
              MetricBars(key: Key('chat-metrics-${h.device}'), board: metrics, who: h.device, width: 40, compact: true, abbr: false),
            ]),
            const SizedBox(width: 12),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                // Its roles as tags after its name (PM · rApp, 畅想家).
                // Not reached from this phone: its name greyed too, the whole row reads as out of reach (rt-reach).
                ChatNameLine(host: h, text: '${h.name} · ${h.deviceName}', style: style.copyWith(color: h.notReached ? t.muted : t.text)),
                // Has news: the line in the text's colour, as on the round table (spec §5.3); the others secondary.
                if (line != null && line.isNotEmpty)
                  Text.rich(
                    TextSpan(children: [
                      if (from != null) TextSpan(text: '${w.chatListFrom(from)} ', style: TextStyle(color: t.muted)),
                      TextSpan(text: line),
                    ]),
                    key: Key('chat-line-${h.device}'),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: style.copyWith(color: lineInk),
                  )
                else
                  Text(chatStatusWord(w, h.status), maxLines: 1, style: style.copyWith(color: t.muted)),
              ]),
            ),
            // Answers not seen yet: small and secondary at the end, never news (东家 12-25: only what waits for the owner is).
            if (h.unseen > 0) ...[
              const SizedBox(width: 8),
              Semantics(
                label: w.chatUnseen(h.unseen),
                excludeSemantics: true,
                child: Text('${h.unseen}',
                    key: Key('chat-unseen-${h.device}'), style: style.copyWith(color: t.muted, fontSize: t.textSize * .8)),
              ),
            ],
          ]),
        ),
      ),
    );
  }
}
