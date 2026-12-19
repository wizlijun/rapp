// The overview's 打开应用 menu: one device's apps, filterable, one tap opens or switches
// (spec 2026-11-25-rapp-overview-open-apps-design).
import 'dart:math' as math;

import 'package:flutter/foundation.dart' show defaultTargetPlatform;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../hub_client.dart';
import '../l10n/words.dart';
import 'controls.dart';
import 'device_apps.dart';
import 'lamp.dart';
import 'lifecycle.dart' show disconnectWord, needsPassword;
import 'password_prompt.dart';
import 'main_state.dart';
import 'session_model.dart';
import 'term_restore_dialog.dart' show showTermRestore;
import 'terms_entry.dart' show termsEntry, termsEntryLabel, termsEntryName;
import 'tokens.dart';
import 'workspace_store.dart' show AppRef;

const _menuWidth = 290.0;

/// Gap between the link and the menu, and the least room kept to the window's edge.
const _gap = 6.0;
const _edge = 8.0;

/// The filter, a row or two and the foot.
const _minHeight = 200.0;

/// Under this the whole menu scrolls as one piece instead of only its rows.
const _tightHeight = 260.0;

bool get _touch => touchPlatform(defaultTargetPlatform);

/// Rows are 32 with a pointer; on touch 44, so the star and the row are not easy to mix up.
double get _rowHeight => _touch ? 44 : 32;

/// Opens the menu under [anchor] (above it when there is more room there), right edges lined up.
/// The device's running apps are read again on every open; a Mac's installed apps at most once a minute.
Future<void> showOpenAppsMenu(BuildContext anchor, MainState state, String id) {
  final box = anchor.findRenderObject()! as RenderBox;
  final overlay = Navigator.of(anchor).overlay!.context.findRenderObject()! as RenderBox;
  final rect = MatrixUtils.transformRect(box.getTransformTo(overlay), Offset.zero & box.size);
  state.readApps(id);
  return showGeneralDialog<void>(
    context: anchor,
    barrierDismissible: true,
    barrierLabel: anchor.commonWords.close,
    barrierColor: Colors.transparent,
    transitionDuration: Duration.zero,
    pageBuilder: (context, _, _) => CustomSingleChildLayout(
      // The on-screen keyboard (iPad) takes the bottom of the window: the menu stays above it.
      delegate: _MenuLayout(rect, MediaQuery.viewInsetsOf(context).bottom),
      child: _OpenAppsMenu(state: state, id: id),
    ),
  );
}

class _MenuLayout extends SingleChildLayoutDelegate {
  _MenuLayout(this.anchor, this.inset);
  final Rect anchor;
  final double inset;

  double _height(Size s) => math.max(0, s.height - inset);
  double _below(Size s) => _height(s) - anchor.bottom - _gap - _edge;
  double _above() => anchor.top - _gap - _edge;
  bool _down(Size s) => _below(s) >= 320 || _below(s) >= _above();

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints c) {
    final room = _down(c.biggest) ? _below(c.biggest) : _above();
    // Never shorter than _minHeight while the window has it; then it may cover the link.
    final most = math.max(0.0, _height(c.biggest) - 2 * _edge);
    final width = math.min(_menuWidth, math.max(0.0, c.maxWidth - 2 * _edge));
    return BoxConstraints.tightFor(width: width).copyWith(maxHeight: math.min(math.max(room, _minHeight), most));
  }

  @override
  Offset getPositionForChild(Size size, Size child) {
    final x = (anchor.right - child.width).clamp(_edge, math.max(_edge, size.width - child.width - _edge));
    final y = _down(size) ? anchor.bottom + _gap : anchor.top - _gap - child.height;
    return Offset(x.toDouble(), y.clamp(_edge, math.max(_edge, _height(size) - child.height - _edge)).toDouble());
  }

  @override
  bool shouldRelayout(_MenuLayout old) => old.anchor != anchor || old.inset != inset;
}

class _OpenAppsMenu extends StatefulWidget {
  const _OpenAppsMenu({required this.state, required this.id});
  final MainState state;
  final String id;

  @override
  State<_OpenAppsMenu> createState() => _OpenAppsMenuState();
}

class _OpenAppsMenuState extends State<_OpenAppsMenu> {
  final _filter = TextEditingController();
  final _scroll = ScrollController();
  final _rowKeys = <String, GlobalKey>{};
  final _bodyKey = GlobalKey();

  /// The app Return opens. Kept by id, so a list that grows under it (the probe answering) keeps the pick;
  /// null or gone = the first row.
  String? _pickApp;

  /// On touch nothing is picked until a hardware key moves the pick.
  bool _keyed = false;

  /// The filtered rows as last drawn, for the keys.
  List<HubApp> _rows = const [];

  MainState get state => widget.state;
  String get id => widget.id;

  int get _pick => math.max(0, _rows.indexWhere((a) => a.app == _pickApp));

  /// The hub can open things and the device was not just found offline.
  bool get _canOpen => state.hubUsable && state.probes[id]?.lamp != Lamp.offline;

  @override
  void dispose() {
    _filter.dispose();
    _scroll.dispose();
    super.dispose();
  }

  void _close() => Navigator.of(context).pop();

  void _open(String app, String name) {
    if (!_canOpen) return;
    if (app == termsEntry) return _openTerms();
    _close();
    state.openOrSwitch(id, app, name);
  }

  /// 终端 does what the column's pinned 终端 card does: 恢复 opens the restore list, else a new terminal (or the
  /// pixel Terminal where text terminals cannot be made). The running ones have their own cards.
  void _openTerms() {
    final entry = AppRef(id, termsEntry, termsEntryName);
    // The list opens over the window once the menu has gone: from the navigator's own context, which stays.
    final host = Navigator.of(context).context;
    _close();
    if (state.favoriteAction(entry) == FavoriteAction.restore) {
      showTermRestore(host, state, id);
    } else {
      state.openFavorite(entry);
    }
  }

  void _openPicked() {
    if (_rows.isNotEmpty) _open(_rows[_pick].app, _rows[_pick].name);
  }

  void _move(int by) {
    if (_rows.isEmpty) return;
    final next = _keyed || !_touch ? (_pick + by).clamp(0, _rows.length - 1) : 0;
    setState(() {
      _keyed = true;
      _pickApp = _rows[next].app;
    });
    final key = _rowKeys[_rows[next].app];
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final c = key?.currentContext;
      if (c == null || !c.mounted) return;
      Scrollable.ensureVisible(
        c,
        alignmentPolicy: by > 0
            ? ScrollPositionAlignmentPolicy.keepVisibleAtEnd
            : ScrollPositionAlignmentPolicy.keepVisibleAtStart,
      );
    });
  }

  SessionEntry? _session(String app) {
    for (final e in state.entries) {
      if (e.key == '$id/$app') return e;
    }
    return null;
  }

  /// The lines over the rows: why the device cannot be reached, what is still coming, why a group is missing.
  List<String> _notes(DeviceProbe? p, List<DeviceAppGroup> groups, List<DeviceAppGroup> shown) {
    final apps = p?.apps;
    final offline = p?.lamp == Lamp.offline && p?.error != null;
    final termError = state.hub?.termLists[id]?.error;
    final w = context.uiMWords;
    return [
      if (offline) disconnectWord(p!.error),
      if (apps == null && !offline) w.openAppsLoading,
      if (apps != null && apps.capabilities?['graphical'] == false) w.openAppsNoScreens,
      if (apps != null && apps.capabilities?['graphical'] != false && apps.apps.isEmpty && !groups.any((g) => g.idle.isNotEmpty))
        w.openAppsNoWindows,
      if (termError != null) w.openAppsTermError(termError),
      if (groups.isNotEmpty && shown.isEmpty) w.openAppsNoMatch,
    ];
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    return Material(
      key: const Key('open-apps-menu'),
      type: MaterialType.transparency,
      child: Container(
        decoration: t
            .floatBox(border: t.line)
            .copyWith(
              boxShadow: t.shadows(const [BoxShadow(color: Color(0x8C000000), blurRadius: 32, offset: Offset(0, 12))]),
            ),
        padding: const EdgeInsets.all(6),
        // The keys work from either field, and on iPad with a hardware keyboard before any field has focus.
        child: CallbackShortcuts(
          bindings: {
            const SingleActivator(LogicalKeyboardKey.arrowDown): () => _move(1),
            const SingleActivator(LogicalKeyboardKey.arrowUp): () => _move(-1),
            const SingleActivator(LogicalKeyboardKey.escape): _close,
          },
          child: Focus(
            autofocus: _touch,
            child: ListenableBuilder(
              listenable: state,
              builder: (context, _) {
                final p = state.probes[id];
                final groups = state.appGroupsOf(id);
                final shown = filterAppGroups(groups, _filter.text, shownAs: (a) => _shownOf(context, a));
                _rows = [for (final g in shown) ...g.apps];
                final notes = _notes(p, groups, shown);
                var i = 0;
                // Short of room (a landscape phone with the keyboard up): the filter, the rows and the foot scroll
                // as one, so 设备详情 stays reachable.
                return LayoutBuilder(
                  builder: (context, box) {
                    final tight = box.maxHeight < _tightHeight;
                    final list = Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        for (final n in notes)
                          Padding(
                            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 8),
                            child: Text(n, style: small),
                          ),
                        if (p?.lamp == Lamp.offline && needsPassword(p?.error))
                          Padding(
                            padding: const EdgeInsets.fromLTRB(8, 0, 8, 8),
                            child: Align(
                              alignment: Alignment.centerLeft,
                              child: RappButton.secondary(
                                key: const Key('enter-password'),
                                label: context.uiMWords.openAppsEnterPassword,
                                onPressed: state.hubUsable
                                    ? () => askDevicePassword(context,
                                        device: state.deviceName(id), login: (pw) => state.loginDevice(id, pw))
                                    : null,
                              ),
                            ),
                          ),
                        // 常用 and the other ranked groups are parts of 桌面: one level in under its title.
                        for (final g in shown) ...[
                          Padding(
                            key: Key('open-apps-group-${g.title}'),
                            padding: EdgeInsets.fromLTRB(8 + (g.ranked ? subGroupIndent : 0), 6, 8, 3),
                            child: Text(g.title, style: small?.copyWith(letterSpacing: t.labelSpacing * t.textSize)),
                          ),
                          for (final a in g.apps)
                            _row(context, a, i++, running: g.running(a), indent: g.ranked ? subGroupIndent : 0),
                        ],
                      ],
                    );
                    final body = Column(
                      mainAxisSize: MainAxisSize.min,
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        TextField(
                          key: const Key('open-apps-filter'),
                          controller: _filter,
                          // On iOS focusing would raise the on-screen keyboard over the menu.
                          autofocus: !_touch,
                          decoration: InputDecoration(
                            isDense: true,
                            hintText: context.uiMWords.openAppsFilterHint,
                            prefixIcon: const Icon(Icons.search, size: 16),
                            prefixIconConstraints: const BoxConstraints(minWidth: 28),
                          ),
                          onChanged: (_) => setState(() => _pickApp = null),
                          onSubmitted: (_) => _openPicked(),
                        ),
                        const SizedBox(height: 4),
                        if (tight)
                          list
                        else
                          Flexible(
                            child: SingleChildScrollView(controller: _scroll, child: list),
                          ),
                        Divider(height: 12, color: t.line),
                        Align(
                          alignment: Alignment.centerRight,
                          child: TextButton(
                            key: const Key('open-apps-details'),
                            onPressed: () {
                              _close();
                              state.showDevice(id);
                            },
                            child: Text(context.uiMWords.openAppsDeviceDetails, style: TextStyle(color: t.info)),
                          ),
                        ),
                      ],
                    );
                    // The same key in both shapes, so going tight (the keyboard coming up) keeps the fields and
                    // their focus instead of building them anew.
                    final kept = KeyedSubtree(key: _bodyKey, child: body);
                    return tight ? SingleChildScrollView(controller: _scroll, child: kept) : kept;
                  },
                );
              },
            ),
          ),
        ),
      ),
    );
  }

  /// What row [a] is called: its label's title, else its name; the 终端 entry in the app's language.
  String _shownOf(BuildContext context, HubApp a) =>
      state.titleOf(id, a.app, a.app == termsEntry ? termsEntryLabel(context.uiMWords) : a.name);

  /// [running] false: an app opened before that is not running now; a tap starts it. [indent]: a 桌面 part's row.
  Widget _row(BuildContext context, HubApp a, int index, {bool running = true, double indent = 0}) {
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    final session = _session(a.app);
    final picked = index == _pick && (_keyed || !_touch);
    // Paper: the picked row is a solid black block, everything on it white.
    final block = picked && t.eink;
    final quiet = block ? small?.copyWith(color: t.pickInk) : small;
    final w = context.uiMWords;
    final word = switch (session?.lamp) {
      null => picked
          ? (a.app == termsEntry ? state.favoriteVerb(AppRef(id, termsEntry, termsEntryName)) : w.sessionModelOpen)
          : (running ? '' : notRunningWord),
      Lamp.connecting => w.openAppsConnecting,
      Lamp.disconnected => w.sessionBlockDisconnected,
      _ => w.openAppsAlreadyOpen,
    };
    // The 终端 entry's name is data (termsEntryName); it shows in the app's language.
    final name = a.app == termsEntry ? termsEntryLabel(w) : a.name;
    final shown = _shownOf(context, a);
    final fav = state.isFavorite(id, a.app);
    final favWord = fav ? w.openAppsUnfavorite : w.openAppsFavorite;
    // Like the device panel: a row already connecting does not open again.
    final tappable = _canOpen && session?.lamp != Lamp.connecting;
    return SizedBox(
      key: _rowKeys.putIfAbsent(a.app, GlobalKey.new),
      height: _rowHeight,
      child: Semantics(
        button: true,
        enabled: tappable,
        label: [shown, if (shown != name) name, session == null ? w.openAppsNotOpen : word, if (!running) notRunningWord, if (fav) w.sessionBlockFavorite]
            .join(w.sessionBlockListSep),
        child: Material(
          key: Key('open-apps-row-${a.app}'),
          type: MaterialType.transparency,
          child: InkWell(
            borderRadius: BorderRadius.circular(t.r),
            onTap: tappable ? () => _open(a.app, a.name) : null,
            onHover: (on) {
              if (on && _pickApp != a.app) setState(() => _pickApp = a.app);
            },
            child: Ink(
              decoration: block
                  ? BoxDecoration(color: t.pickFill, borderRadius: BorderRadius.circular(t.r))
                  : picked
                      ? t.raiseBox(border: Colors.transparent)
                      : null,
              padding: EdgeInsets.only(left: 8 + indent),
              child: Row(
                children: [
                  if (block)
                    ColorFiltered(
                      colorFilter: ColorFilter.mode(t.pickInk, BlendMode.srcIn),
                      child: StatusLamp(session?.lamp ?? Lamp.notOpened),
                    )
                  else
                    StatusLamp(session?.lamp ?? Lamp.notOpened),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Row(
                      children: [
                        Flexible(
                          child: Text(
                            shown,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(color: block ? t.pickInk : (tappable ? t.text : t.muted)),
                          ),
                        ),
                        // A labelled app: its own name in small type after the label's title (spec §7.6).
                        if (shown != name) ...[
                          const SizedBox(width: 6),
                          Flexible(
                            child: Text(name, maxLines: 1, overflow: TextOverflow.ellipsis, style: quiet),
                          ),
                        ],
                      ],
                    ),
                  ),
                  if (word.isNotEmpty) Text(word, style: quiet),
                  IconButton(
                    key: Key('open-apps-star-${a.app}'),
                    tooltip: favWord,
                    padding: EdgeInsets.zero,
                    constraints: BoxConstraints(minWidth: _rowHeight, minHeight: _rowHeight),
                    iconSize: 16,
                    icon: Icon(fav ? Icons.star : Icons.star_border, color: block ? t.pickInk : (fav ? t.accent : t.muted)),
                    onPressed: () => state.toggleFavorite(id, a.app, a.name),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
