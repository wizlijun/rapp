// 「需要你」: the top bar's count of what waits for the person (dropped sessions, dropped devices,
// terminals whose program asks) and the popover that lists all of it. A tap on a row goes there; the
// row's one button does its one thing, and ✕ ignores it until something new happens (needs-ignore spec). An AI quota
// is only a reminder, with no button; a CPU, memory or disk warning on a Mac has 「找原因」 (资源诊断, SF-261211-01 §11),
// the other load warnings none; ✕ on a load warning is for good (§12). The only thing
// that may come looking for the person is 等你 (§0), so nothing here opens by itself. 「已忽略 N」 at the bottom holds
// what was ignored.
import 'dart:async';

import 'package:flutter/material.dart';

import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import '../phone/replies.dart';
import '../phone/reply_model.dart';
import '../roundtable/knights_window.dart' show knightsWindow, openKnights;
import '../roundtable/roundtable_page.dart' show openRoundtable;
import 'components_page.dart' show componentsRoute, componentsSourceOf;
import 'command_fold.dart';
import 'controls.dart';
import 'corner_popover.dart';
import 'diag_sheet.dart' show openDiag;
import 'host_settings_page.dart' show hostSetUpWord, openHostSettings, openHostSetUp;
import 'lamp.dart';
import 'main_state.dart';
import 'other_fold.dart';
import 'tokens.dart';
import 'alert_marks.dart';

/// A load item 资源诊断 looks into (SF-261211-01 §11): CPU, memory, a disk.
bool diagnosable(String? item) => item == 'cpu' || item == 'mem' || (item?.startsWith('disk') ?? false);

class NeedsYouAnchor extends StatefulWidget {
  const NeedsYouAnchor({super.key, required this.state});

  final MainState state;

  @override
  State<NeedsYouAnchor> createState() => _NeedsYouAnchorState();
}

class _NeedsYouAnchorState extends State<NeedsYouAnchor> {
  MainState get _s => widget.state;

  /// The phone's reply controller: a question is answered once, and only while it is the one the row showed.
  late final _replies = PhoneReplies(_s);

  @override
  void dispose() {
    _replies.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: Listenable.merge([_s, _replies]),
      builder: (context, _) {
        final needs = _s.scopedNeeds;
        // On a phone, in a project or 自由区 with nothing waiting there, the bar stays calm: no button. A computer
        // always has it: its list starts with 「圆桌 ›」 (rt-entry).
        if (_s.phoneForm && _s.scope.filters && needs.isEmpty) return const SizedBox.shrink();
        return CornerPopover(
          open: _s.corner == Corner.needs,
          onClose: _s.closeCorner,
          scrimKey: const Key('needs-scrim'),
          popover: _NeedsList(state: _s, replies: _replies),
          child: _button(t, needs),
        );
      },
    );
  }

  Widget _button(RappTokens t, List<NeedItem> needs) {
    final n = needs.length;
    final sessions = needs.any((x) => x.kind == NeedKind.session);
    final terms = needs.any((x) => x.kind == NeedKind.terminal || x.kind == NeedKind.app);
    final lamp = sessions
        ? Lamp.disconnected
        : (terms ? Lamp.waiting : (n > 0 ? Lamp.offline : Lamp.active));
    final open = _s.corner == Corner.needs;
    final radius = BorderRadius.circular(t.r);
    final back = n == 0 ? null : rowBackdrop(lamp, t);
    final border = open ? t.select : (sessions || terms ? t.attention : (n > 0 ? t.line : Colors.transparent));
    // Paper: open is a solid black block, the lamp and the count white on it.
    final block = open && t.eink;
    // Bull: what waits is a solid yellow block with a bell, never the theme's red.
    final loud = t.alertShapes && (sessions || terms);
    return Semantics(
      button: true,
      selected: open,
      label: n == 0 ? context.uiMWords.needsYouCountNone : context.uiMWords.needsYouCount(n),
      excludeSemantics: true,
      onTap: () => _s.toggleCorner(Corner.needs),
      child: Material(
        type: MaterialType.transparency,
        child: InkWell(
          key: const Key('needs-you'),
          onTap: () => _s.toggleCorner(Corner.needs),
          borderRadius: radius,
          child: Container(
            width: 48, // fixed: the bar reserves exactly this; a long count scales down instead of growing
            constraints: const BoxConstraints(minHeight: 48),
            decoration: BoxDecoration(color: block ? t.pickFill : (loud ? t.attention : null), borderRadius: radius, border: t.frame(border)),
            child: ClipRRect(
              borderRadius: radius,
              child: DecoratedBox(
                decoration: (loud ? null : back) ?? const BoxDecoration(),
                child: Container(
                  constraints: BoxConstraints(minHeight: 48 - 2 * t.stroke),
                  padding: const EdgeInsets.symmetric(horizontal: 4),
                  alignment: Alignment.center,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      if (block)
                        ColorFiltered(colorFilter: ColorFilter.mode(t.pickInk, BlendMode.srcIn), child: StatusLamp(lamp))
                      else if (loud)
                        Icon(alertNeedsIcon, key: const Key('needs-bell'), size: 16, color: t.attentionInk)
                      else
                        StatusLamp(lamp),
                      if (n > 0) ...[
                        const SizedBox(width: 6),
                        Flexible(
                          child: FittedBox(
                            fit: BoxFit.scaleDown,
                            child: Text(
                              '$n',
                              key: const Key('needs-count'),
                              style: TextStyle(
                                fontFamily: t.mono,
                                fontFamilyFallback: t.monoFallback,
                                fontWeight: loud ? FontWeight.w700 : FontWeight.w600,
                                color: block ? t.pickInk : (loud ? t.attentionInk : t.text),
                                shadows: loud ? const [] : null,
                              ),
                            ),
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _NeedsList extends StatelessWidget {
  const _NeedsList({required this.state, required this.replies});
  final MainState state;
  final PhoneReplies replies;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final needs = state.scopedNeeds;
    final outside = state.outsideNeeds;
    final quiet = state.quietNeeds;
    final fold = OtherFold(
      key: const ValueKey('other-fold-needs-widget'),
      foldKey: 'other-fold-needs',
      count: outside.length,
      waiting: true,
      resetToken: state.scopeEpoch,
      children: [for (final n in outside) _row(context, t, n)],
    );
    // What 忽略 or 这类以后不提醒 put aside (needs-ignore spec §4): folded, not counted.
    final ignored = OtherFold(
      key: const ValueKey('quiet-fold-needs-widget'),
      foldKey: 'needs-quiet-fold',
      count: quiet.length,
      label: context.uiMWords.needsYouIgnoredCount(quiet.length),
      resetToken: state.scopeEpoch,
      onToggle: state.logNeedsFold,
      children: [for (final n in quiet) _quietRow(context, t, n)],
    );
    // 「圆桌 ›」 first, on a computer whatever waits (rt-entry); the phone's round table is in its chat list.
    final table = state.phoneForm ? null : _roundtable(context, t);
    // 「圆桌骑士 ›」 above it on a computer: the round table's own window (rt-mac-pack spec §4).
    final knights = state.phoneForm || !knightsWindow.supported ? null : _knights(context, t);
    if (needs.isEmpty) {
      return SingleChildScrollView(
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          ?knights,
          ?table,
          Container(
            constraints: const BoxConstraints(minHeight: 48),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
            child: Row(children: [
              const StatusLamp(Lamp.active),
              const SizedBox(width: 8),
              Expanded(child: Text(context.uiMWords.needsYouNothing, style: TextStyle(color: t.muted))),
            ]),
          ),
          if (outside.isNotEmpty) fold,
          ignored,
        ]),
      );
    }
    return SingleChildScrollView(
      padding: const EdgeInsets.symmetric(vertical: 6),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ?knights,
          ?table,
          for (final n in needs) _row(context, t, n),
          fold,
          ignored,
        ],
      ),
    );
  }

  /// 「圆桌 ›」: the round table over the window; the list closes first.
  Widget _roundtable(BuildContext c, RappTokens t) {
    final word = c.chatWords.rtTitle;
    return Semantics(
      button: true,
      label: word,
      excludeSemantics: true,
      onTap: () => _openRoundtable(c),
      child: Material(
        type: MaterialType.transparency,
        child: InkWell(
          key: const Key('needs-roundtable'),
          onTap: () => _openRoundtable(c),
          child: Container(
            constraints: const BoxConstraints(minHeight: 48),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
            decoration: BoxDecoration(border: Border(bottom: t.side(t.line))),
            alignment: Alignment.centerLeft,
            child: Text('$word ›', style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
          ),
        ),
      ),
    );
  }

  /// 「圆桌骑士 ›」: the round table's own window, in front of rApp; the list closes first.
  Widget _knights(BuildContext c, RappTokens t) {
    final word = c.chatWords.charTable;
    return Semantics(
      button: true,
      label: word,
      excludeSemantics: true,
      onTap: () => _openKnights(c),
      child: Material(
        type: MaterialType.transparency,
        child: InkWell(
          key: const Key('needs-knights'),
          onTap: () => _openKnights(c),
          child: Container(
            constraints: const BoxConstraints(minHeight: 48),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
            decoration: BoxDecoration(border: Border(bottom: t.side(t.line))),
            alignment: Alignment.centerLeft,
            child: Text('$word ›', style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
          ),
        ),
      ),
    );
  }

  void _openKnights(BuildContext c) {
    final nav = Navigator.of(c);
    state.closeCorner();
    unawaited(openKnights(nav.context));
  }

  void _openRoundtable(BuildContext c) {
    final nav = Navigator.of(c);
    state.closeCorner();
    unawaited(openRoundtable(nav.context, state));
  }

  /// One row: its sentence, at most one button, and ✕ (needs-ignore spec §7). A tap on the row goes there.
  Widget _row(BuildContext c, RappTokens t, NeedItem n) {
    final w = c.uiMWords;
    final where = switch (n.kind) {
      NeedKind.device || NeedKind.resource => w.needsYouShowDevice,
      NeedKind.component => w.needsYouOpenComponents,
      NeedKind.aiUsage => w.needsYouSeeOverview,
      NeedKind.hostSuggest => hostSetUpWord,
      NeedKind.hostCron => w.needsYouOpenHostSettings,
      NeedKind.pairedNew => w.needsYouChangePassword,
      _ => w.needsYouGoToSession,
    };
    final go = switch (n.kind) {
      NeedKind.component => () => _components(c),
      NeedKind.hostSuggest => () => _setUpHost(c, n),
      NeedKind.hostCron => () => _hostSettings(c, n),
      _ => () => state.goToNeed(n),
    };
    final grey = n.greyWord;
    final text = grey != null ? '${n.text} · $grey' : n.text;
    final button = grey != null ? null : _button(c, n, go);
    final answers = grey != null ? null : _answers(c, t, n);
    return Material(
      type: MaterialType.transparency,
      child: InkWell(
        key: Key('need-row-${n.target}'),
        onTap: grey != null
            ? null
            : () {
                state.logNeedAct(n, 'go');
                go();
              },
        child: Container(
          constraints: const BoxConstraints(minHeight: 48),
          padding: const EdgeInsets.fromLTRB(16, 4, 4, 4),
          child: Row(children: [
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
                Semantics(
                  container: true,
                  button: grey == null,
                  label: w.needsYouRowLabel(n.text, grey ?? where),
                  excludeSemantics: true,
                  onTap: grey != null
                      ? null
                      : () {
                          state.logNeedAct(n, 'go');
                          go();
                        },
                  // Why an AI CLI did not start ends with the command to type instead: whole.
                  child: Text(text,
                      maxLines: n.kind == NeedKind.modelStop ? 6 : 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: grey != null ? t.muted : t.text)),
                ),
                if (n.raw case final raw?) CommandFold(key: Key('need-raw-${n.target}'), label: w.needsYouShowOriginal, command: raw, fontSize: t.textSize - 1),
                ?answers,
              ]),
            ),
            if (button != null) ...[const SizedBox(width: 8), button],
            _ignore(c, t, n),
          ]),
        ),
      ),
    );
  }

  /// The row's one button: what to do about it, or null when there is nothing better than going there.
  Widget? _button(BuildContext c, NeedItem n, VoidCallback go) {
    VoidCallback act(String action, VoidCallback f) => () {
          state.logNeedAct(n, action);
          f();
        };
    final w = c.uiMWords;
    switch (n.kind) {
      case NeedKind.hostSuggest:
        return Row(mainAxisSize: MainAxisSize.min, children: [
          RappButton.secondary(
              key: Key('need-nothanks-${n.target}'), label: w.needsYouNoThanks, onPressed: act('nothanks', () => state.ignoreNeed(n, via: 'x'))),
          const SizedBox(width: 8),
          RappButton.accent(key: Key('need-host-${n.target}'), label: '$hostSetUpWord ›', onPressed: act('host', go)),
        ]);
      case NeedKind.hostCron:
        // 批准 only where the whole command shows: the Host's settings (cron spec §12).
        return Row(mainAxisSize: MainAxisSize.min, children: [
          RappButton.secondary(key: Key('need-cron-reject-${n.target}'), label: w.needsYouReject, onPressed: act('reject', () => _reject(n))),
          const SizedBox(width: 8),
          RappButton.accent(key: Key('need-cron-look-${n.target}'), label: w.needsYouTakeLook, onPressed: act('look', go)),
        ]);
      case NeedKind.component:
        return RappButton.secondary(key: const Key('need-components'), label: w.needsYouTakeLook, onPressed: act('components', go));
      // A device let in on the password (SF-261213-31 ①): 「改密码」 opens 「本机」; ✕ when it is one the person added.
      case NeedKind.pairedNew:
        return RappButton.secondary(key: Key('need-password-${n.target}'), label: w.needsYouChangePassword, onPressed: act('password', go));
      // A terminal whose AI CLI did not start (model tier spec §3): going there is where the model is named.
      case NeedKind.terminal || NeedKind.modelStop:
        return RappButton.accent(
          key: Key('need-open-${n.target}'),
          label: w.needsYouOpen,
          onPressed: state.hubUsable
              ? act('open', () {
                  state.openOrSwitch(n.device!, n.target, n.title!);
                  state.closeCorner();
                })
              : null,
        );
      case NeedKind.app:
        return RappButton.secondary(
            key: Key('need-look-${n.target}'), label: w.needsYouLook, onPressed: act('look', () => state.goToNeed(n)));
      // A kept terminal its device stopped opening again (kept-restart spec §5): 「恢复」 opens it again by hand.
      case NeedKind.keptStop:
        return RappButton.accent(
            key: Key('need-restore-${n.target}'), label: w.needsYouReopen, onPressed: state.hubUsable ? act('restore', go) : null);
      case NeedKind.session:
        return RappButton.accent(
          key: Key('need-reconnect-${n.target}'),
          label: n.reconnectWord,
          onPressed: state.hubUsable
              ? act(n.password ? 'password' : 'reconnect', () {
                  state.reconnect(n.target);
                  state.closeCorner();
                })
              : null,
        );
      case NeedKind.device:
        return RappButton.secondary(
            key: Key('need-show-${n.target}'), label: w.needsYouView, onPressed: act('show', () => state.showDevice(n.target)));
      // CPU, memory or a disk on a Mac: 「找原因」 opens 资源诊断 (SF-261211-01 §11). The rest only remind: what to do
      // about it, and on which device, is the person's call (needs-ignore spec §12).
      case NeedKind.resource:
        final device = n.device;
        if (device == null || !diagnosable(n.title) || !state.canDiagnose(device)) return null;
        return RappButton.secondary(
            key: Key('need-diag-${n.target}'), label: w.needsYouFindCause, onPressed: act('diag', () => _diagnose(c, device)));
      // A tier reminder (model tier spec §6) holds nothing back either: the row goes to its terminal.
      case NeedKind.aiUsage || NeedKind.modelTier:
        return null;
    }
  }

  /// Under a terminal row's sentence: what is asked (the command, a warning, the program's note) and 「允许这一次」
  /// and 「拒绝」, with the phone's keys (answer-in-place spec §2); null when the phone would give neither. A risky yes
  /// takes a second press. Sent through the phone's reply controller: once per question, never to a newer one; its
  /// word stands in for the buttons until the question moves.
  Widget? _answers(BuildContext c, RappTokens t, NeedItem n) {
    if (n.kind != NeedKind.terminal) return null;
    final reply = _replyOf(n);
    final allow = reply.allow, deny = reply.deny, target = reply.target;
    if (reply.kind != ReplyKind.approve || target == null || (allow == null && deny == null)) return null;
    final id = 'term\n${target.device}\n${target.term}';
    VoidCallback? send(String action, List<String> keys, String word) => !state.hubUsable
        ? null
        : () {
            state.logNeedAct(n, action);
            unawaited(replies.keys(id, target, reply.seq, keys, doneWord: word));
          };
    final small = TextStyle(color: t.muted, fontSize: t.textSize - 1);
    final risk = reply.risk;
    final w = c.uiMWords;
    final riskLine = risk == null ? null : w.needsYouRiskLine(risk.word, risk.why);
    // The card's own 「永远要问：…」 line says what [riskLine] says: shown once.
    final riskNote = risk == null ? null : uiMNow.cardAlwaysAsk(risk.why);
    final quote = reply.quote;
    final outcome = replies.outcomeOf(id);
    final Widget act;
    if (outcome != null) {
      act = Text(outcome.word,
          key: Key('need-replied-${n.target}'),
          style: TextStyle(color: outcome.failed ? t.warn : t.text, fontWeight: FontWeight.w600));
    } else {
      final yes = allow == null ? null : send('allow', allow, w.needsYouAllowed);
      final yesWord = reply.allowWord ?? (reply.lasting ? w.needsYouAllow : c.commonWords.allowOnce);
      act = Wrap(spacing: 8, runSpacing: 4, children: [
        if (allow != null)
          risk != null
              ? KeyedSubtree(
                  key: Key('need-allow-${n.target}'),
                  // A new question is a new, unarmed button: a press armed for the last one does not carry over.
                  child: ConfirmButton(key: ValueKey(('need-confirm', id, reply.seq)), label: yesWord, onConfirmed: yes))
              : RappButton.accent(key: Key('need-allow-${n.target}'), label: yesWord, onPressed: yes),
        // The same, and this kind from then on (approve-tier spec §3.9): only beside a plain yes.
        if (allow != null && risk == null)
          for (final b in reply.tiers)
            RappButton.secondary(key: Key('need-tier-${n.target}-${b.keys.first}'), label: b.label, onPressed: send('allow', b.keys, b.word)),
        if (deny != null)
          RappButton.secondary(key: Key('need-deny-${n.target}'), label: c.commonWords.deny, onPressed: send('deny', deny, w.needsYouDenied)),
      ]);
    }
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
      if (reply.plain case final plain? when reply.fold == null) Text(plain, style: small),
      // What 「允许」 allows: to its end when the card says so, whatever the sentence above cut off.
      if (quote != null && quote.trim().isNotEmpty)
        Text(quote,
            maxLines: reply.quoteAll ? null : 3,
            overflow: reply.quoteAll ? null : TextOverflow.ellipsis,
            style: t.monoOf(TextStyle(color: t.text, fontSize: t.textSize - 1))),
      if (riskLine != null) Builder(builder: (c) => alertText(c, riskLine, style: TextStyle(fontSize: t.textSize - 1))),
      for (final l in (reply.note ?? '').split('\n'))
        if (l.isNotEmpty && l != riskLine && l != riskNote) Text(l, maxLines: 2, overflow: TextOverflow.ellipsis, style: small),
      if (reply.fold case final f?)
        CommandFold(
            key: ValueKey(('command-fold', id, reply.seq)),
            command: f.command, open: f.open, more: f.more, fontSize: t.textSize - 1),
      Padding(padding: const EdgeInsets.only(top: 4), child: act),
    ]);
  }

  /// The phone's buttons for terminal row [n] (answer-in-place spec §2): only while its device lists it, and the
  /// device answers without a view (this machine's own always does).
  CardReply _replyOf(NeedItem n) {
    final device = n.device;
    final row = state.hub?.termLists[device]?.terms.where((r) => r.id == n.target).firstOrNull;
    if (device == null || row == null || row.ps?.state != 'blocked') return const CardReply.none();
    final reply = deviceCanReply(state.probes, device) || device == state.monitor?.status?.id;
    return replyOfRow(ReplyTarget(device, n.target), row, deviceReply: reply);
  }

  /// ✕: 忽略这一条 (needs-ignore spec §4); for a load row, for good (§12).
  Widget _ignore(BuildContext c, RappTokens t, NeedItem n) {
    final side = touchPlatform(Theme.of(c).platform) ? 44.0 : 32.0;
    return Semantics(
      button: true,
      label: c.uiMWords.needsYouIgnore,
      excludeSemantics: true,
      onTap: () => state.ignoreNeed(n),
      child: Tooltip(
        message: c.uiMWords.needsYouIgnore,
        child: InkWell(
          key: Key('need-ignore-${n.target}'),
          customBorder: const CircleBorder(),
          onTap: () => state.ignoreNeed(n),
          child: SizedBox(width: side, height: side, child: Icon(Icons.close, size: 16, color: t.muted)),
        ),
      ),
    );
  }

  /// A row in 「已忽略」: its sentence, then 这类以后不提醒 (or that it already is) and 恢复.
  Widget _quietRow(BuildContext c, RappTokens t, NeedItem n) {
    final w = c.uiMWords;
    final muted = state.needMuted(n);
    return Container(
      key: Key('need-quiet-${n.target}'),
      constraints: const BoxConstraints(minHeight: 48),
      padding: const EdgeInsets.fromLTRB(16, 4, 8, 4),
      child: Row(children: [
        Expanded(child: Text(n.text, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: t.muted))),
        const SizedBox(width: 8),
        if (muted)
          Text(w.needsYouMuted, key: Key('need-muted-${n.target}'), style: TextStyle(color: t.muted, fontSize: t.textSize - 1))
        else
          RappButton.quiet(key: Key('need-mute-${n.target}'), label: w.needsYouMute, onPressed: () => state.muteNeed(n)),
        const SizedBox(width: 4),
        RappButton.secondary(key: Key('need-restore-${n.target}'), label: w.needsYouRestore, onPressed: () => state.restoreNeed(n)),
      ]),
    );
  }

  /// 「不要」 of a command job that waits (cron spec §10); what came of it is said on the screen under it.
  Future<void> _reject(NeedItem n) async {
    final why = await state.rejectHostCron(n.device!, n.title!);
    if (why != null) state.say(why);
  }

  /// 资源诊断 for [device], on the screen under the popover.
  void _diagnose(BuildContext c, String device) {
    final nav = Navigator.of(c);
    state.closeCorner();
    openDiag(nav.context, state, device);
  }

  /// The Host's settings, where its jobs are listed.
  void _hostSettings(BuildContext c, NeedItem n) {
    final nav = Navigator.of(c);
    state.closeCorner();
    openHostSettings(nav.context, n.device!);
  }

  /// 「设置 Host ›」: 上岗 for the device, on the screen under the popover, then its settings.
  void _setUpHost(BuildContext c, NeedItem n) {
    final nav = Navigator.of(c);
    state.closeCorner();
    openHostSetUp(nav.context, n.device!);
  }

  /// 本机's 组件 page, over everything; the popover closes first.

  void _components(BuildContext c) {
    final source = componentsSourceOf(state, null);
    final nav = Navigator.of(c);
    state.closeCorner();
    if (source != null) nav.push(componentsRoute(source));
  }
}
