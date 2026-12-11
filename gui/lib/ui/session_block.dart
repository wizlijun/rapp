// A session as the overview shows it (lamp, title, and the card-lines second line), and a 常用 app that is not
// open: the one card every list of sessions uses (overview columns, the top bar's list, the side panel's
// 会话 tab), so they all say the same. Places differ only in the parameters.
import 'package:flutter/foundation.dart' show Uint8List;
import 'package:flutter/material.dart';

import '../embed/traffic_label.dart' show LevelBars, formatRate;
import '../labels.dart';
import 'controls.dart' show DashedOutline, RappButton, RappMenuItem, menuAt, showRappMenu;
import 'host_avatar.dart';
import 'host_card_menu.dart' show hostDetailActions, showHostCardMenu;
import 'host_settings_page.dart' show openHostSettings;
import 'lamp.dart';
import 'main_state.dart';
import 'overview_model.dart' show windowsWord;
import 'password_prompt.dart' show enterPasswordFor;
import 'project_tags.dart';
import 'session_model.dart';
import '../hub_client.dart' show TermPs;
import '../term/term_id.dart' show isTermApp, termDisplayName;
import '../terminal_apps.dart' show guiAppName;
import 'card_detail.dart';
import 'card_lines.dart';
import 'card_menu.dart'
    show CardControl, CardGestures, CardMenu, CardMoreGlyph, detailAction, labelEditAction, moreKeyOf, openAction, resetLabel;
import 'term_tree.dart';
import 'terms_entry.dart' show termsEntry;
import 'tokens.dart';
import 'working_line.dart';
import 'workspace_store.dart' show AppRef;

const sessionBlockHeight = 56.0;

/// How wide the Host card's 「⋯」 is to the touch, down the card's right edge: at least 44 by 44.
const hostMenuWidth = 44.0;

/// How wide the Host card's avatar is to the touch, from the card's left edge (inside its frame) to where its text
/// starts: the padding, the lamp's column and the gap after it.
const hostAvatarTouchWidth = 10.0 + 13 + 10;

/// What makes a [SessionCard] the Host's card (host-card spec §4): whose it is, its name, the model it is on (short:
/// Opus 5.5; null when not known), its picture (null: the maze).
class HostLook {
  const HostLook({required this.deviceId, required this.name, this.model, this.avatar});
  final String deviceId, name;
  final String? model;
  final Uint8List? avatar;
}

/// The Host card's title: 「名字 (模型)」, the model one size smaller and muted. Where it does not fit the name is cut
/// first (ending in …) and the model kept whole; where even 4 of the name's characters do not fit beside it, the
/// brackets go. No [model]: the name alone.
class HostTitle extends StatelessWidget {
  const HostTitle({super.key, required this.name, this.model, this.style});
  final String name;
  final String? model;
  final TextStyle? style;

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, box) {
        final t = RappTokens.of(context);
        final nameStyle = DefaultTextStyle.of(context).style.merge(style);
        final modelStyle =
            nameStyle.copyWith(fontSize: (nameStyle.fontSize ?? 14) - 2, color: t.muted, fontWeight: FontWeight.w400);
        Text named(String s) =>
            Text(s, key: const Key('host-title-name'), maxLines: 1, overflow: TextOverflow.ellipsis, style: nameStyle);
        final m = model;
        if (m == null || m.isEmpty) return named(name);
        final scaler = MediaQuery.textScalerOf(context);
        double width(String s, TextStyle style) {
          final p = TextPainter(text: TextSpan(text: s, style: style), textDirection: TextDirection.ltr, textScaler: scaler, maxLines: 1)
            ..layout();
          final w = p.width;
          p.dispose();
          return w;
        }

        final bracket = '($m)';
        final gap = width(' ', nameStyle);
        final room = box.maxWidth - gap - width(bracket, modelStyle);
        String? shown;
        if (width(name, nameStyle) <= room) {
          shown = name;
        } else {
          final chars = name.characters.toList();
          for (var n = chars.length - 1; n >= 4 && shown == null; n--) {
            final cut = '${chars.take(n).join().trimRight()}…';
            if (width(cut, nameStyle) <= room) shown = cut;
          }
        }
        if (shown == null) return named(name);
        return Row(
          crossAxisAlignment: CrossAxisAlignment.baseline,
          textBaseline: TextBaseline.alphabetic,
          children: [
            Flexible(child: named(shown)),
            SizedBox(width: gap),
            Text(bracket, maxLines: 1, style: modelStyle),
          ],
        );
      });
}

/// A card with a note line (spec §4.6): each card in a list takes the height its content needs.
const sessionBlockNoteHeight = 72.0;

/// The second line's row when a card has controls at its right end (the verb, the 「#」, 不锁屏): their tap targets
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

/// An item a card adds to its label menu after the label's own (a layout's 复制一份 and 删除).
class LabelMenuExtra {
  const LabelMenuExtra({required this.key, required this.label, required this.onPick});
  final Key key;
  final String label;
  final Future<void> Function() onPick;
}

/// The label menu's rows: 改标题和备注… (a dialog), and 还原 when there is a label (at once, no confirming: one tap),
/// then [extras]. What a row gives goes to [onLabelPick].
List<RappMenuItem<Object>> labelMenuItems(LabelEdit edit, {List<LabelMenuExtra> extras = const []}) => [
      RappMenuItem(key: const Key('label-edit'), value: 'edit', label: '改标题和备注…', enabled: !edit.offline),
      if (edit.label != null)
        RappMenuItem(key: const Key('label-reset'), value: 'reset', label: '还原', enabled: !edit.offline),
      for (final x in extras) RappMenuItem(key: x.key, value: x, label: x.label),
      if (edit.offline) const RappMenuItem.caption(label: '设备离线，连上后再改'),
    ];

/// The label menu's rows as buttons under a card's long-press detail ([CardDetailAction]), same keys.
List<CardDetailAction> labelDetailActions(LabelEdit edit) => [
      CardDetailAction(
        key: const Key('label-edit'),
        label: '改标题和备注…',
        enabled: !edit.offline,
        onPick: (c, _) => onLabelPick(c, 'edit', edit),
      ),
      if (edit.label != null)
        CardDetailAction(
          key: const Key('label-reset'),
          label: '还原',
          enabled: !edit.offline,
          onPick: (c, _) => onLabelPick(c, 'reset', edit),
        ),
    ];

/// Opens the label menu ([labelMenuItems]) at [at] (global).
Future<void> showLabelMenu(BuildContext context, Offset at, LabelEdit edit,
    {List<LabelMenuExtra> extras = const []}) async {
  final pick = await showRappMenu<Object>(
    context,
    position: menuAt(context, at),
    items: labelMenuItems(edit, extras: extras),
  );
  if (pick == null || !context.mounted) return;
  return onLabelPick(context, pick, edit);
}

/// Does what a row of [labelMenuItems] gave ([pick]).
Future<void> onLabelPick(BuildContext context, Object pick, LabelEdit edit) async {
  if (!context.mounted) return;
  if (pick is LabelMenuExtra) return pick.onPick();
  if (pick == 'edit') return labelEditAction(edit).onPick(context, Offset.zero);
  return resetLabel(edit);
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
    return AlertDialog(
      title: const Text('改标题和备注'),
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
              decoration: const InputDecoration(labelText: '标题'),
              onSubmitted: (_) => _save(),
            ),
            const SizedBox(height: 8),
            TextField(
              key: const Key('label-note'),
              controller: _note,
              maxLines: 1,
              decoration: const InputDecoration(labelText: '备注'),
              onSubmitted: (_) => _save(),
            ),
            const SizedBox(height: 8),
            Text('留空用默认：${widget.edit.defaultTitle}', style: TextStyle(color: t.muted)),
            if (_error != null)
              Padding(
                padding: const EdgeInsets.only(top: 6),
                child: Text(
                  _error!,
                  key: const Key('label-error'),
                  style: TextStyle(color: Theme.of(context).colorScheme.error),
                ),
              ),
          ],
        ),
      ),
      actions: [
        RappButton.secondary(key: const Key('label-cancel'), label: '取消', onPressed: () => Navigator.pop(context)),
        RappButton.secondary(key: const Key('label-save'), label: '保存', onPressed: _saving ? null : _save),
      ],
    );
  }
}

/// The one card frame every session card is (spec §7.8): the lamp (or [leading]), the title, [second] under it, the note
/// line when there is a [note], the line [by] (who opened it) when there is one, and [trailing] at the right. Dashed for
/// a session that is not open here. [middle] sits between the text and [trailing], on the card's own line (the 桌面 card's
/// 不锁屏); a long-press on a control in them is the control's ([CardControl]). With [menu] the card takes every gesture
/// through [CardGestures] (card-menu spec §2) and draws its 「⋯」 at the second line's right end. A card not on a
/// [menu] yet: with [labels] a right-click or a long-press opens the label menu, with [menuExtras] after its own items;
/// [onMenu] opens something else there instead (the 「#」 tick list). [mark] (the 「#」) is the right end.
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
    this.labels,
    this.menuExtras = const [],
    this.onMenu,
    this.mark,
    this.backdrop,
    this.border,
    this.titleColor,
    this.titleWrap = false,
    this.working,
    this.detail,
    this.detailActions = const [],
    this.host,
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

  /// The card's menu, which its 「⋯」, a long-press, a right-click and a screen reader open. With it [labels],
  /// [menuExtras], [onMenu], [mark], [detail] and [detailActions] stay empty.
  final CardMenu? menu;
  final LabelEdit? labels;
  final List<LabelMenuExtra> menuExtras;

  /// A right-click or a long-press, at the global position: in place of the label menu.
  final void Function(BuildContext context, Offset at)? onMenu;

  /// The 「#」 ([TagMark]), after [trailing]; null where there are no projects.
  final Widget? mark;
  final Decoration? backdrop;
  final Color? border;
  final Color? titleColor;

  /// The title wraps onto as many lines as it needs, and the card grows to fit (the 本机 终端 rows).
  final bool titleWrap;

  /// The program is working: the line along the bottom; null for every other card.
  final WorkingLine? working;

  /// What a long-press shows (card-lines spec, 长按): the card in full, with [detailActions] under it. A right-click
  /// still opens the menu ([onMenu], [labels]); with no menu it shows the detail too. Null: a long-press is the menu.
  final CardDetail? detail;

  /// The menu's actions, under the detail (项目…, 改标题和备注…).
  final List<CardDetailAction> detailActions;

  /// This is the Host's card (host-card spec §4): a bar down the left edge, the avatar (with the lamp in it) in the
  /// lamp's place, the Host's name and model for the title, and with [onMenu] a 「⋯」 at the title's end.
  final HostLook? host;

  @override
  Widget build(BuildContext context) {
    final m = this.menu;
    assert(
      m == null ||
          (labels == null &&
              menuExtras.isEmpty &&
              onMenu == null &&
              mark == null &&
              detail == null &&
              detailActions.isEmpty),
      'a card with a menu opens nothing else',
    );
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    final w = working;
    Widget lamp = StatusLamp(this.lamp);
    if (w != null) lamp = PantingLamp(active: w.strain == Strain.hard, pace: w.pace, child: lamp);
    final radius = BorderRadius.circular(t.r);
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
            : height - (dashed ? 0 : (selected ? 4 : 2));
    // The title has the card's whole width: what the card is about is what is read first. The controls (不锁屏,
    // the verb, the 「#」, the 「⋯」) sit at the right end of the second line, in a row a little taller than its text.
    final accessories = [
      if (middle case final c?) CardControl(child: c),
      if (trailing case final c?) CardControl(child: c),
      ?mark,
      if (m != null) const CardMoreGlyph(),
    ];
    final h = host;
    final hostOnMenu = onMenu;
    // The Host card's 「⋯」: drawn at the title's end, touched in a [hostMenuWidth] square at the card's top right
    // corner. The second line keeps the card's width and padding; only its controls keep clear of the square.
    final hostMenu = h != null && hostOnMenu != null;
    final rightPad = accessories.isEmpty ? 10.0 : 2.0;
    final menuSlot = hostMenu ? hostMenuWidth - rightPad : 0.0;
    // The text is in the card's own label ([spoken]); the controls keep theirs.
    final quiet = ExcludeSemantics(child: second);
    final Widget secondRow = accessories.isEmpty
        ? quiet
        : SizedBox(
            height: accessoryRowHeight,
            child: Row(children: [Expanded(child: quiet), ...accessories, if (hostMenu) SizedBox(width: menuSlot)]),
          );
    final titleStyle = TextStyle(color: titleColor ?? t.text, fontWeight: dashed ? null : FontWeight.w600);
    final Widget titleText = h == null
        ? Text(
            title,
            maxLines: titleWrap ? null : 1,
            overflow: titleWrap ? null : TextOverflow.ellipsis,
            style: titleStyle,
          )
        : HostTitle(name: h.name, model: h.model, style: titleStyle);
    // The Host's avatar has the lamp's column (13 wide, as on every card) with its centre where the lamp's is, so the
    // text lines up with every other card's; the lamp itself goes into the avatar.
    final lead = h == null
        ? leading ?? lamp
        : SizedBox(
            width: 13,
            height: hostCardAvatarSize,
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
    // 等你 and the like: the bar takes the border's warning colour.
    final b = border;
    final barColor = b != null && (b == t.accent || b == t.warn || b == t.danger) ? b : t.on;
    final body = ClipRRect(
      borderRadius: radius,
      child: Stack(
      children: [
        if (backdrop != null) Positioned.fill(child: DecoratedBox(decoration: backdrop!)),
        if (h != null)
          Positioned(left: 0, top: 0, bottom: 0, width: 4, child: Container(key: const Key('host-card-bar'), color: barColor)),
        Padding(
          padding: EdgeInsets.only(left: 10, right: rightPad, top: titleWrap ? wrapPad : 0, bottom: titleWrap ? wrapPad : 0),
          // A wrapping card is at least as tall as the others, its lamp and text centred in it; so is one with [by].
          child: ConstrainedBox(
            constraints: BoxConstraints(minHeight: minText),
            child: Row(
            children: [
              ExcludeSemantics(child: lead),
              const SizedBox(width: 10),
              Expanded(
                child: Column(
                  mainAxisSize: by == null ? MainAxisSize.max : MainAxisSize.min,
                  mainAxisAlignment: MainAxisAlignment.center,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    ExcludeSemantics(
                      child: Padding(
                        // Lined up with the second line's text, not the controls' row.
                        padding: EdgeInsets.only(right: accessories.isEmpty || hostMenu ? 0 : 8),
                        child: hostMenu
                            ? Row(children: [
                                Expanded(child: titleText),
                                SizedBox(
                                  width: menuSlot,
                                  child: Padding(
                                    // Centred in the touch square.
                                    padding: EdgeInsets.only(right: hostMenuWidth / 2 - 9 - rightPad),
                                    child: Align(
                                      alignment: Alignment.centerRight,
                                      child: Icon(Icons.more_horiz, size: 18, color: t.muted),
                                    ),
                                  ),
                                ),
                              ])
                            : titleText,
                      ),
                    ),
                    secondRow,
                    for (final (line, wrap) in [
                      if (note.isNotEmpty) (note, false),
                      if (by case final words?) (words, titleWrap),
                    ])
                      ExcludeSemantics(
                        child: Tooltip(
                          message: line,
                          triggerMode: TooltipTriggerMode.manual,
                          child: Text(line,
                              maxLines: wrap ? null : 1, overflow: wrap ? null : TextOverflow.ellipsis, style: small),
                        ),
                      ),
                  ],
                ),
              ),
            ],
          ),
          ),
        ),
        if (w != null) Positioned(left: 0, right: 0, bottom: 0, child: WorkingLineBar(w)),
        // The avatar opens the Host's settings (spec §4), touched down the card's whole height from the edge to where
        // the text starts; that tap does not open the card.
        if (h != null)
          Positioned(
            left: 0,
            top: 0,
            bottom: 0,
            width: hostAvatarTouchWidth,
            child: Semantics(
              button: true,
              label: '${h.name} 的设置',
              child: InkWell(
                key: Key('host-card-avatar-${h.deviceId}'),
                onTap: () => openHostSettings(context, h.deviceId),
              ),
            ),
          ),
        if (hostMenu)
          Positioned(
            right: 0,
            top: 0,
            width: hostMenuWidth,
            height: hostMenuWidth,
            child: Semantics(
              button: true,
              label: '${h.name} 的菜单',
              child: Builder(
                builder: (strip) => InkWell(
                  key: Key('host-card-menu-${h.deviceId}'),
                  onTap: () {
                    final box = strip.findRenderObject()! as RenderBox;
                    hostOnMenu(context, box.localToGlobal(box.size.center(Offset.zero)));
                  },
                ),
              ),
            ),
          ),
      ],
      ),
    );
    final framed = dashed
        ? CustomPaint(key: frameKey, foregroundPainter: DashedOutline(border ?? t.line, t.r), child: body)
        : Container(
            key: frameKey,
            decoration: t.panelBox().copyWith(
              border: Border.all(color: border ?? t.line, width: selected ? 2 : 1),
            ),
            child: body,
          );
    final label = [if (h != null) 'Host，$spoken' else spoken, if (note.isNotEmpty) note, ?by].join('，');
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
    final d = detail;
    final show = d == null ? null : (BuildContext c, Offset at) => showCardDetail(c, d, at: at, actions: detailActions);
    Widget card = Semantics(
      button: onTap != null,
      selected: selected,
      label: label,
      container: true,
      onTap: onTap,
      // A screen reader's long-press opens the detail too, from the card's middle.
      onLongPress: show == null
          ? null
          : () {
              final box = context.findRenderObject() as RenderBox?;
              show(context, box == null ? Offset.zero : box.localToGlobal(box.size.center(Offset.zero)));
            },
      child: Material(
        type: MaterialType.transparency,
        child: onTap == null ? framed : InkWell(onTap: onTap, borderRadius: radius, child: framed),
      ),
    );
    final l = labels;
    final menu = onMenu ?? (l == null ? null : (c, at) => showLabelMenu(c, at, l, extras: menuExtras));
    final press = show ?? menu;
    final secondary = menu ?? show;
    if (press != null) {
      card = GestureDetector(
        behavior: HitTestBehavior.opaque,
        onSecondaryTapUp: secondary == null ? null : (e) => secondary(context, e.globalPosition),
        onLongPressStart: (e) => press(context, e.globalPosition),
        child: card,
      );
    }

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
List<({T item, int depth, String? by})> nestItems<T>(
  MainState state,
  List<T> items, {
  required String Function(T) device,
  required String Function(T) term,
}) =>
    [
      for (final (:item, :depth) in nestTerms(items, keyOf: (x) => '${device(x)}/${term(x)}', byOf: (x) {
        final by = state.termByOf(device(x), term(x));
        return by == null ? null : nestBy(by, device: device(x), parentLives: state.parentLives(by));
      }))
        (item: item, depth: depth, by: _openedBy(state, device(item), term(item), nested: depth > 0)),
    ];

/// [nestItems] of [SessionBlock]s' [entries].
List<({SessionEntry entry, int depth, String? by})> nestEntries(MainState state, List<SessionEntry> entries) => [
      for (final (:item, :depth, :by) in nestItems(state, entries, device: (e) => e.id, term: (e) => e.app))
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

  /// The Host's card (host-card spec §4): its look, and its menu ([showHostCardMenu]) before the card's own rows.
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

  CardPart get _status {
    if (entry.viewOnly) return const CardPart(otherUserCardText);
    final ps = _ps;
    if (ps != null) return programPart(ps);
    return switch (entry.standby) {
      Standby.stopped => const CardPart('已停止'),
      Standby.open => const CardPart('没有打开'),
      // Another device has it open: not open here, plainly (the next part says where); nothing takes it back by itself.
      null when entry.takenOver => const CardPart('没在本机打开'),
      null => switch (entry.lamp) {
        Lamp.disconnected => CardPart(entry.reason == null ? '已断开' : '已断开：${entry.reason}'),
        final l => lampPart(l),
      },
    };
  }

  /// The card's two lines (card-lines spec): the label, else a GUI window's title, else the session's name; then
  /// `program · status · terminal · device · where else it is open`.
  CardLines _lines(int windows) {
    final label = entry.label?.title;
    final window = _cli ? null : state.windowTitleOf(entry.key);
    final row = _cli ? state.termRowFor(entry.id, entry.app) : null;
    final ps = _ps;
    return cardLines(
      title: firstTitle([title, label, window], entry.title),
      kind: _cli ? CardKind.cli : CardKind.gui,
      program: _cli ? (entry.program ?? ps?.app) : guiAppName(entry.app, entry.appName),
      // A card open elsewhere says where in place of 没有打开.
      status: entry.openOn != null && ps == null ? null : _status,
      extraStatus: [
        if (ps != null && entry.inferred) const CardPart('推断'),
        if (entry.takenOver && entry.reason != null) CardPart(entry.reason!),
      ],
      where: _cli ? (row == null ? null : termDisplayName(row.name, row.host)) : windowsWord(windows),
      others: [if (showDevice || entry.openOn != null) entry.device, ?entry.openOn, ...more],
      message: programMessage(ps),
    );
  }

  /// The long-press detail: [lines] in full, then what the card does not say: the title a label hides (the
  /// program's or the window's own, the session's name), the device where the line does not name it, the traffic,
  /// who opened it.
  CardDetail _detail(CardLines lines, {required bool rate}) {
    final title = lines.title;
    final own = _cli ? state.termRowFor(entry.id, entry.app)?.shown : state.windowTitleOf(entry.key);
    final ownWord = own?.trim();
    final named = lines.facts.any((f) => f.value == entry.device);
    return CardDetail(
      lines: lines,
      note: entry.note,
      facts: [
        if (ownWord != null && ownWord.isNotEmpty && ownWord != title) CardFact(_cli ? '程序标题' : '窗口标题', ownWord),
        if (entry.defaultTitle != title && entry.defaultTitle != ownWord) CardFact('名称', entry.defaultTitle),
        if (!named) CardFact('设备', entry.device),
        if (rate) CardFact('网速', formatRate(entry.bytesPerSecond ?? 0)),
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
    final lines = _lines(standby == null ? state.windowsOf(entry.key) : 0);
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
    // With projects: the projects part of the menu (the Host's card: still its 「#」 and tick list).
    final tagged = state.projects.isNotEmpty;
    Future<void> tagList(BuildContext context, Offset at) =>
        showTagList(context, at, state: state, sessionKey: entry.key, app: MainState.appRefOf(entry));

    final verb = switch (standby) {
      Standby.stopped => '启动',
      Standby.open => '打开',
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
    final detail = _detail(lines, rate: rate);
    // Every card but the Host's: one menu (card-menu spec §4), 改标题和备注… first where the device keeps labels,
    // else 详情….
    final menu = h != null
        ? null
        : CardMenu(
            detail: detail,
            primary: labels != null ? labelEditAction(labels) : detailAction(detail),
            actions: [if (verb != null && canAct) openAction(verb, onTap)],
            labels: labels,
            projects: tagged ? ProjectTarget.session(state, entry.key, MainState.appRefOf(entry)) : null,
          );
    final card = KeyedSubtree(
      key: Key('$keyPrefix-${entry.key}'),
      child: SessionCard(
        menu: menu,
        detail: h == null ? null : detail,
        detailActions: h == null
            ? const []
            : [
                ...hostDetailActions(state, h.deviceId),
                if (tagged)
                  CardDetailAction(key: const Key('detail-tags'), label: '项目…', onPick: (c, at) => tagList(c, at)),
                if (labels != null) ...labelDetailActions(labels),
              ],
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
          if (verb != null && canAct) '点按$verb',
        ].join('，'),
        onTap: canAct ? onTap : null,
        labels: h == null ? null : labels,
        mark: h != null && tagged
            ? TagMark(
                count: state.tagsOfSession(entry.key).length,
                markKey: Key('tag-$keyPrefix-${entry.key}'),
                onTap: (at) => tagList(context, at),
              )
            : null,
        onMenu: h != null
            ? (c, at) => showHostCardMenu(c, state, h.deviceId, at,
                    rest: [
                      if (tagged)
                        const RappMenuItem<Object>(key: Key('host-menu-tags'), value: _tagsPick, label: '项目…'),
                      if (labels != null) ...labelMenuItems(labels),
                    ],
                    onRest: (pick) async {
                      if (pick == _tagsPick) return tagList(c, at);
                      if (labels != null) return onLabelPick(c, pick, labels);
                    })
            : null,
        host: h,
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

/// The Host card menu's 项目… row: the tick list, as the 「#」 opens it.
const _tagsPick = 'tags';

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
    this.role = '常用',
    this.state,
  });
  final AppRef favorite;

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

  /// What the screen reader says first: 「常用」, or empty for a device's default 终端 and 桌面 cards.
  final String role;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    final radius = BorderRadius.circular(t.r);
    final s = state;
    final kind = _launcherKind(favorite.bundle);
    // A 常用 tile's menu (card-menu spec §4): 打开 first, 详情… (it is no session yet: no label), the projects part.
    final menu = s == null
        ? null
        : CardMenu(
            detail: CardDetail(lines: cardLines(title: label, kind: kind, others: [?device])),
            primary: openAction('打开', onTap ?? () {}, enabled: onTap != null),
            projects: s.projects.isEmpty ? null : ProjectTarget.session(s, favorite.key, favorite),
          );
    final spoken =
        '${role.isEmpty ? '' : '$role '}$label，${cardKindWord(kind)}，${device == null ? '' : '$device，'}${onTap != null ? '点按$verb' : '现在打不开'}';
    final content = CustomPaint(
      foregroundPainter: DashedOutline(t.line, t.r),
      child: Padding(
        padding: EdgeInsets.only(left: 10, right: menu != null ? 2 : 10),
        child: Row(
          children: [
            const ExcludeSemantics(child: StatusLamp(Lamp.notOpened)),
            const SizedBox(width: 10),
            Expanded(
              child: ExcludeSemantics(
                child: Column(
                  mainAxisAlignment: MainAxisAlignment.center,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    // A launcher has no status yet: the CLI / GUI glyph stands in front of its name.
                    Row(children: [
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
                    if (device != null) Text(device!, maxLines: 1, overflow: TextOverflow.ellipsis, style: small),
                  ],
                ),
              ),
            ),
            if (middle case final c?) CardControl(child: c),
            if (onTap != null) ExcludeSemantics(child: Text(verb, style: small)),
            if (menu != null) const CardMoreGlyph(),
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
