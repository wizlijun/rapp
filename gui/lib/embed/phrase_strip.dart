// 常用语条, the 快捷区 first row (phrases spec §2, §5; quick-row spec §5): the starred items, or every item by use
// count, then 「命令▾」「常用语▾」 pinned at its right (cmd-menu design). A tap sends ([sendPhrase], [sendStripCmd]) and
// counts a use; a long press gives 放进输入框再改 / 编辑 / 打星 / 移到最前 / 删除. Like the keys, nothing here takes the
// focus.
import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../l10n/embed/embed_words.dart';
import '../l10n/words.dart';
import '../pages/cmds_page.dart';
import '../pages/phrases_page.dart';
import '../quick/quick_row.dart';
import '../quick/quick_usage.dart';
import '../ui/controls.dart';
import '../ui/main_state.dart';
import '../ui/star_button.dart';
import '../ui/tokens.dart';
import 'composer_plus.dart';
import 'phrase_send.dart';
import 'input_metrics.dart';
import 'phrases.dart';
import 'remote_session.dart';
import 'session_port.dart';
import 'strip_cmds.dart';
import 'strip_tools.dart';
import '../ui/popup_motion.dart';

/// What a command says in 命令▾ when no AI tool it knows is in front.
String get noToolHint => embedNow.phraseStripNoTool;

/// The strip's words for a refused use ([o] not sent or put); null when there is nothing to say (a command with no
/// AI tool in front says nothing here: its menu row says [noToolHint]).
String? stripWhyNot(PhraseOutcome o, {AgentTool? tool}) {
  if (o == PhraseOutcome.missing && tool == null) return null;
  return stripHint(o, tool: tool);
}

/// One use of [it] for [session]: a 常用语 goes as [sendPhrase] has it, a 命令 as [sendStripCmd] (missing when no AI
/// tool in front has it). A sent or put one counts a use; a sent one gives a light tap. The strip, its menus and the
/// phone's 「⋯」 share it.
PhraseOutcome useStripItem(
    {required MainState state, required RemoteSession session, required SessionPort port, required StripItem it}) {
  final PhraseOutcome o;
  if (it is StripCmd) {
    final tool = state.stripToolOf(session);
    if (tool == null || actionFor(it, tool) == null) return PhraseOutcome.missing;
    o = sendStripCmd(state: state, session: session, port: port, c: it, tool: tool);
  } else {
    o = sendPhrase(state: state, session: session, port: port, p: it as Phrase);
  }
  if (o == PhraseOutcome.sent || o == PhraseOutcome.put) state.recordUse(refOf(it));
  if (o == PhraseOutcome.sent) unawaited(HapticFeedback.lightImpact());
  return o;
}

/// 「命令▾」 ([cmds]: every command) or 「常用语▾」 (every phrase), in list order with stars, then 设置… for that kind's page.
/// A tap uses the item through [use] (default [useStripItem]) and closes the sheet; a refused one says why on its row
/// and the sheet stays; a star only stars. [top] stands above the title (the phone's 「⋯」 puts Esc and ⌃C there) and
/// [title] replaces it. The strip's two menus and the phone's 「⋯」 are this one sheet.
Future<void> showStripMenu(
BuildContext context, {
required MainState state,
required RemoteSession session,
required SessionPort port,
required bool cmds,
PhraseOutcome Function(StripItem it)? use,
Widget Function(BuildContext sheet)? top,
String? title,
}) {
final go = use ?? (it) => useStripItem(state: state, session: session, port: port, it: it);
  // The row last refused, and why; kept across the sheet's rebuilds.
  (String, String)? said;
  return showModalBottomSheet<void>(
    context: context,
    sheetAnimationStyle: popupMotion(context),
    isScrollControlled: true,
    backgroundColor: RappTokens.of(context).bg,
    builder: (sheet) => StatefulBuilder(
      builder: (sheet, setSheet) => ListenableBuilder(
        listenable: state,
        builder: (sheet, _) {
          final t = RappTokens.of(sheet);
          final q = state.quick;
          final tool = state.stripToolOf(session);

          void use(String ref, PhraseOutcome Function() go) {
            final o = go();
            if (o == PhraseOutcome.sent || o == PhraseOutcome.put) {
              Navigator.of(sheet).pop();
              return;
            }
            final h = stripWhyNot(o, tool: tool);
            setSheet(() => said = h == null ? null : (ref, h));
          }

          Widget row({
            required Key key,
            required Key starKey,
            required String ref,
            required String title,
            bool put = false,
            bool grey = false,
            required VoidCallback onTap,
          }) {
            final starred = q.stars.contains(ref);
            final hint = said?.$1 == ref ? said!.$2 : null;
            // Paper draws nothing see-through: a grey row is muted words instead of faded.
            final tile = ListTile(
              key: key,
              title: Text(title, style: TextStyle(color: grey && t.eink ? t.muted : t.text)),
              subtitle: hint == null
                  ? null
                  : Text(hint, key: const Key('menu-hint'), style: TextStyle(color: t.muted, fontSize: 13)),
              trailing: Row(mainAxisSize: MainAxisSize.min, children: [
                if (put) Icon(Icons.keyboard_return, color: t.muted, size: 18),
                StarButton(key: starKey, starred: starred, onPressed: () => state.toggleStar(ref)),
              ]),
              onTap: onTap,
            );
            return grey && !t.eink ? Opacity(opacity: .4, child: tile) : tile;
          }

          final rows = [
            for (final (i, it) in q.phrases.indexed)
              if (cmds && it is StripCmd && tool == null)
                // No AI tool in front: the command is there but grey, a tap says why (spec §5.4).
                row(
                  key: Key('menu-p-$i'),
                  starKey: Key('menu-star-p-$i'),
                  ref: refOf(it),
                  title: it.labelOf(),
                  grey: true,
                  onTap: () => setSheet(() => said = (refOf(it), noToolHint)),
                )
              else if (cmds && it is StripCmd)
                row(
                  key: Key('menu-p-$i'),
                  starKey: Key('menu-star-p-$i'),
                  ref: refOf(it),
                  title: it.labelOf(),
                  grey: actionFor(it, tool!) == null,
                  onTap: () => use(refOf(it), () => go(it)),
                )
              else if (!cmds && it is Phrase)
                row(
                  key: Key('menu-p-$i'),
                  starKey: Key('menu-star-p-$i'),
                  ref: refOf(it),
                  title: it.text,
                  put: it.put,
                  onTap: () => use(refOf(it), () => go(it)),
                ),
          ];
          return SafeArea(
            child: ConstrainedBox(
              constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(sheet).height * .6),
              child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                ?top?.call(sheet),
                Padding(
                  padding: const EdgeInsets.fromLTRB(16, 12, 8, 4),
                  child: Text(title ?? (cmds ? sheet.embedWords.phraseStripCommands : sheet.embedWords.phraseStripPhrases),
                      style: TextStyle(color: t.text, fontSize: t.textSize + 2)),
                ),
                Flexible(
                  child: ListView(shrinkWrap: true, children: [
                    ...rows,
                    ListTile(
                      key: const Key('menu-settings'),
                      title: Text(sheet.embedWords.phraseStripSettings, style: TextStyle(color: t.text)),
                      onTap: () {
                        Navigator.of(sheet).pop();
                        if (cmds) {
                          openCmdsPage(context, state);
                        } else {
                          openPhrasesPage(context, state);
                        }
                      },
                    ),
                  ]),
                ),
              ]),
            ),
          );
        },
      ),
    ),
  );
}

class PhraseStrip extends StatefulWidget {
  const PhraseStrip({super.key, required this.state, required this.session, required this.port});

  final MainState state;
  final RemoteSession session;
  final SessionPort port;

  @override
  State<PhraseStrip> createState() => _PhraseStripState();
}

/// Which of the two menus a sheet lists.
enum _Kind { cmds, phrases }

class _PhraseStripState extends State<PhraseStrip> {
  /// The ref (`p:<id>`) of the chip that just went, shown with ✓ for [phraseTickTime].
  String? _ticked;
  String? _hint;
  Timer? _tickTimer, _hintTimer;

  /// The row's order, worked out once per (session, stars, phrases `at`) (Ruling 9): counts going up while in use do
  /// not reshuffle it.
  List<String>? _order;
  Object? _orderSid;
  List<String> _orderStars = const [];
  int _orderPhrasesAt = -1;

  @override
  void didUpdateWidget(PhraseStrip old) {
    super.didUpdateWidget(old);
    if (old.session != widget.session) _order = null;
  }

  @override
  void dispose() {
    _tickTimer?.cancel();
    _hintTimer?.cancel();
    super.dispose();
  }

  AgentTool? get _tool => widget.state.stripToolOf(widget.session);

  /// The refs in row order (all of them; whether one may show here is the caller's business).
  List<String> _rowOrder() {
    final q = widget.state.quick;
    final pAt = q.atOf('phrases');
    if (_order == null ||
        _orderSid != widget.session.sid ||
        !listEquals(_orderStars, q.stars) ||
        _orderPhrasesAt != pAt) {
      _orderSid = widget.session.sid;
      _orderStars = List.of(q.stars);
      _orderPhrasesAt = pAt;
      _order = quickRowOrder(
        refs: [for (final it in q.phrases) refOf(it)],
        stars: q.stars,
        totals: usageTotals([q.usage, ...q.others.values], DateTime.now()),
      );
    }
    return _order!;
  }

  /// One tap on [it] ([ref] its ref): a sent one ticks; a refused one says why, unless [say] is false (a menu sheet
  /// tells the refusal itself).
  PhraseOutcome _use(StripItem it, String ref, {bool say = true}) {
    final tool = _tool;
    final o = useStripItem(state: widget.state, session: widget.session, port: widget.port, it: it);
    if (!mounted) return o;
    switch (o) {
      case PhraseOutcome.sent:
        _tickTimer?.cancel();
        setState(() => _ticked = ref);
        _tickTimer = Timer(phraseTickTime, () {
          if (mounted) setState(() => _ticked = null);
        });
      case PhraseOutcome.offline || PhraseOutcome.busy || PhraseOutcome.missing:
        final h = say ? stripWhyNot(o, tool: tool) : null;
        if (h != null) _say(h);
      case PhraseOutcome.put || PhraseOutcome.tooSoon:
        break;
    }
    return o;
  }

  void _say(String hint) {
    _hintTimer?.cancel();
    setState(() => _hint = hint);
    _hintTimer = Timer(phraseHintTime, () {
      if (mounted) setState(() => _hint = null);
    });
  }

  RappMenuItem<String> _starItem(String ref) => RappMenuItem(
      value: 'star', key: const Key('phrase-menu-star'), label: widget.state.quick.stars.contains(ref) ? context.embedWords.phraseStripUnstar : context.embedWords.phraseStripStar);

  /// The long-press menu of the [i]th item of the 常用语 doc.
  Future<void> _menu(int i, Offset at) async {
    final all = widget.state.quick.phrases;
    if (i >= all.length) return;
    final item = all[i];
    final ref = refOf(item);
    final pick = await showRappMenu<String>(context, position: menuAt(context, at), items: [
      if (item is Phrase) RappMenuItem(value: 'put', key: const Key('phrase-menu-put'), label: context.embedWords.phraseStripPut),
      RappMenuItem(value: 'edit', key: const Key('phrase-menu-edit'), label: context.embedWords.phraseStripEdit),
      _starItem(ref),
      if (widget.state.quick.stars.contains(ref))
        RappMenuItem(value: 'first', key: const Key('phrase-menu-first'), label: context.embedWords.phraseStripMoveFirst),
      RappMenuItem(value: 'delete', key: const Key('phrase-menu-delete'), label: context.embedWords.phraseStripDelete),
    ]);
    if (!mounted || pick == null) return;
    final l = List.of(widget.state.quick.phrases);
    final at0 = l.indexOf(item);
    if (at0 < 0) return; // changed meanwhile
    switch (pick) {
      case 'put':
        if (item is Phrase) putIntoComposer(widget.session, item.text);
      case 'edit':
        final StripItem? e =
            item is StripCmd ? await editStripCmd(context, c: item) : await editPhrase(context, p: item as Phrase);
        if (e == null) return;
        final now = List.of(widget.state.quick.phrases);
        final j = now.indexOf(item);
        if (j >= 0) widget.state.setStripItems(now..[j] = e);
      case 'star':
        widget.state.toggleStar(ref);
      case 'first':
        widget.state.starFirst(ref);
      case 'delete':
        widget.state.setStripItems(l..removeAt(at0));
    }
  }

  Future<void> _sheet(_Kind kind) => showStripMenu(context,
      state: widget.state,
      session: widget.session,
      port: widget.port,
      cmds: kind == _Kind.cmds,
      use: (it) => _use(it, refOf(it), say: false));

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final m = InputMetrics.of(context);
    return ListenableBuilder(
      listenable: Listenable.merge([widget.state, widget.session.composer]),
      builder: (context, _) {
        final blocked = phraseBlock(widget.state, widget.session) != null;
        final hint = _hint;
        final label13 = TextStyle(fontSize: 13, color: t.text);
        // The narrowest a chip gets: three characters in its own font, so 「用量」 is as easy to hit as 「搜历史」. A sample
        // to measure, the same in every language: not shown.
        final minLabel = (TextPainter(
          text: TextSpan(text: '常用语', style: DefaultTextStyle.of(context).style.merge(label13)),
          textDirection: TextDirection.ltr,
          textScaler: MediaQuery.textScalerOf(context),
        )..layout())
            .width;
        Widget chip(Key key, String label, {required VoidCallback onTap, GestureLongPressStartCallback? onLong,
            bool ticked = false, bool put = false, bool cmd = false, bool grey = false}) {
          // Paper: nothing see-through; ticked is a solid black block with white words, grey is muted words.
          final paper = t.eink;
          final color = paper
              ? (ticked ? t.pickFill : (grey ? t.muted : (cmd ? t.accent : t.line)))
              : (ticked ? t.on : (cmd ? t.accent : t.line));
          final ink = paper ? (ticked ? t.pickInk : (grey ? t.muted : t.text)) : null;
          Widget c = Padding(
            padding: EdgeInsets.only(right: stripGapOf(m)),
            child: GestureDetector(
              key: key,
              behavior: HitTestBehavior.opaque,
              onTap: onTap,
              onLongPressStart: onLong,
              child: Container(
                height: m.chip,
                constraints: BoxConstraints(minWidth: minLabel + 2 * (10 + 1)), // padding + border
                padding: const EdgeInsets.symmetric(horizontal: 10),
                alignment: Alignment.center,
                decoration: BoxDecoration(
                  color: paper
                      ? (ticked ? t.pickFill : t.raise.first)
                      : (ticked ? Color.alphaBlend(t.on.withValues(alpha: .18), t.raise.first) : t.raise.first),
                  borderRadius: BorderRadius.circular(m.chip / 2),
                  border: Border.all(color: color, width: ticked ? 2 : t.stroke),
                ),
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  if (ticked) ...[Icon(Icons.check, size: 14, color: ink ?? t.on), const SizedBox(width: 3)],
                  Text(label, maxLines: 1, textAlign: TextAlign.center, style: ink == null ? label13 : label13.copyWith(color: ink)),
                  if (put) ...[
                    const SizedBox(width: 3),
                    Icon(Icons.keyboard_return, size: 12, color: paper && ticked ? t.pickInk : t.muted),
                  ],
                ]),
              ),
            ),
          );
          if (grey && !paper) c = Opacity(opacity: .4, child: c);
          return cmd ? Semantics(label: context.embedWords.phraseStripCommandSpoken(label), button: true, excludeSemantics: true, child: c) : c;
        }

        final tool = _tool;
        final q = widget.state.quick;
        // Refs to items: a phrase or command by its index in the doc (the chip's key).
        final phraseAt = <String, int>{};
        for (final (i, it) in q.phrases.indexed) {
          phraseAt.putIfAbsent(refOf(it), () => i);
        }
        final chips = <Widget>[];
        for (final ref in _rowOrder()) {
          final i = phraseAt[ref];
          if (i != null) {
            final it = q.phrases[i];
            if (it case final StripCmd c) {
              if (tool == null) continue;
              chips.add(chip(Key('phrase-$i'), c.labelOf(),
                  ticked: _ticked == ref,
                  cmd: true,
                  grey: actionFor(c, tool) == null || (t.eink && blocked),
                  onTap: () => _use(c, ref),
                  onLong: (d) => _menu(i, d.globalPosition)));
            } else if (it case final Phrase p) {
              chips.add(chip(Key('phrase-$i'), p.text,
                  ticked: _ticked == ref,
                  put: p.put,
                  grey: t.eink && blocked,
                  onTap: () => _use(p, ref),
                  onLong: (d) => _menu(i, d.globalPosition)));
            }
          }
        }
        return SizedBox(
          height: m.chip,
          child: Row(children: [
            Expanded(
              child: hint != null
                  ? Align(
                      alignment: Alignment.centerLeft,
                      child: Text(hint, key: const Key('phrase-hint'), style: TextStyle(color: t.muted, fontSize: 13)),
                    )
                  : Opacity(
                      // Paper: the chips grey themselves (nothing see-through).
                      opacity: blocked && !t.eink ? .4 : 1,
                      child: ListView(
                        key: const Key('phrase-strip-list'),
                        scrollDirection: Axis.horizontal,
                        padding: EdgeInsets.zero,
                        children: chips,
                      ),
                    ),
            ),
            chip(const Key('quick-menu-cmds'), context.embedWords.phraseStripCommandsMenu, onTap: () => _sheet(_Kind.cmds)),
            chip(const Key('quick-menu-phrases'), context.embedWords.phraseStripPhrasesMenu, onTap: () => _sheet(_Kind.phrases)),
          ]),
        );
      },
    );
  }
}
