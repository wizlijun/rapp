/// The phone home page, read-only: what waits for you, what is working, what finished (V1b Task 6, H1-H11).
library;

import 'dart:async';

import 'package:flutter/material.dart';

import '../canvas/canvas_entry.dart' show canvasReadyLine, openCanvasPage;
import '../canvas/canvas_index.dart' show CanvasSummary, canvasName;
import '../view/browser.dart' show closeBrowser;
import '../l10n/phone/phone_l10n.dart' show PhoneL10n;
import '../l10n/words.dart';
import '../ui/access_setup.dart' show openAccessPage;
import '../ui/card_menu.dart' show cardActed;
import '../ui/host_badge.dart';
import '../ui/host_card_menu.dart' show hostCardMenu, hostLabels;
import '../ui/host_slot.dart' show hostLookOf;
import '../ui/risk_mark.dart' show RiskKind, riskAction, riskOfTerm;
import '../ui/local_terms.dart' show termRowCard;
import '../ui/host_settings_page.dart' show openHostSettings, openHostSetUp;
import '../ui/lan_start.dart';
import '../model_tier.dart' show AiRun, ModelMarkInfo;
import '../ui/main_state.dart';
import '../ui/model_mark.dart' show modelMarkOf;
import '../ui/title_marks.dart';
import '../ui/password_prompt.dart' show enterDevicePassword, enterPasswordFor;
import '../ui/term_tree.dart' show termIndent;
import '../ui/tokens.dart';
import '../embed/voice_button.dart' show voiceBlank;
import '../embed/voice_input.dart' show VoicePhase;
import 'devices_page.dart';
import 'enter_when_open.dart';
import 'files_sheet.dart';
import 'form_button.dart';
import 'home_model.dart';
import 'phone_nav.dart';
import 'phone_voice.dart';
import 'card_kit.dart';
import 'chat_list_page.dart' show chatViaOf, phoneChatSource;
import '../chat/chat_model.dart';
import '../chat/chat_source.dart' show ChatException, ChatSource;
import '../chat/chat_words.dart';
import 'reply_card.dart';
import 'reply_model.dart';
import 'sheet.dart';
import 'widgets.dart';
import '../ui/service_bar.dart' show ServiceBars;

const _maxRows = 5;
const _maxWorking = 3;

/// The 画布 rows shown before 「还有 N 个」.
const _maxCanvases = 3;

/// The bottom row's labels (voice-bottom design): the wide bar says where the words go. These are the Chinese words,
/// kept for the tests that look for them; the page shows [PhoneL10n.homeHoldGroup], [PhoneL10n.homeHoldRevise] and
/// [PhoneL10n.homeHoldSay] in the language shown.
const homeGroupLabel = '按住说话，在大群里说';
const homeReviseLabel = '按住说话，改这份计划';
const homeSayLabel = '按住说话，回一句';

/// Where the home page's hold to talk asks for the group chat's lead and says the words; a test puts its own.
@visibleForTesting
ChatSource Function(MainState s) homeGroupSource = phoneChatSource;

/// The one home model of the phone: the home page and the fold (what waits) both read it. [words]: as [buildHome].
HomeModel phoneHomeModel(MainState s, PhoneNav nav, {PhoneL10n? words}) {
  final sync = s.stateSync;
  final needs = s.needs;
  return buildHome(
    needs: needs,
    lists: s.hub?.termLists ?? const {},
    serviceSessions: sync?.sessionRows ?? const [],
    serviceRows: sync?.rows ?? const [],
    fromService: sync != null && s.needsFromService,
    offline: {for (final n in needs) if (n.kind == NeedKind.device) n.target},
    gotIt: nav.gotIt,
    deviceName: s.deviceName,
    sessionKeyOf: (d, t) => '$d/$t',
    termByOf: s.termByOf,
    parentLives: s.parentLives,
    hostCards: phoneHostCards(s).toSet(),
    words: words,
  );
}

/// The devices whose Host has a card at the top of the phone home (host-card spec §4.3): on, and its terminal listed;
/// by device name.
List<String> phoneHostCards(MainState s) =>
    [for (final id in s.hostDevicesOn()) if (s.hostPresenceOf(id) != null && s.hostRowOf(id) != null) id];

class HomeScreen extends StatefulWidget {
  const HomeScreen({super.key, required this.state, required this.nav});
  final MainState state;
  final PhoneNav nav;

  @override
  State<HomeScreen> createState() => _HomeScreenState();
}

class _HomeScreenState extends State<HomeScreen> {
  /// The item the user opened as the card (H6); null = the first one.
  String? _open;

  /// The message on the card. A newer one goes to the rows, not under the finger on its way to 「知道了」;
  /// dropped when the app hides, so coming back starts with the newest.
  String? _reading;
  late final AppLifecycleListener _life;
  bool _all = false;
  bool _allWorking = false;
  bool _allCanvases = false;
  final _workKey = GlobalKey();

  /// The first working row under a Host card: where 「N 个在干活」 takes you when the 「在干活的」 list is not shown.
  final _crewKey = GlobalKey();

  late final EnterWhenOpen _enter;
  late final PhoneCardKit _kit = PhoneCardKit(_s, _nav);

  MainState get _s => widget.state;
  PhoneNav get _nav => widget.nav;

  @override
  void initState() {
    super.initState();
    _enter = EnterWhenOpen(_s, _nav);
    _nav.addListener(_onNav);
    _life = AppLifecycleListener(onHide: () => setState(() => _reading = null));
  }

  @override
  void dispose() {
    _groupSaidTimer?.cancel();
    _life.dispose();
    _nav.removeListener(_onNav);
    _enter.dispose();
    super.dispose();
  }

  /// Leaving home drops a waiting enter and the expanded lists.
  void _onNav() {
    if (_nav.now != PhoneView.home) {
      _enter.cancel();
      _nav.pendingDraft = null;
      _all = false;
      _allWorking = false;
      _allCanvases = false;
    }
  }

  bool get _offline => _s.netDown || !_s.hubUsable || _s.noNetwork;

  /// A service-down bar or mark is up: it says why, so the plain 「连不上，通了自动恢复」 line stays away.
  bool get _barUp => _s.serviceWatch.bars.isNotEmpty || _s.serviceWatch.marks.isNotEmpty;

  HomeModel _model() => phoneHomeModel(_s, _nav, words: context.phoneWords);

  void _goLook(HomeItem item) {
    cardActed();
    setState(() => _nav.cameFrom = null);
    final need = item.need;
    final key = item.sessionKey;
    if (need == null) {
      if (key != null) _nav.enter(key);
      return;
    }
    // goToNeed returns nothing: it starts the open and returns, so a terminal that is not open yet lands later.
    _s.goToNeed(need);
    final cur = _s.currentKey;
    if (key == null) {
      if (cur != null) _nav.enter(cur);
    } else if (cur == key && _enter.isOpen(key)) {
      _nav.enter(key);
    } else if (_canOpen(need)) {
      _enter.arm(device: need.device ?? key.split('/').first, key: key);
    }
  }

  /// A need whose goToNeed starts an open: it needs the hub, and it is not a grey one.
  bool _canOpen(NeedItem n) =>
      n.greyWord == null && (!const {NeedKind.terminal, NeedKind.modelTier, NeedKind.modelStop}.contains(n.kind) || _s.hubUsable);

  void _gotIt(HomeItem item) {
    setState(() {
      _nav.cameFrom = null;
      _kit.gotIt(item);
    });
  }

  CardReply _replyOf(HomeItem card) => _kit.cardReply(card);

  VoidCallback? _buttonOf(HomeItem item) {
    switch (item.button) {
      case HomeButton.goLook:
        final k = item.sessionKey;
        final need = item.need;
        // A terminal that is not open cannot be opened without the hub.
        if (_offline && need?.kind == NeedKind.terminal && (k == null || !_enter.isOpen(k))) return null;
        return () {
          if (need != null) _s.logNeedAct(need, 'go');
          _goLook(item);
        };
      case HomeButton.reconnect:
        if (_offline || item.need == null) return null;
        return () {
          setState(() => _nav.cameFrom = null);
          _s.logNeedAct(item.need!, 'reconnect');
          _s.reconnect(item.need!.target);
        };
      case HomeButton.gotIt:
        if (_offline && (item.eid != null || _kit.viaService(item))) return null;
        return () => _gotIt(item);
      case HomeButton.enterPassword:
        final need = item.need;
        if (_offline || need == null) return null;
        final VoidCallback? enter;
        if (need.kind == NeedKind.session) {
          final rec = _s.recordFor(need.target);
          enter = rec == null ? null : enterPasswordFor(context, _s, rec);
        } else {
          enter = enterDevicePassword(context, _s, need.target);
        }
        if (enter == null) return null;
        final VoidCallback go = enter;
        return () {
          _s.logNeedAct(need, 'password');
          go();
        };
    }
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge([_s, _nav]),
      builder: (context, _) => PhonePage(offline: _offline && !_barUp && !_s.noNetwork, child: _body(context)),
    );
  }

  Widget _body(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.phoneWords;
    final style = Theme.of(context).textTheme.bodyMedium!;
    final big = style.copyWith(fontSize: (style.fontSize ?? 14) * 2, fontWeight: FontWeight.w700, color: t.text);
    final m = _model();
    // Something to look at: cards and rows. Nothing but finished ones: the H7 lists instead.
    final h7 = m.items.every((i) => i.kind == HomeKind.done);
    final items = h7 ? const <HomeItem>[] : m.items;
    final empty = h7 && m.working.isEmpty && m.recentDone.isEmpty && m.crew.isEmpty;
    HomeItem? card = items.where((i) => i.id == _open).firstOrNull ?? items.firstOrNull;
    if (card != null && card.id != _open && card.kind == HomeKind.message) {
      card = items.where((i) => i.id == _reading).firstOrNull ?? card;
    }
    _reading = card?.kind == HomeKind.message ? card!.id : null;
    final rows = [for (final i in items) if (i != card) i];
    final from = _nav.cameFrom;
    // A session that is gone has no row: its raw key is nothing to show or tap.
    final fromName = from == null ? null : _s.entryFor(from)?.title;
    final cap = _maxRows - (fromName != null ? 1 : 0);
    final shown = _all || rows.length <= cap + 1 ? rows : rows.take(cap).toList();
    final more = rows.length - shown.length;
    // What works under the Host cards counts too.
    final busy = m.working.length + m.crew.values.fold<int>(0, (n, l) => n + l.length);
    final second = [
      if (busy > 0) w.homeBusy(busy),
      if (m.doneUnseen > 0) w.homeDoneCount(m.doneUnseen),
    ].join(' · ');
    final noMotion = MediaQuery.disableAnimationsOf(context);
    // H10: eight taps in all. Header, second line, 刚才在 and the working rows come first; done rows take what is left.
    final workRows = _allWorking ? m.working.length : m.working.take(_maxWorking).length;
    final workMore = m.working.length - workRows > 0 ? 1 : 0;
    final doneRoom = 8 - 2 - (fromName != null ? 1 : 0) - workRows - workMore;
    final done = m.recentDone.take(doneRoom < 0 ? 0 : doneRoom).toList();
    final listOn = h7 && (m.working.isNotEmpty || m.recentDone.isNotEmpty);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        // 公共服务连不上 (spec 2026-12-18-rapp-service-down-banner): at the very top, nothing when all is well.
        ServiceBars(watch: _s.serviceWatch, padding: const EdgeInsets.fromLTRB(16, 8, 16, 0)),
        if (_s.noNetwork) _noNetwork(context, style, t),
        Row(children: [
          Expanded(
            child: InkWell(
              onTap: () => showPhoneSheet(context, _nav),
              child: Container(
                height: phoneTap,
                alignment: Alignment.centerLeft,
                padding: const EdgeInsets.symmetric(horizontal: 16),
                child: Text('rapp ▾', style: style.copyWith(color: t.text, fontWeight: FontWeight.w600)),
              ),
            ),
          ),
          PadFormButton(choice: _nav.form),
        ]),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.symmetric(horizontal: 16),
            children: [
              ..._hostCards(context, m, style, t),
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 8),
                // No network (phone-offline spec): nothing is known of what waits, so nothing says none does.
                child: items.isEmpty
                    ? Text(_s.noNetwork ? w.homeAfterConnect : w.homeNothingWaiting, style: big)
                    : Text.rich(_waitingCount(w.homeWaitingCount(items.length), items.length, big, t)),
              ),
              if (_s.noDevicesYet)
                Padding(
                  padding: const EdgeInsets.only(bottom: 12),
                  child: LanStart(
                    phone: true,
                    hub: _s.hub!,
                    scanner: _s.scanQr,
                    onManual: () {
                      _s.askAddDevice();
                      _nav.open(PhoneView.devices);
                    },
                    onAdded: (id) {
                      _s.selectDevice(id);
                      _s.probe(id);
                    },
                    onAccess: _s.relaySet || _s.hub == null ? null : () => openAccessPage(context, _s.hub!),
                    onDemo: _s.openDemo,
                  ),
                ),
              // One column, so the switcher keeps its place when the lines above it come and go.
              Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (second.isNotEmpty)
                    InkWell(
                      // To the 「在干活的」 list; without it, to what works under a Host card.
                      onTap: !listOn && !m.crew.values.any((l) => l.isNotEmpty)
                          ? null
                          : () {
                              final c = (listOn ? _workKey : _crewKey).currentContext;
                              if (c != null) {
                                Scrollable.ensureVisible(c, duration: noMotion ? Duration.zero : const Duration(milliseconds: 250));
                              }
                            },
                      child: Container(
                        constraints: const BoxConstraints(minHeight: phoneTap),
                        alignment: Alignment.centerLeft,
                        child: Text(second, style: style.copyWith(color: t.muted)),
                      ),
                    ),
                  if (fromName != null)
                    InkWell(
                      onTap: () => _nav.enter(from!),
                      child: Container(
                        constraints: const BoxConstraints(minHeight: phoneTap),
                        alignment: Alignment.centerLeft,
                        child: Text(w.homeCameFrom(fromName), style: style.copyWith(color: t.text)),
                      ),
                    ),
                  AnimatedSwitcher(
                    key: const ValueKey('home-card'),
                    duration: noMotion ? Duration.zero : const Duration(milliseconds: 250),
                    // Only the card that leaves slides; the one that stays or arrives is just there.
                    transitionBuilder: (child, anim) => (child.key as ValueKey?)?.value == (card?.gotItKey ?? 'none')
                        ? child
                        : SlideTransition(
                            position: Tween(begin: const Offset(1, 0), end: Offset.zero).animate(anim),
                            child: child,
                          ),
                    child: card == null
                        ? const SizedBox.shrink(key: ValueKey('none'))
                        : Padding(
                            key: ValueKey(card.gotItKey),
                            padding: const EdgeInsets.only(bottom: 12),
                            child: _focusCard(card),
                          ),
                  ),
                ],
              ),
              for (final i in shown)
                PhoneRow(
                  item: i,
                  model: _markOf(i.ai, i.termAt?.device),
                  risk: _riskOf(i.termAt),
                  onTap: () => setState(() => _open = i.id),
                ),
              if (more > 0)
                InkWell(
                  onTap: () => setState(() => _all = true),
                  child: Container(
                    constraints: const BoxConstraints(minHeight: phoneTap),
                    alignment: Alignment.centerLeft,
                    padding: const EdgeInsets.symmetric(horizontal: 16),
                    child: Text(w.homeMoreItems(more), style: style.copyWith(color: t.muted)),
                  ),
                ),
              // A reconnect paged back 1000 rows or 7 days and did not reach the last one it had (phone-offline spec).
              if (_s.stateSync?.earlier ?? false)
                Padding(
                  key: const Key('home-earlier'),
                  padding: const EdgeInsets.symmetric(vertical: 8),
                  child: Text(w.homeEarlier, style: style.copyWith(color: t.muted)),
                ),
              if (listOn)
                Column(
                  key: _workKey,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (m.working.isNotEmpty) _working(context, m, style, t),
                    if (done.isNotEmpty) _done(done, style, t),
                  ],
                ),
              ?_canvases(context, style, t),
              // No devices yet: the 还没有设备 card above stands in for an empty list.
              if (empty && !_s.noDevicesYet) ...[
                Padding(
                  padding: const EdgeInsets.only(top: 16, bottom: 8),
                  child: Text(w.homeMyDevices, style: style.copyWith(color: t.muted)),
                ),
                SizedBox(height: 480, child: DeviceList(state: _s, nav: _nav, takesAsks: false)),
              ],
            ],
          ),
        ),
        _bottomRow(card),
      ],
    );
  }

  /// What came of the last words said in the group from here (「说给了 森·太一 · 送进去了」), for a few seconds.
  String? _groupSaid;
  Timer? _groupSaidTimer;

  Widget _groupSaidLine(BuildContext context, String said) {
    final t = RappTokens.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 8),
      child: Text(said, key: const Key('home-group-said'), maxLines: 2, overflow: TextOverflow.ellipsis,
          style: Theme.of(context).textTheme.bodyMedium!.copyWith(color: t.muted)),
    );
  }

  /// The group chat, the words in its input, and why they are there.
  void _toGroup(String text, String? why) {
    _nav.everyoneDraft = (text: text, why: why);
    _nav.open(PhoneView.chat);
  }

  /// Says [text] to whoever takes up unnamed lines (the lead), as the group chat does. Nobody to take it, no link, or
  /// the lead waits for an answer: the group chat with the words in its input, and why (it answers there).
  Future<void> _sayToGroup(String text) async {
    final cw = context.chatWords, pw = context.phoneWords;
    if (_s.hub == null) return _toGroup(text, cw.chatNotSent(chatWhyWord(cw, 'offline', device: '')));
    final source = homeGroupSource(_s);
    final ChatBoard board;
    try {
      board = await source.ls();
    } on ChatException catch (e) {
      if (mounted) _toGroup(text, cw.chatNotSent(chatWhyWord(cw, e.code, device: chatViaOf(_s) ?? '')));
      return;
    } catch (e) {
      if (mounted) _toGroup(text, cw.chatNotSent(chatWhyWord(cw, '$e', device: chatViaOf(_s) ?? '')));
      return;
    }
    if (!mounted) return;
    final lead = board.hosts.where((h) => h.device == board.lead && h.status != ChatStatus.offline).firstOrNull;
    if (lead == null) return _toGroup(text, cw.everyoneNoLead);
    // It waits for the owner: the line answers what it asks, there, where the question shows (spec §9 rule 4).
    if (lead.status == ChatStatus.needsYou) return _toGroup(text, null);
    final s = await source.say(lead.device, text);
    if (!mounted) return;
    switch (s.result) {
      case ChatResult.failed when s.reason == 'blocked':
        _toGroup(text, cw.rtAnswerFirst);
      case ChatResult.failed:
        _toGroup(text, chatSendWord(cw, s, device: lead.deviceName));
      case ChatResult.sent || ChatResult.read || ChatResult.unsure || ChatResult.held:
        setState(() => _groupSaid = pw.homeGroupSaid(lead.name, chatSendWord(cw, s, device: lead.deviceName)));
        _groupSaidTimer?.cancel();
        _groupSaidTimer = Timer(const Duration(seconds: 6), () {
          if (mounted) setState(() => _groupSaid = null);
        });
    }
  }

  /// The bottom row's card and its reply as last built: kept while a hold is on.
  HomeItem? _rowCard;
  CardReply? _rowReply;

  /// The bottom row, where every hold to talk on this page is (voice-bottom design): the focus card's 「要改」 /
  /// 「说一句」 as a wide bar that says where the words go, and the 助理 small on its left; with no card to talk to,
  /// the 助理's wide bar alone. The panel of either stands on the whole row.
  Widget _bottomRow(HomeItem? now) {
    // The card under a hold going away (its device went offline) would take the hold with it: while one is on, the
    // card it was pressed on stays until the words are handed on (voice-keep). A new question in its place is still a
    // new hold (C6): its key changes.
    final talking = (_s.voice?.phase ?? VoicePhase.idle) != VoicePhase.idle;
    final card = now ?? (talking ? _rowCard : null);
    final live = card == null ? null : _replyOf(card);
    // Its reply too: the device going offline takes the reply's target before the card.
    final reply = talking && live?.target == null && _rowReply?.target != null ? _rowReply : live;
    _rowCard = card;
    _rowReply = reply;
    final use = switch (reply?.kind) {
      ReplyKind.review => ReplyVoiceUse.revise,
      ReplyKind.done => ReplyVoiceUse.say,
      _ => null,
    };
    final onCard = card != null && reply != null && use != null && _kit.canVoice(card, reply);
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 12, 16, 12),
      child: Builder(
        builder: (row) {
          // Hold to talk in the group chat (round-table spec §7.3, the owner's word 12-25): an unnamed line, to whoever takes
          // those up, the way the group says one. Never a note kept on this phone: what does not go opens the group chat with
          // the words in its input, and why.
          final assistant = PhoneVoice(
            state: _s,
            key2: 'assistant',
            tidy: false,
            // Cut short, what was said waits in the group chat's input.
            keeper: () => (text) {
              final d = _nav.everyoneDraft?.text;
              _nav.everyoneDraft = (text: d == null || d.isEmpty ? text : '$d\n$text', why: null);
            },
            send: (text, origin) {
              if (text.trim().isEmpty) return voiceBlank;
              unawaited(_sayToGroup(text.trim()));
              return null;
            },
            edit: (text) => _toGroup(text, null),
            builder: (context, hold) => onCard
                ? phoneVoiceSquare(hold, context.phoneWords.homeGroupShort, context.phoneWords.homeHoldGroup,
                    key: const Key('assistant-voice'), around: row)
                : phoneVoiceButton(hold, context.phoneWords.homeHoldGroup, key: const Key('assistant-voice'), around: row),
          );
          final said = _groupSaid;
          if (!onCard) {
            if (said == null) return assistant;
            return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              _groupSaidLine(context, said),
              assistant,
            ]);
          }
          // As tall as the bar's label needs (at least 64), the 大群 square with it.
          final both = IntrinsicHeight(
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                // Keyed: the card's bar coming or going leaves a hold on the 助理 alone.
                KeyedSubtree(key: const ValueKey('assistant-hold'), child: assistant),
                const SizedBox(width: 12),
                Expanded(
                  child: _kit.voiceFor(
                    card,
                    reply,
                    use == ReplyVoiceUse.revise ? context.phoneWords.homeHoldRevise : context.phoneWords.homeHoldSay,
                    use,
                    editIn: _editIn,
                    mounted: () => mounted,
                    buttonKey: const Key('card-voice'),
                    around: row,
                  ),
                ),
              ],
            ),
          );
          if (said == null) return both;
          return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            _groupSaidLine(context, said),
            both,
          ]);
        },
      ),
    );
  }

  /// Nothing gets out (phone-offline spec): one line in place of 「连不上，通了自动恢复」 that says both ways it may be (iOS
  /// cannot tell no network from no permission to use it), and the way to this app's settings.
  Widget _noNetwork(BuildContext context, TextStyle style, RappTokens t) {
    final go = _s.openNetSettings;
    return Padding(
      key: const Key('home-no-network'),
      padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
      child: Row(children: [
        Expanded(child: Text(context.phoneWords.homeNoNetwork, style: style.copyWith(color: t.muted))),
        if (go != null) ...[
          const SizedBox(width: 8),
          TextButton(key: const Key('home-net-settings'), onPressed: go, child: Text(context.commonWords.settings)),
        ],
      ]),
    );
  }

  /// What the terminal at [at] is marked (external-risk spec §3.3); null: nothing.
  RiskKind? _riskOf(({String device, String term})? at) => at == null ? null : riskOfTerm(_s, at.device, at.term);

  /// The model mark of a terminal's AI CLI on [device] (model-tier spec §4); null: none.
  ModelMarkInfo? _markOf(AiRun? ai, String? device) =>
      modelMarkOf(ai, policy: device == null ? null : _s.modelPolicyOf(device));

  /// The focus card: with reply buttons when it has any, else today's single button.
  Widget _focusCard(HomeItem card) {
    final reply = _replyOf(card);
    if (card.need case final n? when n.kind == NeedKind.hostCron) {
      Future<void> reject() async {
        _s.logNeedAct(n, 'reject');
        final why = await _s.rejectHostCron(n.device!, n.title!);
        if (why != null) _s.say(why);
      }

      // 批准 only where the whole command shows: the Host's settings (cron spec §12).
      void look() {
        _s.logNeedAct(n, 'look');
        openHostSettings(context, n.device!);
      }

      return PhoneCard(
        item: card,
        model: _markOf(card.ai, card.termAt?.device),
        risk: _riskOf(card.termAt),
        onOpen: look,
        onButton: null,
        actions: Row(children: [
          Expanded(child: PhoneButton(key: Key('phone-cron-reject-${n.target}'), label: context.phoneWords.homeCronReject, tall: true, onPressed: _offline ? null : reject)),
          const SizedBox(width: 8),
          Expanded(child: PhoneButton(key: Key('phone-cron-look-${n.target}'), label: context.phoneWords.homeCronLook, primary: true, tall: true, onPressed: _offline ? null : look)),
        ]),
      );
    }
    if (reply.kind == ReplyKind.none) {
      final suggest = card.need?.kind == NeedKind.hostSuggest ? card.need : null;
      return PhoneCard(
        item: card,
        model: _markOf(card.ai, card.termAt?.device),
        risk: _riskOf(card.termAt),
        // 「设置 Host ›」: a tap on the card.
        onOpen: suggest == null
            ? null
            : () {
                _s.logNeedAct(suggest, 'host');
                openHostSetUp(context, suggest.device!);
              },
        onButton: _buttonOf(card),
        onFiles: _filesOf(card),
      );
    }
    return PhoneCard(
      item: card,
      model: _markOf(card.ai, card.termAt?.device),
      risk: _riskOf(card.termAt),
      onFiles: _filesOf(card),
      // The review points are cut short: the text opens the session for the full plan.
      onOpen: reply.kind == ReplyKind.review ? () => _goLook(card) : null,
      onButton: _buttonOf(card),
      actions: ReplyActions(
        item: card,
        reply: reply,
        replies: _nav.replies,
        // Its 「要改」 / 「说一句」 are the wide bar at the bottom of the page (voice-bottom design).
        onGotIt: reply.kind == ReplyKind.done ? _buttonOf(card) : null,
        onGoLook: () => _goLook(card),
      ),
    );
  }

  /// What a tap on the files line does; null for a card of no terminal.
  VoidCallback? _filesOf(HomeItem card) {
    final at = card.termAt;
    if (at == null) return null;
    return () => showFilesSheet(context, state: _s, device: at.device, term: at.term, enter: _enterApp);
  }

  /// Into the app a file was opened with on its device, unless the person left this page meanwhile.
  void _enterApp(String key) {
    if (!mounted) return;
    setState(() => _nav.cameFrom = null);
    _enter.follow(key);
  }

  void _editIn(HomeItem item, String text) {
    final key = item.sessionKey;
    if (key == null) return;
    _nav.pendingDraft = (key: key, text: text);
    _goLook(item);
  }

  /// Each device's Host, a card across the top of the page, above what waits (host-card spec §4.3); right under it,
  /// one level in, the terminals it opened that work (card-groups spec).
  List<Widget> _hostCards(BuildContext context, HomeModel m, TextStyle style, RappTokens t) {
    final out = <Widget>[];
    final nowSec = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    var crewSeen = 0;
    for (final id in phoneHostCards(_s)) {
      final p = _s.hostPresenceOf(id)!, row = _s.hostRowOf(id)!;
      final key = '$id/${row.id}';
      out.add(Padding(
        padding: const EdgeInsets.only(top: 8),
        child: SizedBox(
          width: double.infinity,
          child: termRowCard(
            context,
            row,
            frameKey: Key('phone-host-$id'),
            host: hostLookOf(context, p, id, deviceName: _s.deviceName(id)),
            onTap: () {
              cardActed();
              _nav.enter(key);
            },
            now: _s.now(),
            policy: _s.modelPolicyOf(id),
            onAnswer: (keys) => _s.hub?.replyTerm(id, row.id, seq: row.ps?.seq, keys: keys),
            menu: (d) =>
                hostCardMenu(_s, id, detail: d, labels: hostLabels(_s, id, row), risk: riskAction(_s, id, row, offOnly: true)),
          ),
        ),
      ));
      for (final w in m.crew[id] ?? const <WorkRow>[]) {
        final row = _workRow(w, style, t, nowSec, key: Key('phone-crew-${termAtOf(w.id)?.device}/${termAtOf(w.id)?.term}'));
        out.add(crewSeen++ == 0 ? KeyedSubtree(key: _crewKey, child: row) : row);
      }
    }
    return out;
  }

  Widget _heading(String s, TextStyle style, RappTokens t) => Padding(
        padding: const EdgeInsets.only(top: 16, bottom: 4),
        child: Text(s, style: style.copyWith(color: t.muted)),
      );

  /// [by]: who opened the terminal, in words; [depth]: how many levels in it is, under the one that did.
  Widget _small(String program, String term, String device, String? key, TextStyle style, RappTokens t,
      {String? line,
      String? by,
      int depth = 0,
      Widget? tail,
      bool hostAgent = false,
      String? deviceId,
      Key? rowKey,
      ModelMarkInfo? model,
      RiskKind? risk}) {
    return InkWell(
      key: rowKey,
      onTap: key == null
          ? null
          : () {
              cardActed();
              _nav.enter(key);
            },
      child: Container(
        constraints: const BoxConstraints(minHeight: phoneTap),
        padding: EdgeInsets.only(left: termIndent * depth, top: 8, bottom: 8),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            TitleWithMarks(
              title: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                if (hostAgent) ...[HostBadge(deviceId: deviceId), const SizedBox(width: 6)],
                Flexible(
                  child: Text([program, term, device].where((x) => x.isNotEmpty).join(' · '), style: style.copyWith(color: t.text)),
                ),
              ]),
              risk: risk,
              model: model,
              line: style,
            ),
            if (line != null && line.isNotEmpty) Text(line, style: style.copyWith(color: t.muted)),
            if (by != null) Text(by, style: style.copyWith(color: t.muted)),
            ?tail,
          ],
        ),
      ),
    );
  }

  /// A working row: what works, how long, how far.
  Widget _workRow(WorkRow w, TextStyle style, RappTokens t, int nowSec, {Key? key}) =>
    _small(
            w.program,
            w.term,
            w.device,
            w.sessionKey,
            style,
            t,
            line: context.phoneWords.homeWorkedFor(_elapsed(context.phoneWords, nowSec - w.since, w.since)) +
                (w.progress == null ? '' : ' · ${w.progress!.round()}%'),
            by: w.by,
            depth: w.depth,
            hostAgent: w.hostAgent,
            deviceId: termAtOf(w.id)?.device,
            rowKey: key,
            model: _markOf(w.ai, termAtOf(w.id)?.device),
            risk: _riskOf(termAtOf(w.id)),
            tail: w.progress == null
                ? null
                : Padding(
                    padding: const EdgeInsets.only(top: 4),
                    // Paper: a black bar in a black frame on white (green on the black rule would not read).
                    child: t.eink
                        ? DecoratedBox(
                            decoration: BoxDecoration(border: t.frame(t.text)),
                            child: LinearProgressIndicator(value: w.progress! / 100, minHeight: 4, color: t.text, backgroundColor: t.bg),
                          )
                        : LinearProgressIndicator(
                            value: w.progress! / 100,
                            minHeight: 2,
                            color: t.on,
                            backgroundColor: t.line,
                          ),
                  ),
          );

  Widget _working(BuildContext context, HomeModel m, TextStyle style, RappTokens t) {
    final nowSec = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    final list = _allWorking ? m.working : m.working.take(_maxWorking).toList();
    final rest = m.working.length - list.length;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _heading(context.phoneWords.homeWorkingHeading, style, t),
        for (final w in list) _workRow(w, style, t, nowSec),
        if (rest > 0)
          InkWell(
            onTap: () => setState(() => _allWorking = true),
            child: Container(
              constraints: const BoxConstraints(minHeight: phoneTap),
              alignment: Alignment.centerLeft,
              child: Text(context.phoneWords.homeRestWorking(rest), style: style.copyWith(color: t.muted)),
            ),
          ),
      ],
    );
  }

  /// 画布 (canvas spec U17, plan C C14): one row for each project with a canvas; none, no section.
  Widget? _canvases(BuildContext context, TextStyle style, RappTokens t) {
    final all = _s.canvasIndex.withCanvases;
    if (all.isEmpty) return null;
    final list = _allCanvases || all.length <= _maxCanvases ? all : all.take(_maxCanvases).toList();
    final rest = all.length - list.length;
    final now = _s.now();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _heading(context.phoneWords.homeCanvases, style, t),
        for (final c in list) _canvasRow(context, c, now, style, t),
        if (rest > 0)
          InkWell(
            key: const Key('home-canvas-more'),
            onTap: () => setState(() => _allCanvases = true),
            child: Container(
              constraints: const BoxConstraints(minHeight: phoneTap),
              alignment: Alignment.centerLeft,
              child: Text(context.phoneWords.homeMoreCanvases(rest), style: style.copyWith(color: t.muted)),
            ),
          ),
      ],
    );
  }

  Widget _canvasRow(BuildContext context, CanvasSummary c, DateTime now, TextStyle style, RappTokens t) {
    final project = _s.projects.where((p) => p.id == c.project).firstOrNull?.name ?? c.project;
    return InkWell(
      key: Key('home-canvas-${c.project}'),
      onTap: () => unawaited(openCanvasPage(context, _s, c.project, drag: false, onEnter: _enterFromCanvas)),
      child: Container(
        constraints: const BoxConstraints(minHeight: phoneTap),
        padding: const EdgeInsets.symmetric(vertical: 6),
        child: Row(children: [
          Icon(Icons.dashboard_outlined, size: 18, color: t.muted),
          const SizedBox(width: 10),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              Text('$project · ${canvasName(c.canvases.first)}',
                  maxLines: 1, overflow: TextOverflow.ellipsis, style: style.copyWith(color: t.text)),
              Text(canvasReadyLine(c, now, words: context.phoneWords),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: style.copyWith(color: t.muted, fontSize: (style.fontSize ?? 14) - 2)),
            ]),
          ),
          Text('›', style: style.copyWith(color: t.muted)),
        ]),
      ),
    );
  }

  /// A working card on the canvas: the browser closes and its terminal opens, as from a row here (C3).
  void _enterFromCanvas(BuildContext page, String device, String term, String name) {
    closeBrowser(page);
    final key = '$device/$term';
    if (_enter.isOpen(key) && _s.currentKey == key) {
      _nav.enter(key);
      return;
    }
    unawaited(_s.openOrSwitch(device, term, name, tagCurrentProject: false));
    _enter.arm(device: device, key: key);
  }

  Widget _done(List<DoneRow> done, TextStyle style, RappTokens t) => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          _heading(context.phoneWords.homeDoneUnseenHeading, style, t),
          for (final d in done)
            _small(d.program, d.term, d.device, d.sessionKey, style, t,
                line: d.line,
                by: d.by,
                hostAgent: d.hostAgent,
                deviceId: termAtOf(d.id)?.device,
                model: _markOf(d.ai, termAtOf(d.id)?.device),
                risk: _riskOf(termAtOf(d.id))),
        ],
      );
}

String _elapsed(PhoneL10n w, int secs, int since) {
  if (since <= 0 || secs < 60) return w.homeUnderAMinute;
  if (secs < 3600) return w.homeMinutes(secs ~/ 60);
  return w.homeHours(secs ~/ 3600);
}

/// 「N 件等你」 with N in the attention colour (Bull's yellow, the accent elsewhere), wherever the language puts it.
TextSpan _waitingCount(String words, int n, TextStyle big, RappTokens t) {
  final at = words.indexOf('$n');
  if (at < 0) return TextSpan(text: words, style: big);
  final end = at + '$n'.length;
  return TextSpan(style: big, children: [
    if (at > 0) TextSpan(text: words.substring(0, at)),
    TextSpan(text: '$n', style: TextStyle(color: t.attention)),
    if (end < words.length) TextSpan(text: words.substring(end)),
  ]);
}
