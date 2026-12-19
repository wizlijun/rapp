// A session as the overview shows it (lamp, title, and the card-lines second line), and a 常用 app that is not
// open: the one card every list of sessions uses (overview columns, the top bar's list, the side panel's
// 会话 tab), so they all say the same. Places differ only in the parameters.
import 'dart:math' as math;

import 'package:flutter/foundation.dart' show Uint8List;
import 'package:flutter/material.dart';

import '../embed/traffic_label.dart' show LevelBars, formatRate;
import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/words.dart';
import '../labels.dart';
import '../model_tier.dart' show ModelMarkInfo;
import 'controls.dart' show DashedOutline, RappButton;
import 'host_avatar.dart';
import 'adopt_menu.dart' show adoptAction;
import 'keep_mark.dart';
import 'risk_mark.dart';
import 'host_card_menu.dart' show hostCardMenu;
import 'lamp.dart';
import 'main_state.dart';
import 'model_mark.dart';
import 'overview_model.dart' show windowsWord;
import 'password_prompt.dart' show enterPasswordFor;
import 'project_tags.dart';
import 'session_model.dart';
import '../hub_client.dart' show TermPs;
import '../term/term_id.dart' show isTermApp, termDisplayName;
import '../terminal_apps.dart' show guiAppName;
import 'alert_marks.dart';
import 'card_detail.dart';
import 'card_lines.dart';
import 'card_menu.dart'
    show CardControl, CardGestures, CardMenu, CardMoreGlyph, detailAction, labelEditAction, moreKeyOf, openAction, termResetAction;
import 'term_tree.dart';
import 'terms_entry.dart' show termsEntry;
import 'tokens.dart';
import 'working_line.dart';
import 'workspace_store.dart' show AppRef;
import 'card_quit.dart' show quitAction;

const sessionBlockHeight = 56.0;

/// What makes a [SessionCard] the Host's card (host-card spec §4): whose it is, its name, its picture (null: the maze).
/// The model it is on is the card's model mark, as on every AI terminal's card (model-tier spec §4).
class HostLook {
  const HostLook({required this.deviceId, required this.name, this.avatar});
  final String deviceId, name;
  final Uint8List? avatar;
}

/// The Host card's title: its name alone, cut short (…) where it does not fit (model-tier spec §4: no 「名字（模型）」
/// any more; the model is the card's mark).
class HostTitle extends StatelessWidget {
  const HostTitle({super.key, required this.name, this.style});
  final String name;
  final TextStyle? style;

  @override
  Widget build(BuildContext context) =>
      Text(name, key: const Key('host-title-name'), maxLines: 1, overflow: TextOverflow.ellipsis, style: style);
}

/// A card with a note line (spec §4.6): each card in a list takes the height its content needs.
const sessionBlockNoteHeight = 72.0;

/// The second line's row when a card has controls at its right end (the verb, 不锁屏): their tap targets
/// are this tall, the line's text centred in it.
const accessoryRowHeight = 26.0;

/// What a card's label menu (right-click, long-press) changes, and how. One menu for every card that lists a session.
class LabelEdit {
  const LabelEdit({
    required this.label,
    required this.defaultTitle,
    required this.save,
    required this.reset,
    required this.say,
    this.offline = false,
  });

  /// The label now; null for none (还原 is not offered).
  final SessionLabel? label;

  /// What the title is with no label: 「留空用默认：…」.
  final String defaultTitle;
  final Future<void> Function(String title, String note) save;
  final Future<void> Function() reset;

  /// Where a word about what happened goes (the top bar's hint, or a snack).
  final void Function(String words) say;

  /// The device is off line: the items are grey, with 「设备离线，连上后再改」.
  final bool offline;
}

/// 改标题和备注: a title line and a note line, the default title in grey under them; a refusal stays in red under
/// them and the dialog stays open.
class LabelDialog extends StatefulWidget {
  const LabelDialog({super.key, required this.edit});
  final LabelEdit edit;

  @override
  State<LabelDialog> createState() => _LabelDialogState();
}

class _LabelDialogState extends State<LabelDialog> {
  late final _title = TextEditingController(text: widget.edit.label?.title ?? '');
  late final _note = TextEditingController(text: widget.edit.label?.note ?? '');
  String? _error;
  var _saving = false;

  @override
  void dispose() {
    _title.dispose();
    _note.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    final title = cleanLabelTitle(_title.text), note = cleanLabelNote(_note.text);
    final why = title.error ?? note.error;
    if (why != null) return setState(() => _error = why);
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      await widget.edit.save(title.value!, note.value!);
      if (mounted) Navigator.pop(context);
    } catch (e) {
      if (mounted) {
        setState(() {
          _saving = false;
          _error = '$e';
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.uiMWords;
    return AlertDialog(
      title: Text(w.sessionBlockEditLabel),
      scrollable: true,
      insetPadding: shortWindowDialogInset(context),
      actionsPadding: shortWindowDialogActions(context),
      content: SizedBox(
        width: 360,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            TextField(
              key: const Key('label-title'),
              controller: _title,
              autofocus: true,
              maxLines: 1,
              decoration: InputDecoration(labelText: w.sessionBlockTitle),
              onSubmitted: (_) => _save(),
            ),
            const SizedBox(height: 8),
            TextField(
              key: const Key('label-note'),
              controller: _note,
              maxLines: 1,
              decoration: InputDecoration(labelText: w.sessionBlockNote),
              onSubmitted: (_) => _save(),
            ),
            const SizedBox(height: 8),
            Text(w.sessionBlockDefaultHint(widget.edit.defaultTitle), style: TextStyle(color: t.muted)),
            if (_error != null)
              Padding(
                padding: const EdgeInsets.only(top: 6),
                child: alertText(context, _error!, kind: AlertKind.fault, key: const Key('label-error')),
              ),
          ],
        ),
      ),
      actions: [
        RappButton.secondary(key: const Key('label-cancel'), label: context.commonWords.cancel, onPressed: () => Navigator.pop(context)),
        RappButton.secondary(key: const Key('label-save'), label: w.sessionBlockSave, onPressed: _saving ? null : _save),
      ],
    );
  }
}

/// The room on each side of the Host card's avatar: from the card's border, and to the text.
const hostAvatarGap = 8.0;

/// The one card frame every session card is (spec §7.8): the lamp (or [leading]), the title, [second] under it, the note
/// line when there is a [note], the line [by] (who opened it) when there is one, and [trailing] at the right. Dashed for
/// a session that is not open here. [middle] sits between the text and [trailing], on the card's own line (the 桌面 card's
/// 不锁屏); a long-press on a control in them is the control's ([CardControl]). With [menu] the card takes every gesture
/// through [CardGestures] (card-menu spec §2) and draws its 「⋯」 at the second line's right end. A card with no [menu]
/// only takes a tap.
/// With [working] a line flows along the bottom (the program is working), and at 吃力 the lamp pants.
class SessionCard extends StatelessWidget {
  const SessionCard({
    super.key,
    required this.frameKey,
    required this.lamp,
    required this.title,
    required this.second,
    required this.spoken,
    this.note = '',
    this.by,
    this.selected = false,
    this.dashed = false,
    this.leading,
    this.trailing,
    this.middle,
    this.onTap,
    this.menu,
    this.backdrop,
    this.border,
    this.titleColor,
    this.titleWrap = false,
    this.working,
    this.host,
    this.model,
    this.keep = false,
    this.adopted = false,
    this.risk,
  });
  final Key frameKey;
  final Lamp lamp;
  final String title, note;
  final Widget second;

  /// Who opened the terminal, in words: the last line, for which the card grows: by that line, and by more where the text needs
  /// it. It wraps where the title does.
  final String? by;

  /// What a screen reader says for the card.
  final String spoken;
  final bool selected, dashed;

  /// In place of the lamp (the 正在被接入 card's sign).
  final Widget? leading;
  final Widget? trailing;
  final Widget? middle;
  final VoidCallback? onTap;

  /// The card's menu, which its 「⋯」, a long-press, a right-click and a screen reader open.
  final CardMenu? menu;
  final Decoration? backdrop;
  final Color? border;
  final Color? titleColor;

  /// The title wraps onto as many lines as it needs, and the card grows to fit (the 本机 终端 rows).
  final bool titleWrap;

  /// The program is working: the line along the bottom; null for every other card.
  final WorkingLine? working;

  /// This is the Host's card (host-card spec §4): a bar down the left edge, the avatar (with the lamp in it) in the
  /// lamp's place, the Host's name and model for the title across the whole line. The avatar is the card's: a tap on
  /// it is the card's tap (card-menu spec §4).
  final HostLook? host;

  /// The model the AI CLI in it is on (model-tier spec §4): its mark at the right end of the first line, the title cut
  /// first where they do not both fit; null: no AI CLI in front, no mark.
  final ModelMarkInfo? model;

  /// The terminal was opened to stay ([KeepMark] after the title): it is not among the 8 its opener may have at work.
  final bool keep;

  /// The terminal is handed to its Host ([AdoptMark] after the title, adopt-term spec §2.1.4).
  final bool adopted;

  /// Marked 外部风险, or a Host handling words so marked (external-risk spec §3.3): [RiskMark] before the title and a
  /// wide frame in its colour; null: neither.
  final RiskKind? risk;

  @override
  Widget build(BuildContext context) {
    final m = menu;
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    final w = working;
    Widget lamp = StatusLamp(this.lamp);
    if (w != null) lamp = PantingLamp(active: w.strain == Strain.hard, pace: w.pace, child: lamp);
    final radius = BorderRadius.circular(t.r);
    // The frame: 2 picked, else 1; in Paper 3 picked, else 2.
    final frameWidth = selected ? t.stroke + 1 : t.stroke;
    // Paper: a picked card is a solid black block, its words, lamp and marks white (the controls in the middle, a
    // switch, keep their own look: a white silhouette would hide whether it is on).
    final block = selected && !dashed && t.eink;
    Widget ink(Widget w) => block ? ColorFiltered(colorFilter: ColorFilter.mode(t.pickInk, BlendMode.srcIn), child: w) : w;
    // The line [by] adds is as tall as the text is here; the rest of the card keeps its room.
    final byHeight = by == null
        ? 0.0
        : (MediaQuery.textScalerOf(context).scale(small?.fontSize ?? 12) * (small?.height ?? 1.4)).ceilToDouble();
    final height = (note.isEmpty ? sessionBlockHeight : sessionBlockNoteHeight) + byHeight;
    const wrapPad = 6.0;
    // How tall the text's part is at least: in the card's border, or on a wrapping card in its padding.
    final minText = titleWrap
        ? height - 2 * wrapPad
        : by == null
            ? 0.0
            : height - (dashed ? 0 : 2 * frameWidth);
    // The title has the card's whole width: what the card is about is what is read first. The controls (不锁屏,
    // the verb, the 「⋯」) sit at the right end of the second line, in a row a little taller than its text.
    final accessories = [
      if (middle case final c?) CardControl(child: c),
      if (trailing case final c?) CardControl(child: ink(c)),
      if (m != null) ink(const CardMoreGlyph()),
    ];
    final h = host;
    final rightPad = accessories.isEmpty ? 10.0 : 2.0;
    // The text is in the card's own label ([spoken]); the controls keep theirs.
    final quiet = ExcludeSemantics(child: ink(second));
    final row = Row(children: [Expanded(child: quiet), ...accessories]);
    // The row is a touch target's height where it has a control. On a card that grows with its text (the 本机 rows,
    // the Host's row card) the 「⋯」 alone is only drawn (its touch is [CardGestures]'): the line keeps its text's
    // height, so the card is as tall as it was without it.
    final Widget secondRow = accessories.isEmpty
        ? quiet
        : titleWrap && accessories.length == 1 && m != null
            ? row
            : SizedBox(height: accessoryRowHeight, child: row);
    final titleStyle = TextStyle(color: titleColor ?? t.text, fontWeight: dashed ? null : FontWeight.w600);
    final Widget titleText = h == null
        ? Text(
            title,
            maxLines: titleWrap ? null : 1,
            overflow: titleWrap ? null : TextOverflow.ellipsis,
            style: titleStyle,
          )
        : HostTitle(name: h.name, style: titleStyle);
    final mark = model;
    // The mark's right end 8 from the border, lined up with the 「⋯」 under it (the body's 2 and 6 here); its words
    // centred on the title's first line where the title wraps.
    // On Paper's black block the title goes white; the mark draws its own white look (a white filter over it would
    // turn 顶级's block and its words into one white patch).
    // The word for one that stays goes right after the title, before the model's mark; the title is cut first.
    // The warning goes first, where nothing cuts it: the title is cut before it is.
    final warning = risk;
    final Widget firstLine = mark == null && !keep && !adopted && warning == null
        ? ink(titleText)
        : Row(
            crossAxisAlignment: titleWrap ? CrossAxisAlignment.start : CrossAxisAlignment.center,
            children: [
              if (warning != null) ...[RiskMark(kind: warning), const SizedBox(width: 6)],
              Flexible(fit: mark == null ? FlexFit.loose : FlexFit.tight, child: ink(titleText)),
              if (keep) ...[const SizedBox(width: 6), ink(const KeepMark())],
              if (adopted) ...[const SizedBox(width: 6), ink(const AdoptMark())],
              if (mark != null) ...[
                const SizedBox(width: modelMarkTitleGap),
                if (titleWrap) modelMarkOnLine(context, mark, titleStyle, onBlock: block) else ModelMark(mark, onBlock: block),
              ],
            ],
          );
    // The Host's avatar takes its own width, with as much room on its left (inside the border) as between it and the
    // text ([hostAvatarGap]); the lamp itself goes into the avatar.
    final lead = h == null
        ? ink(leading ?? lamp)
        : SizedBox.square(
            dimension: hostCardAvatarSize,
            child: OverflowBox(
              maxWidth: hostCardAvatarSize,
              maxHeight: hostCardAvatarSize,
              child: HostAvatar(
                name: h.name,
                id: h.deviceId,
                bytes: h.avatar,
                size: hostCardAvatarSize,
                lamp: this.lamp,
                working: w,
              ),
            ),
          );
    final body = ClipRRect(
      borderRadius: radius,
      child: Stack(
      children: [
        if (backdrop != null) Positioned.fill(child: DecoratedBox(decoration: backdrop!)),
        Padding(
          padding: EdgeInsets.only(
              left: h == null ? 10 : hostAvatarGap,
              right: rightPad,
              top: titleWrap ? wrapPad : 0,
              bottom: titleWrap ? wrapPad : 0),
          // A wrapping card is at least as tall as the others, its lamp and text centred in it; so is one with [by].
          child: ConstrainedBox(
            constraints: BoxConstraints(minHeight: minText),
            child: Row(
            children: [
              ExcludeSemantics(child: lead),
              SizedBox(width: h == null ? 10 : hostAvatarGap),
              Expanded(
                child: Column(
                  mainAxisSize: by == null ? MainAxisSize.max : MainAxisSize.min,
                  mainAxisAlignment: MainAxisAlignment.center,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    ExcludeSemantics(
                      child: Padding(
                        // Lined up with the second line's text, not the controls' row.
                        padding: EdgeInsets.only(right: accessories.isEmpty ? 0 : (mark == null ? 8 : 6)),
                        child: firstLine,
                      ),
                    ),
                    secondRow,
                    // The words for who opened it may take a second line: under a group's card (card-groups spec)
                    // the card is a level in, and the words are said whole.
                    for (final (line, wrap, lines) in [
                      if (note.isNotEmpty) (note, false, 1),
                      if (by case final words?) (words, titleWrap, 2),
                    ])
                      ExcludeSemantics(
                        child: Tooltip(
                          message: line,
                          triggerMode: TooltipTriggerMode.manual,
                          child: ink(Text(line,
                              maxLines: wrap ? null : lines, overflow: wrap ? null : TextOverflow.ellipsis, style: small)),
                        ),
                      ),
                  ],
                ),
              ),
            ],
          ),
          ),
        ),
        if (w != null) Positioned(left: 0, right: 0, bottom: 0, child: ink(WorkingLineBar(w))),
      ],
      ),
    );
    final framed = dashed
        ? CustomPaint(
            key: frameKey,
            foregroundPainter: warning == null
                ? DashedOutline(border ?? t.line, t.r, width: t.stroke)
                : DashedOutline(riskColors(t).fill, t.r, width: math.max(t.stroke, riskFrameWidth)),
            child: body)
        : Container(
            key: frameKey,
            decoration: t.panelBox().copyWith(
              color: block ? t.pickFill : null,
              border: warning == null
                  ? Border.all(color: border ?? t.line, width: frameWidth)
                  : Border.all(color: riskColors(t).fill, width: math.max(frameWidth, riskFrameWidth)),
            ),
            child: body,
          );
    final label = [
      if (warning != null) warning == RiskKind.card ? RiskMark.word : RiskMark.roundWord,
      if (h != null) 'Host，$spoken' else spoken,
      if (keep) KeepMark.word,
      if (adopted) AdoptMark.word,
      ?model?.spoken,
      if (note.isNotEmpty) note,
      ?by,
    ].join('，');
    if (m != null) {
      final card = CardGestures(
        label: label,
        onTap: onTap,
        menu: m,
        moreKey: moreKeyOf(frameKey),
        selected: selected,
        radius: radius,
        child: framed,
      );
      return titleWrap || by != null ? card : SizedBox(height: height, child: card);
    }
    final card = Semantics(
      button: onTap != null,
      selected: selected,
      label: label,
      container: true,
      onTap: onTap,
      child: Material(
        type: MaterialType.transparency,
        child: onTap == null ? framed : InkWell(onTap: onTap, borderRadius: radius, child: framed),
      ),
    );
    return titleWrap || by != null ? card : SizedBox(height: height, child: card);
  }
}

/// Who opened [term] on [device], in words ([byWord]).
String? _openedBy(MainState state, String device, String term, {required bool nested}) {
  final by = state.termByOf(device, term);
  return byWord(by,
      device: device,
      nested: nested,
      parentLives: by == null ? null : state.parentLives(by),
      deviceName: state.loadDeviceName);
}

/// Who opened [e]'s terminal, in words, for a list that nests nothing.
String? entryByWord(MainState state, SessionEntry e) => _openedBy(state, e.id, e.app, nested: false);

/// One part of a list as it is shown: a terminal a command opened right under the one that opened it, `depth` in, or
/// with the words for who did ([nestTerms]). The others keep their order. [device] and [term] are an item's ids.
///
/// [under]: the list is a group under its card (card-groups spec): each one level further in, at most 2 in all. [host]:
/// that card is the Host's, whose terminal this is: one it opened is under it already, so it has no words either.
List<({T item, int depth, String? by})> nestItems<T>(
  MainState state,
  List<T> items, {
  required String Function(T) device,
  required String Function(T) term,
  bool under = false,
  String? host,
}) =>
    [
      for (final (:item, :depth) in nestTerms(items, keyOf: (x) => '${device(x)}/${term(x)}', byOf: (x) {
        final by = state.termByOf(device(x), term(x));
        return by == null ? null : nestBy(by, device: device(x), parentLives: state.parentLives(by));
      }))
        (
          item: item,
          depth: under ? math.min(depth + 1, 2) : depth,
          by: host != null && _byHost(state, device(item), term(item), host)
              ? null
              : _openedBy(state, device(item), term(item), nested: depth > 0),
        ),
    ];

/// Whether [term] on [device] was opened by [host] there itself.
bool _byHost(MainState state, String device, String term, String host) {
  final by = state.termByOf(device, term);
  return by != null && by.dev == device && by.term == host;
}

/// [nestItems] of [SessionBlock]s' [entries].
List<({SessionEntry entry, int depth, String? by})> nestEntries(MainState state, List<SessionEntry> entries,
        {bool under = false, String? host}) =>
    [
      for (final (:item, :depth, :by) in nestItems(state, entries, device: (e) => e.id, term: (e) => e.app, under: under, host: host))
        (entry: item, depth: depth, by: by),
    ];

/// What [e]'s terminal program says it is doing, while the session itself is up (it takes the lamp's word's place);
/// null otherwise.
TermPs? shownPs(SessionEntry e) {
  final ps = e.ps;
  if (ps == null) return null;
  return switch (e.lamp) {
    Lamp.disconnected || Lamp.connecting || Lamp.offline => null,
    Lamp.notOpened when e.standby != Standby.open => null,
    _ => ps,
  };
}

class SessionBlock extends StatelessWidget {
  const SessionBlock({
    super.key,
    required this.state,
    required this.entry,
    this.onTap,
    this.keyPrefix = 'block',
    this.showDevice = false,
    this.grow = false,
    this.middle,
    this.outside = false,
    this.depth = 0,
    this.by,
    this.host,
    this.title,
    this.more = const [],
  });
  final MainState state;
  final SessionEntry entry;

  /// The Host's card (host-card spec §4): its look, and its menu ([hostCardMenu]).
  final HostLook? host;

  /// The first line in place of the label, the window's title and the name, when there is one (盘点: what it is
  /// for).
  final String? title;

  /// More on the second line, after the rest (盘点: how long it has been open).
  final List<String> more;

  /// How many levels in the card is, under the terminal that opened it; and who did, in words, where it is not under
  /// that one ([nestEntries]).
  final int depth;
  final String? by;

  /// A card in 「其他」: a tap first takes the scope to where its session belongs (scope spec §4.3).
  final bool outside;

  /// Between the text and the verb ([SessionCard.middle]): the 桌面 card's 不锁屏.
  final Widget? middle;

  /// The card is at least its usual height and grows with the text (the phone's lists at a big text size), where
  /// it is otherwise fixed. The title then wraps too.
  final bool grow;

  /// What a tap does besides switching to [entry] (the top bar's list closes itself).
  final VoidCallback? onTap;

  /// Its keys: `<keyPrefix>-<key>` and `frame-<keyPrefix>-<key>`, so the overview's and the list's differ.
  final String keyPrefix;

  /// The second line starts with the device's name: where the group title does not say it (by app, by project).
  final bool showDevice;

  bool get _cli => isTermApp(entry.app);

  TermPs? get _ps => shownPs(entry);

  CardPart _status(UiML10n w) {
    if (entry.viewOnly) return CardPart(w.msOtherUserCard);
    final ps = _ps;
    if (ps != null) return programPart(ps);
    return switch (entry.standby) {
      Standby.stopped => CardPart(w.sessionBlockStopped),
      Standby.open => CardPart(w.sessionBlockNotOpen),
      // Another device has it open: not open here, plainly (the next part says where); nothing takes it back by itself.
      null when entry.takenOver => CardPart(w.sessionBlockNotOpenHere),
      null => switch (entry.lamp) {
        Lamp.disconnected =>
          CardPart(entry.reason == null ? w.sessionBlockDisconnected : w.sessionBlockDisconnectedWhy(entry.reason!)),
        final l => lampPart(l),
      },
    };
  }

  /// The card's two lines (card-lines spec): the label, else a GUI window's title, else the session's name; then
  /// `program · status · terminal · device · where else it is open`.
  CardLines _lines(int windows, UiML10n w) {
    final label = entry.label?.title;
    final window = _cli ? null : state.windowTitleOf(entry.key);
    final row = _cli ? state.termRowFor(entry.id, entry.app) : null;
    final ps = _ps;
    return cardLines(
      title: firstTitle([title, label, window], entry.title),
      kind: _cli ? CardKind.cli : CardKind.gui,
      program: _cli ? (entry.program ?? ps?.app) : guiAppName(entry.app, entry.appName),
      // A card open elsewhere says where in place of 没有打开.
      status: entry.openOn != null && ps == null ? null : _status(w),
      extraStatus: [
        if (ps != null && entry.inferred) CardPart(w.sessionBlockInferred),
        if (entry.takenOver && entry.reason != null) CardPart(entry.reason!),
      ],
      where: _cli ? (row == null ? null : termDisplayName(row.name, row.host)) : windowsWord(windows),
      others: [
        if (showDevice || entry.openOn != null) entry.device,
        ?entry.openOn,
        ...more,
        if (row != null) ?restartedWord(row.restarted, DateTime.now()),
      ],
      message: programMessage(ps),
    );
  }

  /// The long-press detail: [lines] in full, then what the card does not say: the title a label hides (the
  /// program's or the window's own, the session's name), the device where the line does not name it, the traffic,
  /// who opened it.
  CardDetail _detail(CardLines lines, UiML10n w, {required bool rate, ModelMarkInfo? model}) {
    final title = lines.title;
    final own = _cli ? state.termRowFor(entry.id, entry.app)?.shown : state.windowTitleOf(entry.key);
    final ownWord = own?.trim();
    final named = lines.facts.any((f) => f.value == entry.device);
    return CardDetail(
      lines: lines,
      note: entry.note,
      facts: [
        if (ownWord != null && ownWord.isNotEmpty && ownWord != title) CardFact(_cli ? w.sessionBlockProgramTitle : w.sessionBlockWindowTitle, ownWord),
        if (entry.defaultTitle != title && entry.defaultTitle != ownWord) CardFact(w.sessionBlockName, entry.defaultTitle),
        if (!named) CardFact(w.sessionBlockDevice, entry.device),
        if (model != null) CardFact(w.sessionBlockModel, model.spoken),
        if (rate) CardFact(w.sessionBlockSpeed, formatRate(entry.bytesPerSecond ?? 0)),
        if (by case final words?) CardFact(null, words),
      ],
    );
  }

  /// The label menu, where the device's table has come (an older device: none).
  LabelEdit? _labels() {
    if (!state.labelsReady(entry.id)) return null;
    return LabelEdit(
      label: entry.label,
      defaultTitle: entry.defaultTitle,
      offline: state.deviceOffline(entry.id),
      save: (title, note) => state.setLabel(entry.id, entry.app, title: title, note: note),
      reset: () => state.resetLabel(entry.id, entry.app),
      say: state.say,
    );
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final standby = entry.standby;
    final selected = standby == null && entry.key == state.currentKey;
    final w = context.uiMWords;
    final lines = _lines(standby == null ? state.windowsOf(entry.key) : 0, w);
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    final rate = standby == null && state.embeds && entry.lamp == Lamp.active && _ps == null && !entry.viewOnly;
    final canAct = standby == null || (state.hubUsable && !state.deviceOffline(entry.id));
    // Dropped because the device wants its password (需要密码 on the second line): the tap asks for it as well.
    final rec = standby == null && entry.lamp == Lamp.disconnected ? state.recordFor(entry.key) : null;
    final askPassword = rec == null ? null : enterPasswordFor(context, state, rec);
    void onTap() {
      if (standby != null) {
        if (outside) state.enterScopeOf(entry.key);
        // The Host belongs to no project: opening it puts it in none.
        state.openStandby(entry, tagCurrentProject: host == null);
      } else if (outside) {
        state.openOutside(entry.key);
      } else {
        state.select(entry.key);
      }
      this.onTap?.call();
      askPassword?.call();
    }

    final labels = _labels();
    // With projects: the projects part of the menu.
    final tagged = state.projects.isNotEmpty;

    final verb = switch (standby) {
      Standby.stopped => w.sessionBlockStart,
      Standby.open => w.sessionModelOpen,
      null => null,
    };
    final second = CardSecondLine(
      lines,
      style: small,
      // A stream's traffic, last: the first the ellipsis takes on a narrow card.
      tail: !rate
          ? const []
          : [
              WidgetSpan(alignment: PlaceholderAlignment.middle, child: LevelBars(entry.bytesPerSecond ?? 0)),
              TextSpan(
                text: ' ${formatRate(entry.bytesPerSecond ?? 0)}',
                style: small?.copyWith(fontFamily: t.mono, fontFamilyFallback: t.monoFallback),
              ),
            ],
    );
    final h = host;
    // The Host's card not open here still waits as an open one does (its frame, backdrop and bar in the warning
    // colour): by its terminal's own state.
    final hostStandbyLamp = h == null || standby == null
        ? null
        : switch (state.hostRowOf(h.deviceId)) { final r? => MainState.localTermLamp(r), _ => null };
    // The AI CLI in front of a text terminal, and the model it is on (model-tier spec §4).
    final model = _cli ? modelMarkOf(state.termAiOf(entry.id, entry.app), policy: state.modelPolicyOf(entry.id)) : null;
    final detail = _detail(lines, w, rate: rate, model: model);
    // One menu (card-menu spec §4). The Host's: 设置… first, 下岗… last, no projects part (it follows its device's
    // column). Every other card's: 改标题和备注… first where the device keeps labels, else 详情….
    // A text terminal open here: 复位窗口 (SF-261211-03).
    final reset = standby == null && state.canResetTerm(entry.key) ? () => state.resetTermWindow(entry.key) : null;
    // 外部风险 (external-risk spec §3.3): the mark on the card and its row in the menu, by the terminal's listed row.
    final row = _cli ? state.listedTermRow(entry.id, entry.app) : null;
    final risk = row == null ? null : (row.risk ? RiskKind.card : (row.externalRound ? RiskKind.round : null));
    final menu = h != null
        ? hostCardMenu(state, h.deviceId,
            detail: detail, labels: labels, onReset: reset, risk: riskAction(state, entry.id, row, offOnly: true))
        : CardMenu(
            detail: detail,
            primary: labels != null ? labelEditAction(labels) : detailAction(detail),
            actions: [
              if (verb != null && canAct) openAction(verb, onTap),
              if (reset != null) termResetAction(reset),
              // 交给 Host / 从 Host 收回 (adopt-term spec §2.2.2), in the group of 复位窗口.
              ?adoptAction(state, entry.id, row),
              ?riskAction(state, entry.id, row),
            ],
            labels: labels,
            projects: tagged ? ProjectTarget.session(state, entry.key, MainState.appRefOf(entry)) : null,
            destructive: [quitAction(state, entry)],
          );
    final card = KeyedSubtree(
      key: Key('$keyPrefix-${entry.key}'),
      child: SessionCard(
        menu: menu,
        frameKey: Key('frame-$keyPrefix-${entry.key}'),
        lamp: entry.lamp,
        title: lines.title,
        note: entry.note,
        by: by,
        second: second,
        selected: selected,
        dashed: standby != null,
        backdrop: switch (standby == null ? entry.lamp : hostStandbyLamp) { final l? => rowBackdrop(l, t), _ => null },
        border: switch (standby == null ? entry.lamp : hostStandbyLamp) {
          final l? => rowBorder(l, t, selected: selected),
          _ => null,
        },
        titleColor: canAct ? null : t.muted,
        middle: middle,
        trailing: verb == null || !canAct
            ? null
            : Padding(
                padding: const EdgeInsets.only(right: 8),
                child: ExcludeSemantics(child: Text(verb, style: small)),
              ),
        spoken: [
          lines.spoken,
          if (rate) formatRate(entry.bytesPerSecond ?? 0),
          if (verb != null && canAct) w.sessionBlockTapTo(verb),
        ].join(w.sessionBlockListSep),
        onTap: canAct ? onTap : null,
        host: h,
        model: model,
        keep: _cli && state.termRowFor(entry.id, entry.app)?.keep == true,
        adopted: row?.adopted == true,
        risk: risk,
        titleWrap: grow,
        working: _ps == null
            ? null
            : workingLineFor(entry.ps,
                up: true, strain: state.deviceStrain(entry.id), now: state.now()),
      ),
    );
    return Padding(padding: EdgeInsets.only(left: termIndent * depth), child: card);
  }
}

/// A launcher's kind: a text terminal and the device's 终端 entry are CLI, the rest GUI.
CardKind _launcherKind(String bundle) => isTermApp(bundle) || bundle == termsEntry ? CardKind.cli : CardKind.gui;

/// A favourite that is not open: dashed, 「点按打开」; greyed while it cannot open. With [device] (a list whose
/// group title does not name it) the device's name goes on a second line and the card is a session card's height.
class FavoriteBlock extends StatelessWidget {
  const FavoriteBlock({
    super.key,
    required this.favorite,
    required this.label,
    required this.verb,
    required this.onTap,
    this.keyPrefix = 'ov-favorite',
    this.device,
    this.middle,
    this.role,
    this.state,
    this.lead = false,
  });
  final AppRef favorite;

  /// The verb is drawn as the main button (keyed `<keyPrefix>-lead-<key>`): 开第一个终端's 终端 card.
  final bool lead;

  /// With it the tile has its menu ([CardGestures]; its 「⋯」 keyed `more-<keyPrefix>-<key>`): 打开, 详情…, and with
  /// projects the projects part (a 常用 tile not open is tagged as its session is). Without it (a device's default
  /// 终端 and 桌面 cards) a tap is all it takes.
  final MainState? state;
  final String label, verb;
  final VoidCallback? onTap;

  /// Its key: `<keyPrefix>-<key>`.
  final String keyPrefix;
  final String? device;

  /// Between the name and the verb: the 常用 桌面's 不锁屏. It keeps its own semantics; the rest is the button's.
  final Widget? middle;

  /// What the screen reader says first: 「常用」 when null, or empty for a device's default 终端 and 桌面 cards.
  final String? role;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    final radius = BorderRadius.circular(t.r);
    final s = state;
    final w = context.uiMWords;
    final role = this.role ?? w.sessionBlockFavorite;
    final kind = _launcherKind(favorite.bundle);
    // A 常用 tile's menu (card-menu spec §4): 打开 first, 详情… (it is no session yet: no label), the projects part.
    final menu = s == null
        ? null
        : CardMenu(
            detail: CardDetail(lines: cardLines(title: label, kind: kind, others: [?device])),
            primary: openAction(w.sessionModelOpen, onTap ?? () {}, enabled: onTap != null),
            projects: s.projects.isEmpty ? null : ProjectTarget.session(s, favorite.key, favorite),
          );
    final spoken = [
      role.isEmpty ? label : '$role $label',
      cardKindWord(kind),
      ?device,
      onTap != null ? w.sessionBlockTapTo(verb) : w.sessionBlockCantOpenNow,
    ].join(w.sessionBlockListSep);
    // The controls: 不锁屏, the verb, the 「⋯」. With a device line they sit at its right end (the second line, as on
    // every card: card-menu spec §2) and the name has the whole first line; without one, at the right of the one line.
    final controls = [
      if (middle case final c?) CardControl(child: c),
      if (onTap != null)
        ExcludeSemantics(
          child: lead
              ? Container(
                  key: Key('$keyPrefix-lead-${favorite.key}'),
                  decoration:
                      BoxDecoration(color: t.text, borderRadius: BorderRadius.circular(t.r), border: t.frame(t.text)),
                  padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
                  child: Text(verb, style: small?.copyWith(color: t.bg, fontWeight: FontWeight.w600)),
                )
              : Text(verb, style: small),
        ),
      if (menu != null) const CardMoreGlyph(),
    ];
    final d = device;
    // A launcher has no status yet: the CLI / GUI glyph stands in front of its name.
    final name = ExcludeSemantics(
      child: Row(children: [
        Padding(padding: const EdgeInsets.only(right: 6), child: CardKindIcon(kind)),
        Flexible(
          child: Text(
            label,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(color: onTap != null ? t.text : t.muted),
          ),
        ),
      ]),
    );
    final content = CustomPaint(
      foregroundPainter: DashedOutline(t.line, t.r, width: t.stroke),
      child: Padding(
        padding: EdgeInsets.only(left: 10, right: menu != null ? 2 : 10),
        child: Row(
          children: [
            const ExcludeSemantics(child: StatusLamp(Lamp.notOpened)),
            const SizedBox(width: 10),
            Expanded(
              child: d == null
                  ? name
                  : Column(
                      mainAxisAlignment: MainAxisAlignment.center,
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Padding(padding: EdgeInsets.only(right: controls.isEmpty ? 0 : 8), child: name),
                        SizedBox(
                          key: Key('$keyPrefix-second-${favorite.key}'),
                          height: controls.isEmpty ? null : accessoryRowHeight,
                          child: Row(children: [
                            Expanded(
                              child: ExcludeSemantics(
                                  child: Text(d, maxLines: 1, overflow: TextOverflow.ellipsis, style: small)),
                            ),
                            ...controls,
                          ]),
                        ),
                      ],
                    ),
            ),
            if (d == null) ...controls,
          ],
        ),
      ),
    );
    final key = Key('$keyPrefix-${favorite.key}');
    return SizedBox(
      key: key,
      height: device == null ? 48 : sessionBlockHeight,
      child: menu != null
          ? CardGestures(label: spoken, onTap: onTap, menu: menu, moreKey: moreKeyOf(key), radius: radius, child: content)
          // A device's default 终端 and 桌面 cards: a tap opens, nothing else (card-menu spec §4).
          : Semantics(
              button: true,
              enabled: onTap != null,
              label: spoken,
              excludeSemantics: middle == null,
              container: true,
              onTap: onTap,
              child: Material(
                type: MaterialType.transparency,
                child: InkWell(onTap: onTap, borderRadius: radius, child: content),
              ),
            ),
    );
  }
}
