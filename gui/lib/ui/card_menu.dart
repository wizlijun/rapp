// The one menu every card opens (card-menu spec §2–§3): a tap on a card goes into its session; its 「⋯」, a
// long-press, a right-click and a screen reader's 「菜单」 all open this one menu, the default item first. A card only
// describes its menu ([CardMenu]); [CardGestures] takes the gestures and [showCardMenu] lays it out: the card's preview
// (not on a right-click), the default item, the card's own items, the label rows and 详情…, then what loses something
// or cuts someone off, last and in red. On a wide window it opens where it was asked for; on a phone it rises from
// the bottom.
import 'dart:async' show unawaited;
import 'dart:math' as math;

import 'package:flutter/foundation.dart' show TargetPlatform, defaultTargetPlatform;
import 'package:flutter/gestures.dart' show LongPressGestureRecognizer;
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart'
    show BoxHitTestEntry, BoxHitTestResult, BoxParentData, PipelineOwner, RenderObjectWithChildMixin, RenderPointerListener, RenderProxyBox;
import 'package:flutter/semantics.dart' show CustomSemanticsAction;
import 'package:flutter/services.dart';

import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../l10n/words.dart';
import 'card_detail.dart';
import 'card_lines.dart' show CardKindIcon;
import 'project_tags.dart' show ProjectSection, ProjectTarget, withProjectHold;
import 'session_block.dart' show LabelDialog, LabelEdit;
import 'tokens.dart';
import 'popup_motion.dart';

/// Told of every card the person acts on: a tap on it, or a row picked from its menu (pos report spec §6). Set once
/// by the app ([MainState]); it must return at once (the card does not wait for it).
VoidCallback? onCardAction;

/// Tells [onCardAction], if anyone listens; never throws.
void cardActed() {
  try {
    onCardAction?.call();
  } catch (_) {}
}

/// A row of a card's menu: [onPick] runs once the menu is gone, with the card's context (or, the card gone, the
/// navigator's) and where the menu was opened (global; a list opens there).
class CardMenuAction {
  const CardMenuAction(
      {required this.key, required this.label, required this.onPick, this.enabled = true, this.lead, this.note});
  final Key key;
  final String label;
  final Future<void> Function(BuildContext context, Offset at) onPick;

  /// False: the row is grey and a tap does nothing.
  final bool enabled;

  /// Before the label (a mark of its own).
  final Widget? lead;

  /// A line of small words under the row: why it is grey (「这台要先升级」).
  final String? note;
}

/// What a card's menu holds (spec §3.2): [detail] for the preview and 「详情…」, the default item [primary] first, the
/// card's own [actions], the label rows ([labels]) and 「详情…」 (when [offerDetail]), the projects part for [projects]
/// (spec §3.3; none while there is no project), then [destructive] last in red.
class CardMenu {
  const CardMenu({
    this.detail,
    this.primary,
    this.actions = const [],
    this.destructive = const [],
    this.labels,
    this.offerDetail = true,
    this.projects,
  });
  final CardDetail? detail;
  final CardMenuAction? primary;
  final List<CardMenuAction> actions;
  final List<CardMenuAction> destructive;
  final LabelEdit? labels;
  final bool offerDetail;
  final ProjectTarget? projects;
}

/// The menu's groups in order, each under a thin rule; an empty one is not drawn. The default item is not repeated
/// among the label rows and 「详情…」.
({List<CardMenuAction> first, List<CardMenuAction> own, List<CardMenuAction> notes, List<CardMenuAction> danger})
    cardMenuGroups(CardMenu m) {
  final d = m.detail;
  final primary = m.primary;
  return (
    first: [?primary],
    own: m.actions,
    notes: [
      for (final a in [...labelActions(m.labels), if (m.offerDetail && d != null) detailAction(d)])
        if (a.key != primary?.key) a,
    ],
    danger: m.destructive,
  );
}

final _labelKeys = {const Key('label-edit'), const Key('label-reset')};

/// Words made outside a widget, in the app's language.
UiAL10n get _words => lookupUiAL10n(currentLanguage.locale);

/// 「改标题和备注…」: the label dialog. Grey while the device is off line.
CardMenuAction labelEditAction(LabelEdit e) => CardMenuAction(
      key: const Key('label-edit'),
      label: _words.cardMenuEditLabel,
      enabled: !e.offline,
      onPick: (c, _) => showDialog<void>(context: c, animationStyle: popupMotion(c), builder: (_) => LabelDialog(edit: e)),
    );

/// The label rows: 「改标题和备注…」, and 「还原」 when there is a label (at once, no confirming); both grey while the
/// device is off line. None without [e].
List<CardMenuAction> labelActions(LabelEdit? e) => [
      if (e != null) labelEditAction(e),
      if (e != null && e.label != null)
        CardMenuAction(
          key: const Key('label-reset'),
          label: _words.cardMenuReset,
          enabled: !e.offline,
          onPick: (_, _) => resetLabel(e),
        ),
    ];

/// Takes the label off, and says so (or why not).
Future<void> resetLabel(LabelEdit e) async {
  try {
    await e.reset();
    e.say(_words.cardMenuResetDone(e.defaultTitle));
  } catch (err) {
    e.say(_words.cardMenuResetFailed('$err'));
  }
}

/// 「详情…」: the card in full ([showCardDetail]).
CardMenuAction detailAction(CardDetail d) => CardMenuAction(
      key: const Key('menu-detail'),
      label: _words.cardMenuDetail,
      onPick: (c, at) => showCardDetail(c, d, at: at),
    );

/// 「复位窗口」 of a text terminal (SF-261211-03): its window to the top left of its screen and the standard size, then
/// the size it is looked at.
CardMenuAction termResetAction(VoidCallback onReset) => CardMenuAction(
      key: const Key('menu-term-reset'),
      label: _words.cardMenuResetWindow,
      onPick: (_, _) async => onReset(),
    );

/// The card's tap as a row ([verb]: 「打开」, 「启动」).
CardMenuAction openAction(String verb, VoidCallback onTap, {bool enabled = true}) => CardMenuAction(
      key: const Key('menu-open'),
      label: verb,
      enabled: enabled,
      onPick: (_, _) async => onTap(),
    );

/// How wide the menu is on a wide window.
const _menuWidth = 280.0;

/// Opens [menu] at [at] (global): beside it on a window at least [cardDetailSheetBelow] wide, else a sheet from the
/// bottom. [preview]: the card's fixed preview on top (not on a right-click). A tap outside or Esc closes it; a row
/// closes it, and once it is gone the row's [CardMenuAction.onPick] runs. Done once that is done. Until then the card
/// of [CardMenu.projects] stays where it is ([withProjectHold]).
Future<void> showCardMenu(BuildContext context, Offset at, CardMenu menu, {bool preview = true}) async {
  final nav = Navigator.of(context);
  final wide = MediaQuery.sizeOf(context).width >= cardDetailSheetBelow;
  final themes = InheritedTheme.capture(from: context, to: nav.context);
  final body = _CardMenuBody(menu: menu, preview: preview, wide: wide);
  final TransitionRoute<CardMenuAction> route;
  if (wide) {
    final box = nav.context.findRenderObject() as RenderBox?;
    route = _CardMenuRoute<CardMenuAction>(
      at: box == null ? at : box.globalToLocal(at),
      label: MaterialLocalizations.of(context).modalBarrierDismissLabel,
      builder: (_) => themes.wrap(body),
    );
  } else {
    route = ModalBottomSheetRoute<CardMenuAction>(
      sheetAnimationStyle: popupMotion(context),
      showDragHandle: true,
      isScrollControlled: true,
      capturedThemes: themes,
      builder: (c) => CallbackShortcuts(
        bindings: {const SingleActivator(LogicalKeyboardKey.escape): () => Navigator.maybePop(c)},
        child: body,
      ),
    );
  }
  final target = menu.projects;
  await withProjectHold(target, target?.name ?? '', () async {
    _openMenu = route;
    final picked = await nav.push(route);
    if (identical(_openMenu, route)) _openMenu = null;
    if (picked == null) return;
    cardActed();
    // Off the screen first: what the row opens (a dialog, a list) comes up over the card, not over the menu.
    await route.completed;
    await picked.onPick(context.mounted ? context : nav.context, at);
  });
}

/// The card menu last opened ([showCardMenu]) while it is up.
TransitionRoute<CardMenuAction>? _openMenu;

/// Closes the card menu that is up, if one is, picking nothing (a long-press that goes on to drag the card, adopt-term
/// spec §2.2.1); whether one was.
bool closeCardMenu() {
  final r = _openMenu;
  _openMenu = null;
  final nav = r?.navigator;
  if (r == null || nav == null || !r.isActive) return false;
  nav.removeRoute(r);
  return true;
}

/// A next level of the menu on a wide window ([child]: the projects part folded into 「显示在 ▸」), laid at [at]
/// (global: the right end of the row that opened it). A tap outside, Esc or the left arrow closes it.
Future<void> showCardSubmenu(BuildContext context, Offset at, Widget child) {
  final nav = Navigator.of(context);
  final themes = InheritedTheme.capture(from: context, to: nav.context);
  final box = nav.context.findRenderObject() as RenderBox?;
  return nav.push(_CardMenuRoute<void>(
    at: box == null ? at : box.globalToLocal(at),
    label: MaterialLocalizations.of(context).modalBarrierDismissLabel,
    builder: (c) => themes.wrap(_MenuPanel(
      key: const Key('card-submenu'),
      child: _MenuKeys(
        back: () => Navigator.pop(c),
        child: SingleChildScrollView(padding: const EdgeInsets.symmetric(vertical: 4), child: child),
      ),
    )),
  ));
}

/// Turns the menu's sheet (a phone) to [page], a back arrow on top that turns it back. False where the menu is not a
/// sheet (a wide window: open a submenu, [showCardSubmenu]).
bool openCardMenuPage(BuildContext context, Widget page) {
  final menu = context.findAncestorStateOfType<_CardMenuBodyState>();
  if (menu == null || menu.widget.wide) return false;
  menu.open(page);
  return true;
}

/// The menu on a wide window: no shade, gone on a tap outside or Esc, laid at [at] and kept on screen.
class _CardMenuRoute<T> extends PopupRoute<T> {
  _CardMenuRoute({required this.at, required this.label, required this.builder});
  final Offset at;
  final String label;
  final WidgetBuilder builder;

  @override
  Color? get barrierColor => null;

  @override
  bool get barrierDismissible => true;

  @override
  String? get barrierLabel => label;

  @override
  Duration get transitionDuration => Duration.zero;

  @override
  Widget buildPage(BuildContext context, Animation<double> animation, Animation<double> secondaryAnimation) =>
      CustomSingleChildLayout(delegate: _At(at), child: Builder(builder: builder));
}

class _At extends SingleChildLayoutDelegate {
  _At(this.at);
  final Offset at;
  static const margin = 8.0;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints constraints) =>
      BoxConstraints.loose(constraints.biggest).deflate(const EdgeInsets.all(margin));

  @override
  Offset getPositionForChild(Size size, Size child) {
    var x = at.dx, y = at.dy;
    if (x + child.width > size.width - margin) x = size.width - margin - child.width;
    if (y + child.height > size.height - margin) y = at.dy - child.height;
    return Offset(math.max(margin, x), math.max(margin, y));
  }

  @override
  bool shouldRelayout(_At old) => old.at != at;
}

/// The menu itself: the preview (fixed), then the rows (they scroll when they do not fit). Focus starts on the first
/// row; up and down walk the rows, Enter picks. On a phone's sheet the projects part folded into 「显示在 ▸」 opens as
/// a page of the sheet ([openCardMenuPage]).
class _CardMenuBody extends StatefulWidget {
  const _CardMenuBody({required this.menu, required this.preview, required this.wide});
  final CardMenu menu;
  final bool preview, wide;

  static const rowHeight = 44.0;

  @override
  State<_CardMenuBody> createState() => _CardMenuBodyState();
}

class _CardMenuBodyState extends State<_CardMenuBody> {
  /// The page the sheet is turned to; null: the menu.
  Widget? _page;

  void open(Widget page) => setState(() => _page = page);

  void _back() => setState(() => _page = null);

  /// [page] in the sheet, a back arrow (and the left arrow) to the menu.
  Widget _sheetPage(BuildContext context, Widget page) => SafeArea(
        key: const Key('card-menu'),
        child: _MenuKeys(
          back: _back,
          focus: false,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Align(
                alignment: Alignment.centerLeft,
                child: IconButton(
                  key: const Key('card-menu-back'),
                  autofocus: true,
                  tooltip: MaterialLocalizations.of(context).backButtonTooltip,
                  icon: const Icon(Icons.arrow_back),
                  onPressed: _back,
                ),
              ),
              Flexible(child: SingleChildScrollView(padding: const EdgeInsets.only(bottom: 4), child: page)),
            ],
          ),
        ),
      );

  @override
  Widget build(BuildContext context) {
    if (_page case final page?) return _sheetPage(context, page);
    final menu = widget.menu;
    final wide = widget.wide;
    final t = RappTokens.of(context);
    final theme = Theme.of(context);
    final rule = Divider(height: 9, thickness: t.stroke, color: t.line);
    final g = cardMenuGroups(menu);
    final groups = [
      for (final (list, danger) in [(g.first, false), (g.own, false), (g.notes, false), (g.danger, true)])
        if (list.isNotEmpty) (list, danger),
    ];
    // 「设备离线，连上后再改」 goes under the last label row, wherever it falls (the default item may be one).
    final offline = menu.labels?.offline ?? false;
    final lastLabel = !offline
        ? null
        : [for (final (list, _) in groups) ...list].where((a) => _labelKeys.contains(a.key)).lastOrNull;
    final base = theme.popupMenuTheme.labelTextStyle?.resolve(const {}) ?? theme.textTheme.labelLarge;
    var focused = false;
    Widget row(CardMenuAction a, bool danger) {
      final autofocus = !focused && a.enabled;
      if (autofocus) focused = true;
      return Semantics(
        button: true,
        enabled: a.enabled,
        child: InkWell(
          key: a.key,
          autofocus: autofocus,
          onTap: a.enabled ? () => Navigator.pop(context, a) : null,
          child: SizedBox(
            height: _CardMenuBody.rowHeight,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 12),
              child: Row(children: [
                if (a.lead case final lead?) ...[lead, const SizedBox(width: 8)],
                Expanded(
                  child: Text(
                    a.label,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: base?.copyWith(color: !a.enabled ? t.muted : (danger ? t.danger : t.text)),
                  ),
                ),
              ]),
            ),
          ),
        ),
      );
    }

    List<Widget> rowsOf(List<CardMenuAction> list, bool danger) => [
          for (final a in list) ...[
            row(a, danger),
            if (a.note case final note?)
              Padding(
                key: ValueKey('menu-note-${a.key}'),
                padding: const EdgeInsets.fromLTRB(12, 0, 12, 8),
                child: Text(note, style: theme.textTheme.bodySmall?.copyWith(color: t.muted)),
              ),
            if (identical(a, lastLabel))
              Padding(
                padding: const EdgeInsets.fromLTRB(12, 0, 12, 8),
                child: Text(context.uiAWords.cardMenuOfflineNote, style: theme.textTheme.bodySmall?.copyWith(color: t.muted)),
              ),
          ],
        ];

    // The projects part goes after the label rows and 「详情…」, before the red ones.
    final target = menu.projects;
    final blocks = [
      for (final (list, danger) in groups)
        if (!danger) rowsOf(list, false),
      if (target != null && target.state.projects.isNotEmpty) [ProjectSection(target: target)],
      for (final (list, danger) in groups)
        if (danger) rowsOf(list, true),
    ];
    final rows = <Widget>[
      for (final (i, block) in blocks.indexed) ...[
        if (i > 0) rule,
        ...block,
      ],
    ];
    final d = menu.detail;
    final top = widget.preview && d != null;
    final side = wide ? 12.0 : 20.0;
    final content = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (top) ...[
          Padding(padding: EdgeInsets.fromLTRB(side, wide ? 10 : 0, side, 8), child: CardPreview(d)),
          if (rows.isNotEmpty) rule,
        ],
        Flexible(
          child: SingleChildScrollView(
            padding: EdgeInsets.only(top: top ? 0 : 4, bottom: 4),
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: rows),
          ),
        ),
      ],
    );
    // No row to start on (only the projects part, or every row grey): the menu as a whole, so the keys still work.
    final walk = _MenuKeys(focus: !focused, child: content);
    if (!wide) return SafeArea(key: const Key('card-menu'), child: walk);
    return _MenuPanel(key: const Key('card-menu'), child: walk);
  }
}

/// The menu's keys: up and down walk the rows; the left arrow goes [back] (from a page or a submenu). With [focus],
/// focus starts on the whole, for when no row takes it.
class _MenuKeys extends StatelessWidget {
  const _MenuKeys({required this.child, this.back, this.focus = true});
  final Widget child;
  final VoidCallback? back;
  final bool focus;

  @override
  Widget build(BuildContext context) {
    Widget keys = Shortcuts(
      shortcuts: const {
        SingleActivator(LogicalKeyboardKey.arrowDown): NextFocusIntent(),
        SingleActivator(LogicalKeyboardKey.arrowUp): PreviousFocusIntent(),
      },
      child: Focus(
        autofocus: focus,
        canRequestFocus: focus,
        skipTraversal: true,
        child: FocusTraversalGroup(child: child),
      ),
    );
    if (back case final back?) {
      keys = CallbackShortcuts(bindings: {const SingleActivator(LogicalKeyboardKey.arrowLeft): back}, child: keys);
    }
    return keys;
  }
}

/// The menu's panel on a wide window: the popup menu's colour, shape and shadow, [_menuWidth] wide.
class _MenuPanel extends StatelessWidget {
  const _MenuPanel({super.key, required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final popup = Theme.of(context).popupMenuTheme;
    return Material(
      color: popup.color ?? RappTokens.of(context).bg,
      shape: popup.shape,
      elevation: popup.elevation ?? 8,
      shadowColor: popup.shadowColor,
      clipBehavior: Clip.antiAlias,
      child: SizedBox(width: _menuWidth, child: child),
    );
  }
}

/// The card in short at the top of its menu (spec §3.1): a fixed block that never scrolls. The title in at most two
/// lines, the second line in at most two, the note in one; what does not fit ends in an ellipsis. 「详情…」 shows it
/// all.
class CardPreview extends StatelessWidget {
  const CardPreview(this.detail, {super.key = const Key('card-menu-preview')});
  final CardDetail detail;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final theme = Theme.of(context).textTheme;
    final muted = theme.bodySmall?.copyWith(color: t.muted);
    final lines = detail.lines;
    final kind = lines.kind;
    final second = lines.second;
    final note = detail.note.trim();
    return Semantics(
      container: true,
      label: detail.spoken,
      child: ExcludeSemantics(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              lines.title,
              key: const Key('card-menu-preview-title'),
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              style: theme.titleMedium?.copyWith(fontWeight: FontWeight.w600),
            ),
            if (second.isNotEmpty || kind != null) ...[
              const SizedBox(height: 4),
              Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                if (kind != null) ...[
                  Padding(padding: const EdgeInsets.only(top: 1), child: CardKindIcon(kind, size: 14, color: t.muted)),
                  const SizedBox(width: 6),
                ],
                Expanded(
                  child: Text(
                    second,
                    key: const Key('card-menu-preview-second'),
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: muted,
                  ),
                ),
              ]),
            ],
            if (note.isNotEmpty) ...[
              const SizedBox(height: 4),
              Text(note,
                  key: const Key('card-menu-preview-note'), maxLines: 1, overflow: TextOverflow.ellipsis, style: muted),
            ],
          ],
        ),
      ),
    );
  }
}

/// How wide and tall a card's 「⋯」 is to the touch: 44 by 44 at the card's right edge, centred on the line the 「⋯」 is
/// drawn on and kept inside the card; the card's height where that is less.
const cardMoreSize = 44.0;

/// How big the 「⋯」 is drawn, and how wide a slot it takes at the end of its line (the touch area stays [cardMoreSize]).
const cardMoreGlyphSize = 14.0;
const cardMoreGlyphWidth = 24.0;

/// The key of a card's 「⋯」 touch area, from its frame's: 'frame-block-m1/a' → 'more-block-m1/a', 'host-card-m1' →
/// 'more-host-card-m1'. Frame keys are string keys.
Key moreKeyOf(Key frameKey) {
  final v = (frameKey as ValueKey<String>).value;
  return ValueKey<String>('more-${v.startsWith('frame-') ? v.substring('frame-'.length) : v}');
}

/// The 「⋯」 as a card draws it, at the right end of its second line; the touch is [CardGestures]', whose 44×44 area
/// follows where this is drawn.
class CardMoreGlyph extends StatelessWidget {
  const CardMoreGlyph({super.key});

  @override
  Widget build(BuildContext context) => _GlyphMark(
        anchor: context.dependOnInheritedWidgetOfExactType<_MoreScope>()?.anchor,
        child: ExcludeSemantics(
          child: SizedBox(
            width: cardMoreGlyphWidth,
            child: Center(child: Icon(Icons.more_horiz, size: cardMoreGlyphSize, color: RappTokens.of(context).muted)),
          ),
        ),
      );
}

/// Where a card's 「⋯」 is drawn: the box its [CardMoreGlyph] puts in, for the card's touch area to follow.
class _MoreAnchor {
  RenderBox? glyph;
}

/// Hands a card's [_MoreAnchor] down to its [CardMoreGlyph].
class _MoreScope extends InheritedWidget {
  const _MoreScope({required this.anchor, required super.child});
  final _MoreAnchor anchor;

  @override
  bool updateShouldNotify(_MoreScope oldWidget) => oldWidget.anchor != anchor;
}

/// Puts the 「⋯」's box in its card's [anchor] while it is on screen.
class _GlyphMark extends SingleChildRenderObjectWidget {
  const _GlyphMark({required this.anchor, required Widget super.child});
  final _MoreAnchor? anchor;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderGlyphMark(anchor);

  @override
  void updateRenderObject(BuildContext context, _RenderGlyphMark renderObject) => renderObject.anchor = anchor;
}

class _RenderGlyphMark extends RenderProxyBox {
  _RenderGlyphMark(this._anchor);
  _MoreAnchor? _anchor;

  set anchor(_MoreAnchor? a) {
    if (a == _anchor) return;
    _leave();
    _anchor = a;
    if (attached) a?.glyph = this;
  }

  void _leave() {
    if (_anchor?.glyph == this) _anchor!.glyph = null;
  }

  @override
  void attach(PipelineOwner owner) {
    super.attach(owner);
    _anchor?.glyph = this;
  }

  @override
  void detach() {
    _leave();
    super.detach();
  }
}

/// The 「⋯」's touch area over a card (the card's size): [child], [cardMoreSize] square (the card's height where that is
/// less), at the right edge, its middle on the drawn 「⋯」's line and kept inside the card. Without a drawn 「⋯」 it sits in
/// the bottom-right corner. Where the 「⋯」 is is read once the card is laid out (when it paints and when it is hit), so
/// it takes no part in the layout.
class _MoreArea extends SingleChildRenderObjectWidget {
  const _MoreArea({required this.anchor, required Widget super.child});
  final _MoreAnchor anchor;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderMoreArea(anchor);

  @override
  void updateRenderObject(BuildContext context, _RenderMoreArea renderObject) => renderObject.anchor = anchor;
}

class _RenderMoreArea extends RenderBox with RenderObjectWithChildMixin<RenderBox> {
  _RenderMoreArea(this.anchor);
  _MoreAnchor anchor;

  @override
  void setupParentData(RenderObject child) {
    if (child.parentData is! BoxParentData) child.parentData = BoxParentData();
  }

  @override
  void performLayout() {
    size = constraints.biggest;
    final c = child;
    if (c == null) return;
    c.layout(BoxConstraints.tight(Size(math.min(cardMoreSize, size.width), math.min(cardMoreSize, size.height))),
        parentUsesSize: true);
    (c.parentData! as BoxParentData).offset = Offset(size.width - c.size.width, size.height - c.size.height);
  }

  /// Moves the area onto the drawn 「⋯」's line.
  void _follow() {
    final c = child, g = anchor.glyph;
    if (c == null || g == null || !g.attached || !g.hasSize || !attached) return;
    final mid = globalToLocal(g.localToGlobal(g.size.center(Offset.zero))).dy;
    final top = (mid - c.size.height / 2).clamp(0.0, size.height - c.size.height);
    (c.parentData! as BoxParentData).offset = Offset(size.width - c.size.width, top);
  }

  @override
  void paint(PaintingContext context, Offset offset) {
    final c = child;
    if (c == null) return;
    _follow();
    context.paintChild(c, offset + (c.parentData! as BoxParentData).offset);
  }

  @override
  bool hitTestChildren(BoxHitTestResult result, {required Offset position}) {
    final c = child;
    if (c == null) return false;
    _follow();
    final at = (c.parentData! as BoxParentData).offset;
    return result.addWithPaintOffset(
      offset: at,
      position: position,
      hitTest: (result, transformed) => c.hitTest(result, position: transformed),
    );
  }

  /// Only the area itself is hit, not the card under it.
  @override
  bool hitTest(BoxHitTestResult result, {required Offset position}) {
    if (!size.contains(position)) return false;
    if (!hitTestChildren(result, position: position)) return false;
    result.add(BoxHitTestEntry(this, position));
    return true;
  }

  @override
  void applyPaintTransform(RenderBox child, Matrix4 transform) {
    final o = (child.parentData! as BoxParentData).offset;
    transform.translateByDouble(o.dx, o.dy, 0, 1);
  }
}

/// A card whose long-press may go on to drag it (adopt-term spec §2.2.1), as [CardHoldScope] says to its [CardGestures]: while
/// [deferMenu], a long-press only buzzes, and the menu opens when the finger lifts, unless the press went on to drag the card
/// ([dragged]). The menu cannot open while the finger is still down: opening it (a route) cancels every pointer that is down,
/// and the drag with it.
class CardHold {
  bool deferMenu = false;
  bool dragged = false;
}

class CardHoldScope extends InheritedWidget {
  const CardHoldScope({super.key, required this.hold, required super.child});
  final CardHold hold;

  static CardHold? maybeOf(BuildContext context) => context.dependOnInheritedWidgetOfExactType<CardHoldScope>()?.hold;

  @override
  bool updateShouldNotify(CardHoldScope old) => !identical(old.hold, hold);
}

/// Every card's gestures in one place (spec §2): a tap is [onTap]; with a [menu], the 「⋯」 area (44×44 at the right
/// edge, centred on the line the card's [CardMoreGlyph] is drawn on, [moreKey]; not with [more] false), a long-press (a light buzz on a touch screen), a right-click
/// (no preview) and a screen reader's long-press or 「菜单」 open it. Without [onTap] there is no ink on the card.
class CardGestures extends StatefulWidget {
  const CardGestures({
    super.key,
    required this.child,
    required this.label,
    this.onTap,
    this.menu,
    this.moreKey,
    this.tapKey,
    this.selected = false,
    this.radius,
    this.more = true,
  });
  final Widget child;

  /// What a screen reader says for the card.
  final String label;
  final VoidCallback? onTap;
  final CardMenu? menu;
  final Key? moreKey, tapKey;
  final bool selected;

  /// The ink's corners.
  final BorderRadius? radius;

  /// Whether the 「⋯」 area is there (only where the card draws a [CardMoreGlyph]).
  final bool more;

  @override
  State<CardGestures> createState() => _CardGesturesState();
}

class _CardGesturesState extends State<CardGestures> {
  /// Where this card's 「⋯」 is drawn.
  final _anchor = _MoreAnchor();

  /// Where a long-press whose menu waits for the lift began ([CardHold]).
  Offset? _heldAt;

  @override
  Widget build(BuildContext context) {
    final CardGestures(:child, :label, :menu, :moreKey, :tapKey, :selected, :radius, :more) = widget;
    final tap = widget.onTap;
    final VoidCallback? onTap = tap == null
        ? null
        : () {
            cardActed();
            tap();
          };
    final m = menu;
    void open(Offset at, {bool preview = true}) => unawaited(showCardMenu(context, at, m!, preview: preview));
    final hold = CardHoldScope.maybeOf(context);
    Offset middle(BuildContext c) {
      final box = c.findRenderObject() as RenderBox?;
      return box == null ? Offset.zero : box.localToGlobal(box.size.center(Offset.zero));
    }

    Widget body = onTap == null
        ? child
        : Material(
            type: MaterialType.transparency,
            child: InkWell(key: tapKey, onTap: onTap, borderRadius: radius, child: child),
          );
    if (more && m != null) {
      body = Stack(fit: StackFit.passthrough, children: [
        body,
        Positioned.fill(
          child: ExcludeSemantics(
            child: _MoreArea(
              anchor: _anchor,
              child: SizedBox(
                key: moreKey,
                child: Builder(
                  builder: (area) => GestureDetector(
                    behavior: HitTestBehavior.opaque,
                    onTapUp: (_) => open(middle(area)),
                  ),
                ),
              ),
            ),
          ),
        ),
      ]);
    }
    final Widget card = Semantics(
      container: true,
      button: onTap != null,
      selected: selected,
      label: label,
      onTap: onTap,
      onLongPress: m == null ? null : () => open(middle(context)),
      customSemanticsActions: m == null ? null : {CustomSemanticsAction(label: context.uiAWords.cardMenuMenu): () => open(middle(context))},
      child: _MoreScope(anchor: _anchor, child: body),
    );
    if (m == null) return card;
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      excludeFromSemantics: true,
      onSecondaryTapUp: (d) => open(d.globalPosition, preview: false),
      onLongPressStart: (d) {
        if (defaultTargetPlatform == TargetPlatform.iOS || defaultTargetPlatform == TargetPlatform.android) {
          unawaited(HapticFeedback.lightImpact());
        }
        // A card that may be dragged on: the menu when the finger lifts ([CardHold]).
        if (hold?.deferMenu == true) {
          _heldAt = d.globalPosition;
          return;
        }
        open(d.globalPosition);
      },
      onLongPressEnd: (_) {
        final at = _heldAt;
        _heldAt = null;
        if (at != null && hold?.dragged != true) open(at);
      },
      onLongPressCancel: () => _heldAt = null,
      child: card,
    );
  }
}

/// Around a control a card carries (不锁屏, 断开): a long-press on something in it that takes the pointer itself (a
/// button, a switch, a tooltip) is that control's, never the card's menu; on plain words in it the card's long-press
/// still opens the menu. A control that takes long-presses itself keeps them (it is asked first).
class CardControl extends SingleChildRenderObjectWidget {
  const CardControl({super.key, required Widget super.child});

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderCardControl();
}

class _RenderCardControl extends RenderProxyBox {
  /// Joins a long-press ahead of the card's, and having won it does nothing.
  final _hold = LongPressGestureRecognizer()..onLongPress = () {};

  @override
  bool hitTest(BoxHitTestResult result, {required Offset position}) {
    if (!size.contains(position)) return false;
    final before = result.path.length;
    if (!hitTestChildren(result, position: position)) return false;
    // Only where the pointer lands on something that listens for it.
    if (result.path.skip(before).any((e) => e.target is RenderPointerListener)) {
      result.add(BoxHitTestEntry(this, position));
    }
    return true;
  }

  @override
  void handleEvent(PointerEvent event, covariant BoxHitTestEntry entry) {
    if (event is PointerDownEvent) _hold.addPointer(event);
  }

  @override
  void dispose() {
    _hold.dispose();
    super.dispose();
  }
}
