// 终端 app (term-app-order spec 2026-12-08): a device's terminal apps in the order its new text terminals try them,
// dragged by the handle and kept on that device; below, the ones worth installing, each with its maker's link. The
// same list under 设备 › 终端, on 本机's own page and among 本机's settings.
import 'dart:async';

import 'package:flutter/material.dart';

import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import '../pages/section_card.dart';
import '../system_open.dart' show openUrl;
import 'controls.dart';
import 'device_os.dart';
import 'main_state.dart';
import 'tokens.dart';

/// A terminal app worth installing: [id] as a device lists it once it is there.
class TermSuggestion {
  const TermSuggestion(this.id, this.name, this.url, {this.note});
  final String id, name, url;

  /// What to mind when installing it.
  final String? note;
}

const _ghosttyUrl = 'https://ghostty.org/download';

/// The terminal apps rApp can open text terminals in on [os] that are not among [launchers]. A Ghostty too old to be
/// listed is suggested too: its link is where the new one is.
List<TermSuggestion> termSuggestions(DeviceOs os, List<String> launchers) => [
      for (final s in switch (os) {
        DeviceOs.macos => [
            TermSuggestion('Ghostty', 'Ghostty', _ghosttyUrl, note: uiMNow.termAppsNeedsVersion('1.4')),
            const TermSuggestion('iTerm', 'iTerm', 'https://iterm2.com/downloads.html'),
          ],
        DeviceOs.linux || DeviceOs.omarchy => const [
            TermSuggestion('ghostty', 'Ghostty', _ghosttyUrl),
            TermSuggestion('kitty', 'kitty', 'https://sw.kovidgoyal.net/kitty/'),
          ],
        DeviceOs.windows => const [
            TermSuggestion('Windows Terminal', 'Windows Terminal', 'https://aka.ms/terminal'),
          ],
        _ => const <TermSuggestion>[],
      })
        if (!launchers.contains(s.id)) s,
    ];

/// Whether there is anything to order or to install.
bool showsTermApps(DeviceOs os, List<String> launchers) =>
    launchers.length > 1 || launchers.isNotEmpty && termSuggestions(os, launchers).isNotEmpty;

/// The list for device [id] (null: 本机); nothing when there is nothing to choose. Keyed by device, so what one was
/// told never shows under another.
Widget termAppsOf(MainState state, String? id, {bool title = true}) {
  final own = id == null ? state.monitor?.localTerms?.own : state.hub?.termLists[id]?.own;
  final os = id == null ? state.localOs : state.deviceOs(id);
  if (own == null || !showsTermApps(os, own.launchers)) return const SizedBox.shrink();
  final pref = id ?? MainState.localTermsPref;
  final old = own.ordered == null;
  return TermApps(
    key: ValueKey('term-apps-$pref'),
    apps: old ? own.launchers : state.prefs.termAppOrder(pref, own.launchers, ordered: own.ordered),
    picked: old ? state.prefs.termAppFor(pref, own.launchers) : null,
    os: os,
    on: id == null ? null : state.deviceName(id),
    title: title,
    enabled: id == null || state.hubUsable,
    onOrder: (apps) => id == null ? state.monitor!.setTermApps(apps) : state.hub!.setTermApps(id, apps),
    onPick: (app) => state.setTermApp(pref, app),
  );
}

class TermApps extends StatefulWidget {
  const TermApps({
    super.key,
    required this.apps,
    this.picked,
    required this.os,
    this.on,
    this.title = true,
    this.enabled = true,
    required this.onOrder,
    required this.onPick,
    this.open = openUrl,
  });

  /// The one to use first.
  final List<String> apps;

  /// The app picked here, on a device too old to keep an order: a pick-one row instead of the list.
  final String? picked;
  final DeviceOs os;

  /// The device's name, when it is another one: what is installed goes there, not here.
  final String? on;

  /// Show the 「终端 app」 heading (off on a page that has it as its title).
  final bool title;
  final bool enabled;

  /// Keeps the whole new order; a refusal or failure is thrown.
  final Future<void> Function(List<String> apps) onOrder;
  final ValueChanged<String> onPick;
  final Future<void> Function(String url) open;

  @override
  State<TermApps> createState() => _TermAppsState();
}

class _TermAppsState extends State<TermApps> {
  /// The order just dragged, until the answer: shown, and no other drag starts.
  List<String>? _want;
  String? _error;

  Future<void> _move(int from, int to) async {
    final l = List.of(widget.apps);
    l.insert(to, l.removeAt(from));
    if (from == to) return;
    setState(() {
      _want = l;
      _error = null;
    });
    final words = context.uiMWords;
    String? error;
    try {
      await widget.onOrder(l);
    } catch (e) {
      error = words.termAppsOrderFailed('$e');
    }
    if (!mounted) return;
    setState(() {
      _want = null;
      _error = error;
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.uiMWords;
    final muted = TextStyle(color: t.muted);
    final more = termSuggestions(widget.os, widget.apps);
    final on = widget.on;
    final sortable = widget.picked == null && widget.apps.length > 1;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      if (widget.picked != null) ...[
        if (widget.apps.length > 1) _pickOne(t),
      ] else ...[
        if (widget.title || sortable)
          Padding(
            padding: const EdgeInsets.only(top: 4, bottom: 6),
            child: Wrap(spacing: 12, children: [
              if (widget.title) Text(w.termAppsTitle, style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
              if (sortable) Text(w.termAppsDragHint, style: muted),
            ]),
          ),
        _list(t, sortable: sortable),
        if (_error case final e?)
          Padding(
            padding: const EdgeInsets.only(bottom: 6),
            child: Text(e, key: const Key('term-order-error'), style: TextStyle(color: t.accent)),
          ),
      ],
      if (more.isNotEmpty) ...[
        Padding(
          padding: const EdgeInsets.only(top: 4, bottom: 6),
          child: Text(on == null ? w.termAppsMore : w.termAppsMoreOn(on), style: muted),
        ),
        for (final s in more) _install(t, s),
      ],
    ]);
  }

  Widget _pickOne(RappTokens t) => Padding(
        padding: const EdgeInsets.only(bottom: 6),
        child: Wrap(
          spacing: 12,
          runSpacing: 6,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            Text(context.uiMWords.termAppsTitle, style: TextStyle(color: t.text)),
            for (final l in widget.apps)
              RappChoice(
                  key: Key('term-app-$l'), label: l, selected: widget.picked == l, onTap: () => widget.onPick(l)),
          ],
        ),
      );

  Widget _list(RappTokens t, {required bool sortable}) {
    final apps = _want ?? widget.apps;
    return ReorderableListView(
      shrinkWrap: true,
      physics: const NeverScrollableScrollPhysics(),
      buildDefaultDragHandles: false,
      onReorderItem: (from, to) => unawaited(_move(from, to)),
      // The row in hand: solid over the others, with the accent border.
      proxyDecorator: (_, i, _) => Material(
        type: MaterialType.transparency,
        child: _row(t, apps[i], first: false, held: true, handle: _handle(t)),
      ),
      children: [
        for (final (i, a) in apps.indexed)
          KeyedSubtree(
            key: ValueKey(a),
            child: _row(
              t,
              a,
              key: Key('term-order-$a'),
              first: i == 0,
              handle: !sortable
                  ? null
                  : ReorderableDragStartListener(
                      key: Key('term-order-handle-$a'),
                      index: i,
                      enabled: widget.enabled && _want == null,
                      child: _handle(t),
                    ),
            ),
          ),
      ],
    );
  }

  Widget _handle(RappTokens t) => SizedBox.square(
        dimension: 44,
        child: MouseRegion(cursor: SystemMouseCursors.grab, child: Icon(Icons.drag_handle, color: t.muted)),
      );

  Widget _row(RappTokens t, String app, {Key? key, required bool first, bool held = false, Widget? handle}) => Padding(
        key: key,
        padding: const EdgeInsets.only(bottom: 6),
        child: Container(
          height: 48,
          padding: EdgeInsets.only(left: 12, right: handle == null ? 12 : 2),
          // Paper: the first (the one 新建 uses) is a solid black block, everything on it white.
          decoration: held
              ? t.floatBox(border: t.accent)
              : first
                  ? (t.eink ? BoxDecoration(color: t.pickFill, borderRadius: BorderRadius.circular(t.r), border: t.frame(t.text)) : t.raiseBox(border: t.select))
                  : t.panelBox(),
          child: Row(children: [
            Expanded(
              child: Text(app,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(color: first && !held ? t.pickInk : t.text, fontWeight: first ? FontWeight.w600 : null)),
            ),
            if (first) ...[const SizedBox(width: 8), Text(context.uiMWords.termAppsUsedForNew, style: TextStyle(color: t.eink && !held ? t.pickInk : t.muted))],
            if (handle != null) ...[
              const SizedBox(width: 8),
              if (first && !held && t.eink)
                ColorFiltered(colorFilter: ColorFilter.mode(t.pickInk, BlendMode.srcIn), child: handle)
              else
                handle,
            ],
          ]),
        ),
      );

  /// Dashed, as an app that is not open: not there yet.
  Widget _install(RappTokens t, TermSuggestion s) => Padding(
        padding: const EdgeInsets.only(bottom: 6),
        child: CustomPaint(
          foregroundPainter: DashedOutline(t.line, t.r, width: t.stroke),
          child: Padding(
            padding: const EdgeInsets.fromLTRB(12, 4, 4, 4),
            child: Row(children: [
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(s.name, style: TextStyle(color: t.text)),
                  if (s.note case final n?) Text(n, style: TextStyle(color: t.muted)),
                ]),
              ),
              const SizedBox(width: 8),
              RappButton.secondary(
                key: Key('term-install-${s.id}'),
                label: context.uiMWords.termAppsWebsite,
                semanticLabel: context.uiMWords.termAppsInstallFrom(s.name),
                onPressed: () => unawaited(widget.open(s.url)),
              ),
            ]),
          ),
        ),
      );
}

/// This machine's list, with when an app just installed shows; what 「终端 app…」 and 本机's settings both hold.
List<Widget> _localApps(BuildContext context, MainState state) {
  final own = state.monitor?.localTerms?.own;
  final apps = own?.launchers ?? const <String>[];
  return [
    termAppsOf(state, null, title: own?.ordered == null),
    if (own?.ordered != null && apps.isNotEmpty && termSuggestions(state.localOs, apps).isNotEmpty)
      Padding(
        padding: const EdgeInsets.only(top: 4),
        child: Text(context.uiMWords.termAppsShowsUp, style: TextStyle(color: RappTokens.of(context).muted)),
      ),
  ];
}

/// 「终端 app」 among 本机's settings: the same list and the same order as 「终端 app…」 in the overview; nothing when there
/// is nothing to choose.
class LocalTermAppsSection extends StatelessWidget {
  const LocalTermAppsSection({super.key, required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: Listenable.merge([state, ?state.monitor]),
        builder: (context, _) =>
            showsTermApps(state.localOs, state.monitor?.localTerms?.own?.launchers ?? const [])
                ? SectionCard(title: context.uiMWords.termAppsTitle, children: _localApps(context, state))
                : const SizedBox.shrink(),
      );
}

/// 本机's 「⋯」 → 「终端 app…」.
class TermAppsPage extends StatelessWidget {
  const TermAppsPage({super.key, required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final muted = TextStyle(color: t.muted);
    return Scaffold(
      backgroundColor: t.bg,
      appBar: AppBar(
          backgroundColor: t.bg, foregroundColor: t.text, title: Text(context.uiMWords.termAppsLocalTitle, style: TextStyle(color: t.text))),
      body: ListenableBuilder(
        listenable: Listenable.merge([state, ?state.monitor]),
        builder: (context, _) {
          final apps = state.monitor?.localTerms?.own?.launchers ?? const <String>[];
          return ListView(padding: const EdgeInsets.all(16), children: [
            if (apps.isEmpty) Text(context.uiMWords.termAppsNoneHere, style: muted),
            ..._localApps(context, state),
          ]);
        },
      ),
    );
  }
}
