// The round table (round-table spec §5, §13; plan Task 16): the canvas page (template roundtable) and what lies over it.
// A tap on a seat brings that Host's chat in from the right (from the left for a seat on the right), with the Hosts it
// covers in a row on top; the summary goes through 下一件; holding an avatar talks to it; the Host waiting longest has its
// question out on a card. A narrow window gets a plain list instead (spec §17). On Windows and Linux the canvas is a native
// window over Flutter, so what would lie over it goes beside it.
import 'dart:async';
import 'dart:convert';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../canvas/canvas_link.dart' show CanvasRect;
import '../canvas/canvas_pane.dart';
import '../chat/chat_honor_menu.dart';
import 'rt_spots.dart';
import '../chat/chat_words.dart' show chatWhyWord;
import '../chat/chat_drafts.dart';
import '../chat/chat_model.dart';
import '../chat/chat_reach.dart';
import '../chat/chat_source.dart';
import '../chat/everyone_page.dart';
import '../chat/metric_source.dart' show HubMetricSource;
import '../hub_client.dart' show TermRow;
import '../l10n/chat/chat_l10n.dart';
import '../l10n/words.dart';
import '../phone/home_model.dart';
import '../phone/phone_voice.dart' show PhoneVoice, phoneVoiceSquare;
import '../phone/replies.dart';
import '../phone/reply_card.dart';
import '../phone/reply_model.dart';
import '../platform_caps.dart';
import '../ui/lamp.dart';
import '../ui/popup_motion.dart';
import '../ui/main_state.dart';
import '../ui/tokens.dart';
import 'roundtable_controller.dart';
import 'roundtable_next.dart';
import 'rt_feed.dart';
import 'roundtable_overlay.dart';
import 'roundtable_scene.dart';
import 'rt_avatars.dart';
import 'rt_chat_slot.dart';
import 'rt_line.dart';
import 'rt_line_card.dart';

/// Under this width the table is a list (the phone's way, spec §17).
const rtNarrowWidth = 700.0;

/// The chat over the table: half the window, at least this wide.
const rtChatMinWidth = 380.0;

/// The card of a question, as wide as in sketch 04 (narrower in a narrow window).
const rtCardWidth = 300.0;

/// How long 撤销 is offered after 排整齐.
const rtUndoFor = Duration(seconds: 8);

/// Opens the round table over the window (「圆桌 ›」, the first row of 需要你's list).
Future<void> openRoundtable(BuildContext context, MainState state) =>
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => RoundtablePage(state: state)));

/// The table with what it needs from the app: its data by this computer's service, else by the hub (a tablet). In the
/// app's own theme, whatever it is (rt-theme, 12-25); its canvas takes that theme's look, never 画布's 浅色/深色.
class RoundtablePage extends StatefulWidget {
  const RoundtablePage({super.key, required this.state});
  final MainState state;

  @override
  State<RoundtablePage> createState() => _RoundtablePageState();
}

class _RoundtablePageState extends State<RoundtablePage> {
  MainState get _s => widget.state;
  ChatSource? _source;
  RoundtableController? _c;
  late final PhoneReplies _replies = PhoneReplies(_s);
  RtVoiceInput? _voice;
  Map<String, String>? _theme;

  /// The Hosts' avatars for the canvas (rt_avatars.dart); made with the first theme.
  RtAvatars? _avatars;

  /// The bubbles on the desk (rt_feed.dart), asked with each round; [_still]: 减少动画 (and Paper), no sliding.
  RtFeed? _feed;
  bool _still = false;

  @override
  void initState() {
    super.initState();
    final mon = _s.monitor;
    final hub = _s.hub;
    RtMetrics metrics = noMetrics;
    if (caps.hasService && mon != null) {
      _source = ServiceChatSource(mon.ownConnection);
      metrics = serviceMetrics(mon.ownConnection);
    } else if (hub != null) {
      _source = hubChatSourceOf(_s, _via);
      // A tablet: the bars by the hub, from the device it asks for the chats, as the phone's list has them (rt-now).
      metrics = HubMetricSource(hub, via: _via).ls;
    }
    final source = _source;
    if (source == null) return;
    final load = rtFeedLoad(source);
    final feed = _feed = load == null ? null : RtFeed(load: load, still: () => _still);
    final c = _c = RoundtableController(
      source: source,
      metrics: metrics,
      link: _s.canvasLink,
      pane: newCanvasPane(),
      me: mon?.status?.id ?? '',
      theme: () => _theme ?? const {},
      touch: defaultTargetPlatform == TargetPlatform.iOS || defaultTargetPlatform == TargetPlatform.android,
      callOf: (d) => _s.hostProfiles.profileOf(d)?.call,
      honorRight: () => _s.prefs.rtHonorRight,
      spotsOf: () => _s.rtSpots.spots,
      projectName: _s.projectNameOf,
      avatarOf: (d, name) => _avatars?.of(d, name),
      ownerFace: () => rtOwnerPicture(_s.ownerFace),
      onRound: feed == null ? null : () => unawaited(feed.fetch()),
      decorate: feed == null ? null : (scene, w) => rtWithFeed(scene, feed.shown, w: w, still: _still),
    );
    feed?.addListener(c.refresh);
    c.addListener(_askProfiles);
    _s.hostProfiles.addListener(c.refresh);
    _s.ownerFace.addListener(c.refresh);
    unawaited(c.open());
  }

  /// The device asked for the list on a tablet: the first that is up.
  String? _via() {
    for (final h in _s.hub?.hosts ?? const []) {
      if (_s.deviceOnline(h.id)) return h.id;
    }
    return null;
  }

  /// The calls of the Hosts that may name the owner's seat (spec §5.2), asked at most every 10 minutes each.
  void _askProfiles() {
    for (final h in _c?.board?.hosts ?? const <ChatHost>[]) {
      if (h.seat != null && h.seat! < 2 || h.honor) _s.hostProfiles.touch(h.device);
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final still = MediaQuery.maybeDisableAnimationsOf(context) ?? false;
    if (still != _still) {
      _still = still;
      _c?.refresh();
    }
    // The app theme's own look ([CanvasLook.rapp]), whatever 画布 is set to (prefs.canvasLook): that is the project canvas's.
    final tokens = RappTokens.of(context);
    final t = canvasTheme(tokens);
    final was = _theme;
    _theme = t;
    // The Hosts' avatars, drawn in the app's theme (the mazes again when it changes).
    final sig = jsonEncode(t);
    final a = _avatars;
    if (a != null) {
      a.theme(tokens, sig);
    } else if (_c != null) {
      _avatars = RtAvatars(profiles: _s.hostProfiles, tokens: tokens, themeSig: sig)..addListener(_c!.refresh);
    }
    if (was != null && !mapEquals(was, t)) unawaited(_c?.themeChanged());
  }

  @override
  void dispose() {
    final c = _c;
    _avatars?.dispose();
    if (c != null) {
      _feed?.removeListener(c.refresh);
      _s.hostProfiles.removeListener(c.refresh);
      _s.ownerFace.removeListener(c.refresh);
      c.removeListener(_askProfiles);
      c.dispose();
      unawaited(c.pane.close());
    }
    _feed?.dispose();
    _replies.dispose();
    super.dispose();
  }

  /// The row of [h]'s terminal as this app's hub lists it, while it waits.
  TermRow? _row(ChatHost h) {
    final term = h.term;
    if (term == null) return null;
    final row = _s.hub?.termLists[h.device]?.terms.where((r) => r.id == term).firstOrNull;
    return row?.ps?.state == 'blocked' ? row : null;
  }

  CardReply _reply(ChatHost h, TermRow row) => replyOfRow(ReplyTarget(h.device, h.term!), row,
      deviceReply: deviceCanReply(_s.probes, h.device) || h.device == _s.monitor?.status?.id);

  HomeItem _item(ChatHost h, CardReply r) => HomeItem(
        kind: HomeKind.waiting,
        id: 'term\n${h.device}\n${h.term}',
        lamp: Lamp.waiting,
        what: '',
        program: h.app ?? '',
        device: h.deviceName,
        line: h.ask?.msg ?? '',
        since: h.since ?? 0,
        button: HomeButton.goLook,
        seq: r.seq,
      );

  /// The phone card's buttons for what [h] asks (reply_card.dart), the way they answer there; null when this device cannot
  /// answer it without its terminal.
  Widget? _actions(BuildContext context, ChatHost h) {
    final row = _row(h);
    if (row == null) return null;
    final r = _reply(h, row);
    if (r.kind == ReplyKind.none) return null;
    final w = context.chatWords;
    return ReplyActions(item: _item(h, r), reply: r, replies: _replies, words: (no: w.chatAskNo, yes: w.chatAskYes));
  }

  /// Words said to a Host that waits: only where the card takes words (a plan's 「要改」) do they go as its answer.
  Future<bool> _answer(ChatHost h, ChatAsk ask, String text) async {
    final row = _row(h);
    if (row == null) return false;
    final r = _reply(h, row);
    final seq = ask.seq ?? r.seq;
    final keys = r.planRevise;
    if (r.kind != ReplyKind.review || keys == null || seq == null || r.target == null) return false;
    return _replies.revise(_item(h, r).id, r.target!, seq, keys, text);
  }

  bool _terminal(ChatHost h) {
    final term = h.term;
    if (term == null) return false;
    Navigator.of(context).maybePop();
    unawaited(_s.openOrSwitch(h.device, term, h.name, tagCurrentProject: false));
    return true;
  }

  @override
  Widget build(BuildContext context) {
    final c = _c, source = _source;
    void back() => Navigator.of(context).maybePop();
    if (c == null || source == null) {
      return Material(
        color: RappTokens.of(context).bg,
        child: SafeArea(
          child: Column(children: [
            RtBar(onBack: back),
            Expanded(child: Center(child: Text(context.chatWords.rtNoSource, key: const Key('rt-no-source')))),
          ]),
        ),
      );
    }
    return RoundtableView(
      controller: c,
      source: source,
      voice: () {
        final v = _s.voice;
        if (v == null) return null;
        return _voice ??= RtVoiceInput(v);
      },
      answer: _answer,
      actions: _actions,
      tell: _s.say,
      sayLog: _s.rtSayLog,
      onTerminal: _terminal,
      onBack: back,
      queueFirst: () => _s.prefs.chatQueueBusy,
      honorRight: () => _s.prefs.rtHonorRight,
      setHonorRight: _s.setRtHonorRight,
      spots: _s.rtSpots,
      drafts: _s.chatDrafts,
      chatPage: rtChatPageKeeping(_s.chatDrafts),
      // Hold to talk on a Host's chat page (spec §6, sketch 06): as the phone's chat has it; the words are said, or answer
      // what it waits on (the chat page decides). None without a recogniser.
      hold: _s.voice == null
          ? null
          : (context, device, say) => PhoneVoice(
                key: ValueKey('rt-hold-$device'),
                state: _s,
                key2: 'rt\n$device',
                send: (text, _) {
                  say(text);
                  return null;
                },
                edit: say,
                builder: (context, hold) =>
                    phoneVoiceSquare(hold, context.chatWords.chatHold, context.chatWords.chatHold, around: context),
              ),
    );
  }
}

/// The round table's own bar: back, its name, and a line on how it stands.
class RtBar extends StatelessWidget {
  const RtBar({super.key, this.onBack, this.line, this.trailing});
  final VoidCallback? onBack;
  final String? line;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    return Container(
      height: 48,
      padding: const EdgeInsets.symmetric(horizontal: 4),
      decoration: BoxDecoration(border: Border(bottom: t.side(t.line))),
      child: Row(children: [
        if (onBack != null)
          IconButton(
            key: const Key('rt-back'),
            tooltip: context.commonWords.back,
            icon: Icon(Icons.chevron_left, color: t.text),
            onPressed: onBack,
          ),
        const SizedBox(width: 4),
        // The page's name large, the line after it small (sketch 03).
        Text(context.chatWords.rtTitle,
            key: const Key('rt-title'), style: style.copyWith(color: t.text, fontSize: (style.fontSize ?? t.textSize) * 1.4, height: 1.2)),
        if (line != null) ...[
          const SizedBox(width: 12),
          Expanded(
            child: Text(line!, key: const Key('rt-line'), maxLines: 1, overflow: TextOverflow.ellipsis, style: style.copyWith(color: t.muted)),
          ),
        ] else
          const Spacer(),
        ?trailing,
      ]),
    );
  }
}

/// The table and what lies over it, given its controller and what to do with the person's words.
class RoundtableView extends StatefulWidget {
  const RoundtableView({
    super.key,
    required this.controller,
    required this.source,
    required this.voice,
    required this.answer,
    required this.actions,
    required this.tell,
    this.onTerminal,
    this.onBack,
    this.chatPage = rtChatPage,
    this.queueFirst,
    this.everyone,
    this.hold,
    this.honorRight,
    this.setHonorRight,
    this.spots,
    this.sayLog,
    this.drafts,
  });

  /// Where the group chat's input waits while the app lives (phone-offline spec); null: with the page. A Host's chat
  /// has it by [chatPage] ([rtChatPageKeeping]).
  final ChatDrafts? drafts;

  /// Where each line said by a hold is noted by its number (rt-voice-lost); null: nowhere.
  final RtSayLog? sayLog;

  /// Where the owner put seats by hand (自由拖放, rt-desk); null: seats are not kept where they are dragged.
  final RtSpotStore? spots;

  /// 上位在 (spec §5.1, 全局设置): whether the seat of honour is on the owner's right, and how the bar's menu sets it;
  /// null: no such menu.
  final bool Function()? honorRight;
  final void Function(bool right)? setHonorRight;

  /// Hold to talk on a Host's chat page, given its device and what to do with the words; null: none.
  final Widget Function(BuildContext context, String device, void Function(String text) say)? hold;

  /// 全局设置 「干活时发的话」 (spec §12): true, a hold on a working Host's avatar and 「说」 on its chat go behind its turn.
  final bool Function()? queueFirst;

  final RoundtableController controller;
  final ChatSource source;
  final RtVoice? Function() voice;
  final Future<bool> Function(ChatHost host, ChatAsk ask, String text) answer;

  /// The buttons that answer what a Host asks; null: none here.
  final Widget? Function(BuildContext context, ChatHost host) actions;
  final void Function(String words) tell;

  /// Into the Host's terminal; false: there is none.
  final bool Function(ChatHost host)? onTerminal;
  final VoidCallback? onBack;
  final RtChatPageBuilder chatPage;

  /// The group chat (S6); null: as [source] asks for it.
  final EveryoneLoad? everyone;

  @override
  State<RoundtableView> createState() => _RoundtableViewState();
}

class _RoundtableViewState extends State<RoundtableView> {
  RoundtableController get _c => widget.controller;
  late final RtTalk _talk = RtTalk(
    voice: widget.voice,
    // 全局设置 「干活时发的话」 (spec §12) for a working Host's avatar; the owner's seat (大群) only says.
    say: (d, text, {required everyone, trace}) => widget.source.say(d, text,
        queue: !everyone && (widget.queueFirst?.call() ?? false) && _c.hostOf(d)?.status == ChatStatus.working, trace: trace),
    answer: widget.answer,
    openChat: (d, draft, why) => _openChat(d, draft: draft, why: why),
    // A hold on the owner's seat talked in the group chat: what did not go waits in its input.
    openGroup: (draft, why) => _openGroup(draft: draft, why: why),
    log: widget.sayLog,
    tell: widget.tell,
    hostOf: _c.hostOf,
    words: _c.words,
  );

  /// The chat open over the table, and where it came from; the words that did not go, and why.
  String? _chat;
  bool _fromRight = true;
  String? _draft, _why;
  int _opened = 0;

  /// The turn the chat opened at (a bubble, a line's card; rt-handle); null: at its end.
  int? _turnAt;

  /// The group chat is open over the table (the owner's seat); [_pair]: only what two said (a faint line).
  bool _group = false;
  (String, String)? _pair;

  /// The card of a faint line out (rt-line): its key, its two devices, where the page says it was tapped.
  ({String key, (String, String) pair, CanvasRect? at})? _lineCard;

  @override
  void initState() {
    super.initState();
    _c.onOpen = _onOpen;
    _c.onLine = _onLine;
    _c.onHold = _onHold;
    _c.onHoldEnd = (e) => unawaited(_talk.end(e));
    _c.onMenu = _onMenu;
    _c.onPlace = _onPlace;
    _c.addListener(_changed);
    _talk.addListener(_talked);
  }

  @override
  void dispose() {
    _c.removeListener(_changed);
    _talk.removeListener(_talked);
    _c.onOpen = null;
    _c.onLine = null;
    _c.onHold = null;
    _c.onHoldEnd = null;
    _c.onMenu = null;
    _c.onPlace = null;
    _undoTimer?.cancel();
    unawaited(_talk.drop());
    _talk.dispose();
    super.dispose();
  }

  void _changed() {
    if (mounted) setState(() {});
  }

  void _talked() {
    _c.hold(_talk.device, me: _talk.everyone);
    if (mounted) setState(() {});
  }

  ChatL10n get _w => _c.words();

  void _onOpen(String key) {
    final dev = rtSeatDevice(key) ?? rtFeedDevice(key);
    if (dev != null) return _openChat(dev, turnAt: rtFeedTurn(key));
    if (key == rtSummaryKey) return _next();
    // The owner's seat opens the group chat (spec §5.2); a faint line is [_onLine]'s.
    if (key == rtMeKey) return _openGroup();
  }

  /// A faint line tapped (spec §5.7, rt-line): a small card by it of what those two said last; the same line again, the
  /// card goes.
  void _onLine(String key, CanvasRect? at) {
    final pair = rtLinePair(key, [for (final h in _c.board?.hosts ?? const <ChatHost>[]) h.device]);
    if (!mounted || pair == null) return;
    if (_lineCard?.key == key) return _closeLine();
    setState(() => _lineCard = (key: key, pair: pair, at: at));
    _c.lineOn = key;
  }

  void _closeLine() {
    if (_lineCard == null) return;
    setState(() => _lineCard = null);
    _c.lineOn = null;
  }

  /// The line's card goes with anything else opened over the table.
  void _dropLine() {
    _lineCard = null;
    _c.lineOn = null;
  }

  Widget _lineCardOf((String, String) pair, {bool close = false}) {
    final load = widget.everyone ?? everyoneOf(widget.source);
    return RtLineCard(
      key: ValueKey(('rt-line', pair)),
      pair: pair,
      load: load == null ? null : () => load(pair: pair),
      nameOf: (d) => _c.hostOf(d)?.name,
      deviceNameOf: (d) => _c.hostOf(d)?.deviceName,
      onName: _openChat,
      onLine: (device, at) => _openChat(device, turnAt: at),
      onAll: () => _openGroup(pair: pair),
      onClose: close ? _closeLine : null,
    );
  }

  /// The group chat; [draft]: words that did not go, put in its input, and [why].
  void _openGroup({(String, String)? pair, String? draft, String? why}) {
    if (!mounted) return;
    setState(() {
      _dropLine();
      // Open already with the same lines: kept as it is (what is typed, what was just said); words to put back open it anew.
      if (!_group || _pair != pair || draft != null) _opened++;
      _chat = null;
      _group = true;
      _pair = pair;
      _fromRight = true;
      _draft = draft;
      _why = why;
    });
  }

  void _onHold(String key, CanvasRect r) {
    final dev = rtSeatDevice(key);
    // A device this one never connected to: nothing is said to it (rt-ring); it says so instead of listening.
    if (dev != null && _notLinked(dev, talk: true)) return;
    if (dev != null && _c.hostOf(dev) != null) {
      unawaited(_talk.begin(dev, r));
    } else if (key == rtMeKey) {
      // Holding the owner's own seat talks in the group chat: an unnamed line, to whoever takes those up (spec §5.2).
      final lead = _c.board?.lead;
      if (lead != null && _c.hostOf(lead) != null) {
        // 「说」 only, whatever 全局设置 says for a working Host's own avatar (the group chat only says).
        unawaited(_talk.begin(lead, r, everyone: true));
      } else {
        widget.tell(_w.everyoneNoLead);
      }
    }
  }

  /// A long press on a Host's seat off its avatar (the page's), or on its row of the narrow list: the seat's menu
  /// (设为上位), at [global]. The table is fetched again after, so the owner's seat takes the new call.
  void _onMenu(String key, CanvasRect r) {
    final box = _canvasKey.currentContext?.findRenderObject() as RenderBox?;
    final at = box == null ? Offset(r.x.toDouble(), r.y.toDouble()) : box.localToGlobal(Offset((r.x + r.width / 2).toDouble(), (r.y + r.height / 2).toDouble()));
    final dev = rtSeatDevice(key);
    if (dev != null) _seatMenu(dev, at);
  }

  void _seatMenu(String device, Offset global) {
    final h = _c.hostOf(device);
    if (h == null || !mounted) return;
    unawaited(chatSeatMenu(context, host: h, source: widget.source, at: chatMenuAt(context, global), tell: widget.tell, done: _c.round));
  }

  final _canvasKey = GlobalKey();

  /// A seat let go at [r] (the page's, as shown): kept where it lands, in the table's units as with the seat of honour on
  /// the left; on no one else and inside the table ([rtFreeSpot]). Not kept anywhere: the scene puts it back.
  void _onPlace(String key, CanvasRect r) {
    final store = widget.spots, dev = rtSeatDevice(key), base = _c.laidOut;
    if (store == null || dev == null || base == null) {
      _c.refresh();
      return;
    }
    final box = rtTableBox(base);
    var x = r.x;
    if ((widget.honorRight?.call() ?? false) && box != null) x = (2 * box.x + box.width - r.x - r.width).round();
    // Into a full first ring from behind: swaps seats with the one there nearest where it was let go.
    final b = _c.board;
    final swap = b == null ? null : rtSwapInto(base, store.spots, dev, x, r.y);
    if (swap != null) {
      unawaited(_swap(b!, store, dev, swap, key, x, r.y));
      return;
    }
    _keepAt(store, base, dev, key, x, r.y);
  }

  void _keepAt(RtSpotStore store, Map<String, Object?> base, String dev, String key, int x, int y) {
    final others = Map.of(store.spots)..remove(dev);
    store.put(dev, rtFreeSpot(rtPlaced(base, others), key, x, y));
    _c.refresh();
    if (mounted) setState(() {});
  }

  /// [dev] and [other] change seats (chat_seat set; the service sorts those behind by when they joined); both sit in
  /// their new places, not where they were dragged. Refused: says why, and [dev] stays where it was let go.
  Future<void> _swap(ChatBoard b, RtSpotStore store, String dev, String other, String key, int x, int y) async {
    final order = [for (final h in rtSeated(b)) h.device];
    final i = order.indexOf(dev), j = order.indexOf(other);
    if (i < 0 || j < 0) return _keepAt(store, _c.laidOut!, dev, key, x, y);
    order
      ..[i] = other
      ..[j] = dev;
    try {
      await widget.source.seat(order);
    } catch (e) {
      if (!mounted) return;
      final w = context.chatWords;
      widget.tell(w.rtSwapNot(chatWhyWord(w, e is ChatException ? e.code : '$e', device: '')));
      final base = _c.laidOut;
      if (base != null) _keepAt(store, base, dev, key, x, y);
      return;
    }
    if (store.spots.containsKey(dev) || store.spots.containsKey(other)) {
      store.restore(Map.of(store.spots)
        ..remove(dev)
        ..remove(other));
    }
    await _c.round();
    if (mounted) setState(() {});
  }

  /// 排整齐 just now: the order and spots before it, while 撤销 is offered ([rtUndoFor]).
  ({List<String> order, Map<String, RtSpot> spots})? _undo;
  Timer? _undoTimer;

  /// 排整齐: each seat to the place in the ring nearest to where it is, the seat order as that says (chat_seat set, so
  /// the phone's list too), and the spots taken away. 撤销 for a few seconds after.
  Future<void> _tidy() async {
    final store = widget.spots, base = _c.laidOut, b = _c.board;
    if (store == null || base == null || b == null) return;
    final w = context.chatWords;
    final seated = [for (final h in rtSeated(b)) h.device];
    final before = (order: seated, spots: store.spots);
    final order = rtTidyOrder(base, seated, before.spots);
    if (!listEquals(order, seated)) {
      try {
        await widget.source.seat(order);
      } on ChatException catch (e) {
        widget.tell(w.rtTidyNot(chatWhyWord(w, e.code, device: '')));
        return;
      } catch (e) {
        widget.tell(w.rtTidyNot(chatWhyWord(w, '$e', device: '')));
        return;
      }
    }
    store.clear();
    _undoTimer?.cancel();
    _undoTimer = Timer(rtUndoFor, () {
      if (mounted) setState(() => _undo = null);
    });
    if (mounted) setState(() => _undo = before);
    await _c.round();
  }

  Future<void> _undoTidy() async {
    final u = _undo;
    _undoTimer?.cancel();
    setState(() => _undo = null);
    if (u == null) return;
    final b = _c.board;
    final now = b == null ? const <String>[] : [for (final h in rtSeated(b)) h.device];
    if (!listEquals(now, u.order)) {
      try {
        await widget.source.seat(u.order);
      } catch (e) {
        if (mounted) {
          final w = context.chatWords;
          widget.tell(w.rtTidyNot(chatWhyWord(w, e is ChatException ? e.code : '$e', device: '')));
        }
        return;
      }
    }
    widget.spots?.restore(u.spots);
    await _c.round();
  }

  /// The bar's 排整齐 (when a seat was put by hand) or, just after, 撤销.
  Widget? _tidyButton(BuildContext context) {
    final store = widget.spots;
    if (store == null) return null;
    final w = context.chatWords;
    if (_undo != null) {
      return TextButton(key: const Key('rt-undo'), onPressed: () => unawaited(_undoTidy()), child: Text(w.rtUndo));
    }
    if (store.spots.isEmpty) return null;
    return Tooltip(
      message: w.rtTidyTip,
      child: TextButton.icon(
        key: const Key('rt-tidy'),
        onPressed: () => unawaited(_tidy()),
        icon: const Icon(Icons.auto_awesome_mosaic_outlined, size: 18),
        label: Text(w.rtTidy),
      ),
    );
  }

  /// The round table's own settings, on its bar: 上位在 左手 / 右手 (spec §5.1). The ring turns at once; the owner's seat
  /// takes the call of whoever sits nearest on that side when the seat of honour was never set (§5.2).
  Widget? _settings(BuildContext context) {
    final get = widget.honorRight, set = widget.setHonorRight;
    if (get == null || set == null) return null;
    final w = context.chatWords;
    final t = RappTokens.of(context);
    final right = get();
    return PopupMenuButton<bool>(
      key: const Key('rt-settings'),
      tooltip: w.rtSettings,
      icon: Icon(Icons.tune, color: t.muted),
      popUpAnimationStyle: popupMotion(context),
      onSelected: (v) {
        if (v == get()) return;
        set(v);
        _c.refresh();
        setState(() {});
      },
      itemBuilder: (context) => [
        for (final (v, hand) in [(false, w.rtLeftHand), (true, w.rtRightHand)])
          CheckedPopupMenuItem<bool>(key: Key('rt-honor-${v ? 'right' : 'left'}'), value: v, checked: v == right, child: Text(w.rtHonorSide(hand))),
      ],
    );
  }

  void _next() {
    final b = _c.board;
    final h = b == null ? null : rtNext(b, after: _chat);
    if (h != null) _openChat(h.device);
  }

  /// Whether [device]'s seat is on a device the one that answered never connected to (rt-ring); told so when it is.
  /// [talk]: about to talk to it, also refused (and told why) on a seat this phone or tablet does not reach (rt-reach); its
  /// chat still opens, to be read.
  bool _notLinked(String device, {bool talk = false}) {
    final h = _c.hostOf(device);
    if (h == null) return false;
    if (talk && h.notReached) {
      widget.tell(_w.chatNotReachedHere);
      return true;
    }
    if (!h.unknownDevice) return false;
    widget.tell(_w.chatWhyNotLinked(h.deviceName));
    return true;
  }

  void _openChat(String device, {String? draft, String? why, int? turnAt}) {
    if (!mounted || _notLinked(device)) return;
    setState(() {
      _dropLine();
      // At one line (rt-handle): opened again there, even over the same chat.
      if (_chat != device || draft != null || _group || turnAt != null) _opened++;
      _turnAt = turnAt;
      _chat = device;
      _group = false;
      _pair = null;
      // A seat on the right gets its chat from the left, so the seat stays in sight.
      _fromRight = !(_c.onRight(rtSeatKey(device)) ?? false);
      _draft = draft;
      _why = why;
    });
  }

  void _closeChat() => setState(() {
        _chat = null;
        _turnAt = null;
        _group = false;
        _pair = null;
        _draft = _why = null;
      });

  String? _line(ChatL10n w) {
    final b = _c.board;
    final e = _c.error;
    if (b == null) return e == null ? w.rtLoading : w.rtLoadFailed(e);
    // 「5 位在 · 1 位离线」 (sketch 03).
    return rtPresence(w, b) ?? w.rtNoHosts;
  }

  Widget _chatPage(BuildContext context, ChatBoard b, String device, {required bool narrow}) {
    final host = _c.hostOf(device);
    final covered = narrow
        ? const <ChatHost>[]
        : [
            for (final h in rtSeated(b))
              if (h.device != device && (_c.onRight(rtSeatKey(h.device)) ?? true) == _fromRight) h,
          ];
    // A narrow window's chat covers the whole list and the bar above it has the summary already: no row of its own.
    final top = narrow
        ? null
        : RtTopRow(
            covered: covered,
            onPick: _openChat,
            summary: rtSummary(_w, b),
            onSummary: _next,
          );
    final hold = widget.hold;
    return widget.chatPage(
      key: ValueKey(('rt-chat', device, _opened)),
      source: widget.source,
      device: device,
      host: host,
      top: top,
      onClose: _closeChat,
      draft: _draft,
      draftWhy: _why,
      queueFirst: widget.queueFirst,
      askCard: (context, h) => widget.actions(context, h) ?? const SizedBox.shrink(),
      // While it waits, what is typed or said on its chat page answers that question (spec §5.6, §9 rule 4): the same way
      // a hold on its avatar does, with the question as the app has it now; never 「说」, never taken for 「好」.
      answer: (h, text) async {
        final ask = (_c.hostOf(h.device) ?? h).ask;
        return ask != null && await widget.answer(h, ask, text);
      },
      onTerminal: widget.onTerminal == null || host == null ? null : () => widget.onTerminal!(_c.hostOf(device) ?? host),
      metrics: _c.metricBoard,
      hold: hold == null ? null : (context, say) => hold(context, device, say),
      turnAt: _turnAt,
    );
  }

  /// The Host whose question is out on a card: the one waiting longest, while no chat covers the table.
  ChatHost? _cardHost(ChatBoard b) => _chat != null || _group ? null : rtCardHost(b);

  Widget _card(ChatHost h, {required bool attached}) => RtAskCard(
        host: h,
        attached: attached,
        actions: (context) => widget.actions(context, h),
        onSeeAll: () => _openChat(h.device),
      );

  /// The card as last laid out: how high it came out (the line meets it within that), and where the page was last told it
  /// is.
  final _cardKey = GlobalKey();
  double? _cardHeight;

  /// After this frame: the card's height as drawn, and where it is for the page's line ([at]; null: none over the page).
  void _cardLaidOut(RtCardAt? at) {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      _c.card = at;
      final s = _cardKey.currentContext?.size;
      if (s != null && ((_cardHeight ?? -1) - s.height).abs() > .5) setState(() => _cardHeight = s.height);
    });
  }

  /// What covers part of the table: the group chat, or one Host's chat; null: none.
  Widget? _panel(BuildContext context, ChatBoard b, {required bool narrow}) {
    if (_group) return _everyonePage();
    final chat = _chat;
    return chat == null ? null : _chatPage(context, b, chat, narrow: narrow);
  }

  Widget _everyonePage() => EveryonePage(
        key: ValueKey(('rt-everyone', _pair, _opened)),
        load: widget.everyone ?? everyoneOf(widget.source),
        say: (device, text) => widget.source.say(device, text),
        pair: _pair,
        draft: _draft,
        draftWhy: _why,
        drafts: widget.drafts,
        onClose: _closeChat,
        // While the named Host waits, the line answers what it asks, the way its own chat does (spec §9 rule 4).
        answer: (device, text) async {
          final h = _c.hostOf(device);
          final ask = h?.ask;
          return h != null && ask != null && await widget.answer(h, ask, text);
        },
        askCard: (context, device) {
          final h = _c.hostOf(device);
          return h == null ? null : widget.actions(context, h);
        },
      );

  Widget? _talkLayer() {
    final d = _talk.device, v = _talk.listening;
    if (d == null || v == null) return null;
    return RtTalkLayer(name: _c.hostOf(d)?.name ?? d, voice: v);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final b = _c.board ?? const ChatBoard();
    return Material(
      color: t.bg,
      child: SafeArea(
        child: LayoutBuilder(builder: (context, box) {
          final narrow = box.maxWidth < rtNarrowWidth;
          final chat = _chat;
          return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            RtBar(
              onBack: widget.onBack,
              line: _line(w),
              trailing: narrow
                  ? RtSummaryButton(summary: rtSummary(w, b), onTap: _next)
                  : switch ((_tidyButton(context), _settings(context))) {
                      (null, final s) => s,
                      (final t?, null) => t,
                      (final t?, final s?) => Row(mainAxisSize: MainAxisSize.min, children: [t, const SizedBox(width: 4), s]),
                    },
            ),
            Expanded(child: narrow ? _narrow(context, b, chat) : _wide(context, b, chat, box.maxWidth)),
          ]);
        }),
      ),
    );
  }

  /// The layer of a hold by the held avatar (sketch 05): over its seat where there is room, else under it, from the seat's
  /// left edge; the seat not known: low in the middle.
  Widget _talkAt(Widget talk, Size size) {
    final r = _talk.at;
    if (r == null) return Positioned(left: 16, right: 16, bottom: 24, child: Center(child: talk));
    const edge = rtCardEdge, room = 140.0;
    final left = r.x.toDouble().clamp(edge, math.max(edge, size.width - edge - RtTalkLayer.width)).toDouble();
    return r.y > room
        ? Positioned(left: left, bottom: (size.height - r.y + rtCardGap).toDouble(), child: talk)
        : Positioned(left: left, top: (r.y + r.height + rtCardGap).toDouble(), child: talk);
  }

  Widget _narrow(BuildContext context, ChatBoard b, String? chat) {
    final seated = [for (final h in b.hosts) if (h.seat != null) h];
    final panel = _panel(context, b, narrow: true);
    return Stack(children: [
      // The canvas page is not shown; its pane stays made, as the app's state keeps it. The group chat on top, as on a
      // phone (no owner's seat here).
      Positioned.fill(
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          if (seated.isNotEmpty)
            EveryoneRow(onDuty: seated.where((h) => h.status != ChatStatus.offline).length, onTap: _openGroup),
          Expanded(child: RtNarrowList(hosts: seated, onOpen: _openChat, onMenu: _seatMenu)),
        ]),
      ),
      if (panel != null) Positioned.fill(child: panel),
    ]);
  }

  Widget _wide(BuildContext context, ChatBoard b, String? chat, double width) =>
      LayoutBuilder(builder: (context, box) => _wideIn(context, b, box.biggest));

  Widget _wideIn(BuildContext context, ChatBoard b, Size size) {
    final width = size.width;
    final chatWidth = math.min(math.max(rtChatMinWidth, width / 2), math.max(rtChatMinWidth, width - 120));
    final cardWidth = math.min(rtCardWidth, width * .4);
    final asking = _cardHost(b);
    final talk = _talkLayer();
    final panel = _panel(context, b, narrow: false);
    final canvas = KeyedSubtree(key: const Key('rt-canvas'), child: KeyedSubtree(key: _canvasKey, child: _c.pane.view()));
    if (canvasNativeChild) {
      // The web view is a window over Flutter: nothing can lie over it, so the rest goes beside it, and no line.
      _cardLaidOut(null);
      final card = asking == null ? null : _card(asking, attached: false);
      // A faint line's card beside it too, with its own 「×」: a tap on the page beside it cannot reach the app.
      final line = _lineCard == null ? null : _lineCardOf(_lineCard!.pair, close: true);
      final side = panel ??
          ((card != null || talk != null || line != null)
              ? ListView(padding: const EdgeInsets.all(12), children: [
                  ?line,
                  if (line != null && (talk != null || card != null)) const SizedBox(height: 12),
                  ?talk,
                  if (talk != null && card != null) const SizedBox(height: 12),
                  ?card,
                ])
              : null);
      return Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Expanded(child: canvas),
        if (side != null) SizedBox(width: panel != null ? chatWidth : cardWidth + 24, child: side),
      ]);
    }
    // The card leans out of its seat towards the table's middle, where the page has the seat when it fits the window
    // (spec §5.4); the page joins the two with a line. The seat not drawn yet: bottom left, saying who.
    final cardHeight = _cardHeight ?? 200;
    final spot = asking == null ? null : rtCardSpot(_c.shown, asking.device, size, Size(cardWidth, cardHeight));
    _cardLaidOut(asking == null || spot == null
        ? null
        : (device: asking.device, x: spot.dx.round(), y: spot.dy.round(), width: cardWidth.round(), height: cardHeight.round()));
    final card = asking == null ? null : KeyedSubtree(key: _cardKey, child: _card(asking, attached: spot != null));
    return Stack(children: [
      Positioned.fill(child: canvas),
      if (card != null)
        spot == null
            ? Positioned(left: 16, bottom: 16, width: cardWidth, child: card)
            : Positioned(left: spot.dx, top: spot.dy, width: cardWidth, child: card),
      // A faint line's card (rt-line) by where it was tapped; a tap anywhere else puts it away.
      if (_lineCard case final l?) ...[
        Positioned.fill(
          child: GestureDetector(key: const Key('rt-line-away'), behavior: HitTestBehavior.opaque, onTap: _closeLine),
        ),
        Positioned.fill(
          child: CustomSingleChildLayout(
            delegate: RtLineCardPlace(pair: l.pair, at: l.at, scene: _c.shown, width: math.min(rtLineCardWidth, width - 2 * rtCardEdge)),
            child: _lineCardOf(l.pair),
          ),
        ),
      ],
      if (talk != null) _talkAt(talk, size),
      if (panel != null)
        Positioned(
          top: 0,
          bottom: 0,
          width: chatWidth,
          right: _fromRight ? 0 : null,
          left: _fromRight ? null : 0,
          child: TweenAnimationBuilder<double>(
            key: ValueKey(('rt-slide', _fromRight)),
            tween: Tween(begin: 1, end: 0),
            duration: const Duration(milliseconds: 180),
            curve: Curves.easeOutCubic,
            builder: (context, v, child) =>
                FractionalTranslation(translation: Offset(_fromRight ? v : -v, 0), child: child),
            child: DecoratedBox(
              key: const Key('rt-chat'),
              decoration: BoxDecoration(
                color: RappTokens.of(context).bg,
                border: Border(
                  left: _fromRight ? RappTokens.of(context).side() : BorderSide.none,
                  right: _fromRight ? BorderSide.none : RappTokens.of(context).side(),
                ),
              ),
              child: panel,
            ),
          ),
        ),
    ]);
  }
}
