// The overview (全景): status counts, the device wall, and (Task 4) the project/resource layer.
// It takes the stage's place; the top bar and overlays stay as they are.
import 'dart:async' show unawaited;
import 'dart:math' as math;

import 'package:flutter/foundation.dart' show defaultTargetPlatform, listEquals, setEquals;
import 'package:flutter/material.dart';

import '../canvas/canvas_entry.dart' show canvasEntryWords, openProjectCanvas;
import '../canvas/canvas_index.dart' show canvasName;
import '../embed/traffic_label.dart';
import '../layout/layout_area.dart' show SlopDraggable;
import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import '../host_presence.dart';
import '../host_profile_model.dart' show HostProfilesScope;
import '../hub_client.dart' show TermRow;
import '../platform_caps.dart' show CanvasHost, caps;
import '../service_client.dart';
import 'access_setup.dart' show openAccessPage;
import 'ai_usage_card.dart' show aiUsageCardOf, openAiUsageDetail;
import 'compute_menu.dart' show showComputeMenu;
import 'compute_today.dart' show computeTip, computeToday, computeWidest;
import 'card_detail.dart' show CardDetail;
import 'card_lines.dart' show cardLines;
import 'card_menu.dart' show CardGestures, CardMenu, CardMenuAction, cardMoreGlyphSize, showCardMenu;
import 'components_page.dart' show componentsSourceOf, openComponentsPage;
import 'controls.dart' show RappButton;
import 'inbound.dart';
import 'first_run_card.dart';
import 'lan_start.dart';
import 'lamp.dart';
import 'device_os.dart';
import 'device_name_dialog.dart';
import '../pages/rename_device.dart' show renameDevice, renameFailedText, upgradeServiceText;
import '../state/device_names.dart' show DeviceNames;
import '../ai_usage_model.dart' show AiLevel, AiUsage, aiQuotaLine;
import '../load_model.dart' show LoadLevel, DeviceLoad, tightestWord;
import 'load_row.dart';
import 'no_lock_toggle.dart';
import 'local_services.dart';
import 'local_terms.dart';
import 'os_mark.dart';
import 'main_state.dart';
import 'open_apps_menu.dart';
import 'overview_model.dart';
import 'other_fold.dart';
import 'fold_more.dart';
import 'diag_sheet.dart' show openDiag;
import 'host_act_dialogs.dart' show onboardHostFromMenu;
import 'host_avatar.dart';
import 'host_settings_page.dart' show hostSetUpWord, openHostSettings, openHostSetUp;
import 'host_slot.dart';
import 'prefs.dart' show FirstLayer;
import 'project_tags.dart' show ProjectTarget;
import 'project_pm.dart' show projectPmBlock, showProjectPmPicker;
import 'gardener_pm.dart' show gardenerBlock, showGardenerPicker;
import 'project_ended.dart' show EndedLine;
import 'projects.dart' show orderedProjects;
import 'scope.dart' show Scope, ScopeKind, inScope;
import 'session_block.dart';
import 'pinned_cards.dart';
import 'session_model.dart' show SessionEntry, Standby;
import 'card_quit.dart' show quitLocalAction;
import 'risk_mark.dart' show riskAction;
import 'term_apps.dart' show TermAppsPage, showsTermApps;
import 'term_restore_dialog.dart' show showTermRestore;
import 'term_clean.dart' show cleanTermsOf;
import 'adopt_drag.dart';
import 'adopt_menu.dart' show adoptAction;
import 'term_tree.dart' show openedByHost, termIndent;
import '../term/term_id.dart' show isTermApp;
import 'terms_entry.dart' show termsEntry;
import 'workspace_store.dart';
import 'tokens.dart';
import 'who_page.dart' show openWhoPage;
import '../view/docs_list.dart' show listsDocuments, openDocumentsPage;
import 'service_bar.dart' show ServiceBars;

const _gap = 12.0;
const _colWidth = 220.0;

/// At most this many columns stand in a row of the wall, an open 本机 counting as one (SF-261213-06): on a wide Mac
/// window 6 or 7 at the least width cut the cards' traffic short.
const _maxCols = 5;

/// How the wall lays out a row of [width] pixels (SF-261212-01, SF-261212-17, SF-261213-01): [deck] is the width of
/// the deck at the far left (本机's open column when [localOpen], else one folded card while there are [cards], else 0),
/// [col] the width of every open device column, and [rows] how many of the [open] device columns stand in each row
/// right of the deck.
///
/// The first row holds as many columns as fit at [min] ([_colWidth]) with [gap] between, but never more than are open,
/// and stretches them to fill the width however few are open; an open 本机 counts as one of its columns and is as wide
/// as they are. The rows after it are filled in order (5 where 4 fit are 4 + 1) and keep the first row's width: a
/// shorter row leaves the right empty, its columns under the first row's. However wide, a row holds at most [most]
/// ([_maxCols]) columns, an open 本机 one of them (SF-261213-06).
typedef WallPlan = ({double deck, double col, List<int> rows});

/// How [count] equal boxes lay out in rows across [width] (SF-261213-01, SF-261213-06, SF-261213-24): the device wall
/// and the project cells (「全部」's bottom row, 其他 N 个项目) both go by it. [rows] is how many stand in each row,
/// [col] the width of every box.
///
/// The first row holds as many as fit at [min] with [gap] between, at most [most] (and never more than there are), and
/// stretches them to fill the width; the rows after it are filled in order and keep the first row's width, so the last
/// row, if short, leaves the right empty. [lead] places at the left of every row are taken already (an open 本机 column):
/// they count towards [most] and share the first row's width.
typedef RowPlan = ({double col, List<int> rows});

RowPlan rowPlan(double width, int count, {required double min, required int most, double gap = _gap, int lead = 0}) {
  final fit = math.max(1, math.min(most, width.isFinite ? ((width + gap) / (min + gap)).floor() : most));
  final per = math.max(1, fit - lead);
  final rows = [for (var left = count; left > 0; left -= per) math.min(left, per)];
  final across = (rows.isEmpty ? 0 : rows.first) + lead;
  if (across == 0) return (col: 0.0, rows: rows);
  return (col: width.isFinite ? math.max(0.0, (width - (across - 1) * gap) / across) : min, rows: rows);
}

WallPlan wallPlan(double width,
    {required int open,
    bool localOpen = false,
    bool cards = false,
    double gap = _gap,
    double min = _colWidth,
    double card = _foldedWidth,
    int most = _maxCols}) {
  if (localOpen) {
    final p = rowPlan(width, open, min: min, most: most, gap: gap, lead: 1);
    return (deck: p.col, col: p.col, rows: p.rows);
  }
  final p = rowPlan(width - (cards ? card + gap : 0), open, min: min, most: most, gap: gap);
  return (deck: cards ? card : 0.0, col: p.col, rows: p.rows);
}

/// The width the wall gave the open device columns; [_Column] reads it instead of the least width.
class _ColumnWidth extends InheritedWidget {
  const _ColumnWidth({required this.width, required super.child});
  final double width;
  static double of(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<_ColumnWidth>()?.width ?? _colWidth;
  @override
  bool updateShouldNotify(_ColumnWidth old) => old.width != width;
}
const _cellWidth = 160.0;

/// Below this, the first row's blocks stop sharing the width and scroll sideways at [_cellWidth]. With [_cellWidth],
/// it keeps the row's shared value size (see [_rowSizes]) from going much under 20.
const _minCellWidth = 140.0;

/// A first-row block's value: its size when every block's value fits, and the line it stands on whatever its size,
/// so the blocks' baselines meet and the block does not move as the size changes.
const _valueSize = 30.0, _valueLine = 33.0;

/// A block's padding on each side, and the room its title gives the mark before it (the mark, at most 14, and 6).
const _cellPad = 10.0, _markRoom = 20.0;

/// What every block of the first row draws its value and title at, worked out once for the row (SF-261213-32).
class _RowType extends InheritedWidget {
  const _RowType({required this.value, required this.title, required super.child});
  final double value, title;
  static _RowType? of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<_RowType>();
  @override
  bool updateShouldNotify(_RowType old) => old.value != value || old.title != title;
}

/// The widest rate 流量 shows below 1000 MB/s (「999.9 KB/s」).
final _widestRate = formatRate(999949);

TextStyle _valueStyle(RappTokens t, double size) => TextStyle(
      fontFamily: t.mono,
      fontFamilyFallback: t.monoFallback,
      fontSize: size,
      height: _valueLine / size,
      fontWeight: FontWeight.w600,
    );

/// The sizes the first row shares at [width] a block (SF-261213-32): one value size and one title size for every
/// block, the largest at which each block's value (and the widest it shows, so the size does not jump as the value
/// changes) and each title fit whole; never above [_valueSize] and the caption's size. A name is cut with an
/// ellipsis instead, so it does not count.
({double value, double title}) _rowSizes(BuildContext context, List<_MetricCell> cells, double width) {
  final t = RappTokens.of(context);
  final caption = Theme.of(context).textTheme.bodySmall ?? const TextStyle(fontSize: 12);
  final captionSize = caption.fontSize ?? 12;
  final scaler = MediaQuery.textScalerOf(context);
  final direction = Directionality.of(context);
  final base = DefaultTextStyle.of(context).style;
  double measure(String s, TextStyle style) {
    final p = TextPainter(
        text: TextSpan(text: s, style: base.merge(style)), textDirection: direction, textScaler: scaler, maxLines: 1)
      ..layout();
    final w = p.width;
    p.dispose();
    return w;
  }

  final room = width - 2 * _cellPad;
  var value = _valueSize, title = captionSize;
  for (final c in cells) {
    if (!c.name) {
      for (final s in [c.value, ?c.widest]) {
        final w = measure(s, _valueStyle(t, _valueSize));
        if (w > room) value = math.min(value, _valueSize * room / w);
      }
    }
    final w = measure(c.title, caption);
    if (w > room - _markRoom) title = math.min(title, captionSize * (room - _markRoom) / w);
  }
  // A tenth down, so what was measured fits as drawn.
  return (value: (value * 10).floorToDouble() / 10, title: (title * 10).floorToDouble() / 10);
}

/// Height of the counts row and of the project row.
const _bandHeight = 88 + 2 * _gap;

class Overview extends StatelessWidget {
  const Overview({super.key, required this.state, this.monitor});
  final MainState state;

  /// This machine's service: who is in (正在被接入, on the 本机 column). Null where there is none (iOS).
  final ServiceMonitor? monitor;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge([state, state.resources, state.projectPms, ?monitor]),
      builder: (context, _) {
        final entries = state.entries;
        final hosts = state.hub?.hosts ?? const [];
        final scope = state.scope;
        final scoped = scope.filters;
        // The sessions the counts row counts: in a project or the free zone only what is in it.
        final inScoped = scoped ? state.splitByScope(state.listed, (e) => e.key).inside : state.listed;
        // What the columns list: everything open on each device (the sessions, 别处开着, running terminals). In a
        // scope its own; the rest fold into each column's 其他 N.
        final wall = state.wallEntries;
        final split = scoped ? state.splitByScope(wall, (e) => e.key) : (inside: wall, outside: const <SessionEntry>[]);
        // In the order the user dragged the devices to (this screen's own setting, never synced).
        List<DeviceColumn> columnsOf(List<SessionEntry> es) => inDeviceOrder(deviceColumns(
              hosts: hosts,
              probes: state.probes,
              folded: state.prefs.foldedDevices,
              relayCut: state.relayCut,
              // The labelled sessions that are not open stand at the end of their device's column (not counted).
              entries: es,
              name: state.deviceName,
              localVersion: state.hub?.version,
              localOs: state.localOs,
              localName: monitor?.status?.name,
            ), state.prefs.deviceOrder, (c) => c.id ?? 'local');
        // In a scope: 本机 always, a device tagged with the project (or 自由区) always (only the scope's things in
        // the column), any other device while something of the scope is open on it (here, elsewhere, or a terminal).
        final scopeCols = columnsOf(split.inside)
            .where((c) =>
                !scoped ||
                c.id == null ||
                c.entries.isNotEmpty ||
                state.deviceInScope(c.id!) ||
                state.endedMembers(c.id!).isNotEmpty)
            .toList();
        // The counts row's filter: the wall keeps only its sessions, on every device that has one, folded or not.
        final filter = state.wallFilter;
        final kept = filter == null ? null : [for (final e in inScoped) if (wallKeeps(filter, e)) e];
        final cols = kept == null ? scopeCols : columnsOf(kept).where((c) => c.entries.isNotEmpty).toList();
        final outProjects = scoped
            ? [for (final p in orderedProjects(state.projects)) if (p.id != scope.projectId) p]
            : const <Project>[];
        final includeFreeZone = scope.kind == ScopeKind.project;
        final otherCount = outProjects.length + (includeFreeZone ? 1 : 0);
        final projectsFirst = state.prefs.first == FirstLayer.project;
        // The page scrolls up and down; the wall wraps its columns into rows when they do not fit across
        // (iPad spec §7.2). With room to spare the project row still sits at the bottom.
        return CustomScrollView(key: const Key('overview'), slivers: [
          // 公共服务连不上 (spec 2026-12-18-rapp-service-down-banner): above everything, nothing when all is well.
          SliverToBoxAdapter(
            child: ServiceBars(watch: state.serviceWatch, padding: const EdgeInsets.fromLTRB(_gap, _gap, _gap, 0)),
          ),
          SliverToBoxAdapter(
            child: scoped
                ? _MetricsRow(
                    state: state,
                    entries: inScoped,
                    scopeName: scope.projectId == null
                        ? context.uiMWords.overviewFreeZone
                        : state.projects.where((p) => p.id == scope.projectId).firstOrNull?.name ?? '',
                    cols: scopeCols)
                : _MetricsRow(state: state, entries: entries),
          ),
          if (filter != null) SliverToBoxAdapter(child: _FilterLine(state: state, filter: filter, count: kept!.length)),
          if (state.noDevicesYet)
            SliverToBoxAdapter(
              child: Padding(
                padding: const EdgeInsets.fromLTRB(_gap, 0, _gap, _gap),
                child: Align(
                  alignment: Alignment.topLeft,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 420),
                    child: LanStart(
                      hub: state.hub!,
                      scanner: state.scanQr,
                      onManual: () {
                        state.askAddDevice();
                        state.showPanel(PanelTab.devices);
                      },
                      onAdded: (id) {
                        state.selectDevice(id);
                        state.probe(id);
                      },
                      onAccess: state.relaySet || state.hub == null
                          ? null
                          : () => openAccessPage(context, state.hub!),
                      onDemo: state.openDemo,
                    ),
                  ),
                ),
              ),
            ),
          if (state.firstRunCard && monitor != null)
            SliverToBoxAdapter(
              child: Padding(
                padding: const EdgeInsets.fromLTRB(_gap, 0, _gap, _gap),
                child: Align(
                  alignment: Alignment.topLeft,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 600),
                    child: FirstRunCard(key: const Key('first-run'), state: state, monitor: monitor!),
                  ),
                ),
              ),
            ),
          if (projectsFirst) SliverToBoxAdapter(child: _ThirdLayer(state: state)),
          SliverPadding(
            padding: const EdgeInsets.symmetric(horizontal: _gap),
            sliver: SliverToBoxAdapter(
              child: _Wall(
                  // Dropped on another device, a device takes its place.
                  onMove: (key, target) => state.moveDevice(key, target, [for (final c in cols) c.id ?? 'local']),
                  items: [
                for (final c in cols)
                  // Filtered: only the sessions that are kept, every device open.
                  if (filter != null)
                    (
                      key: c.id ?? 'local',
                      folded: false,
                      child: _Column(state: state, col: c, monitor: monitor, scoped: scoped, filtered: true),
                    )
                  // 本机 folds to a card while nobody is connected in (always on iPad/Duo); every other device folds
                  // when the user folds it, and stays so (fewer to read).
                  else if (c.id == null)
                    state.localColumnOpen(
                            inbound: monitor?.status?.sessions.isNotEmpty ?? false,
                            terms: MainState.localTermRows(monitor?.localTerms).isNotEmpty)
                        ? (
                            key: 'local',
                            folded: false,
                            child: _Column(
                                state: state,
                                col: c,
                                monitor: monitor,
                                scoped: scoped,
                                onFold: () => state.openLocalColumn(false)),
                          )
                        : (
                            key: 'local',
                            folded: true,
                            child: _FoldedColumn(
                                col: c,
                                alert: badgeAlert(state.columnLoad(null, local: monitor), state.aiUsageOf(null)),
                                onOpen: () => state.openLocalColumn(true),
                                menu: _columnMenu(context, state, c,
                                    monitor: monitor, onOpen: () => state.openLocalColumn(true))),
                          )
                  else if (state.deviceFolded(c.id!))
                    (
                      key: c.id!,
                      folded: true,
                      child: _FoldedColumn(
                          col: c,
                          alert: badgeAlert(state.columnLoad(c.id, offline: c.offline), state.aiUsageOf(c.id)),
                          onOpen: () => state.foldDevice(c.id!, false),
                          menu: _columnMenu(context, state, c,
                              monitor: monitor, onOpen: () => state.foldDevice(c.id!, false))),
                    )
                  else
                    (
                      key: c.id!,
                      folded: false,
                      child: _Column(
                          state: state,
                          col: c,
                          monitor: monitor,
                          scoped: scoped,
                          others: [for (final e in split.outside) if (e.id == c.id) e],
                          onFold: () => state.foldDevice(c.id!, true)),
                    ),
              ]),
            ),
          ),
          if (otherCount > 0)
            SliverToBoxAdapter(
              child: Padding(
                padding: const EdgeInsets.fromLTRB(_gap, _gap, _gap, 0),
                // Keyed: it stays open whatever changes around it.
                child: OtherFold(
                  key: const ValueKey('ov-other-fold-widget'),
                  foldKey: 'ov-other-fold',
                  count: otherCount,
                  label: context.uiMWords.overviewOtherProjects(otherCount),
                  waiting: (includeFreeZone && state.freeZoneWaiting) || outProjects.any((p) => state.projectWaiting(p.id)),
                  resetToken: state.scopeEpoch,
                  children: [
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: _gap),
                      child: _ProjectGrid(key: const Key('ov-other-projects'), children: [
                        if (includeFreeZone) _FreeZoneCell(state: state),
                        for (final p in outProjects)
                          _ProjectCell(state: state, project: p),
                      ]),
                    ),
                  ],
                ),
              ),
            ),
          if (!projectsFirst)
            // The width comes from the sliver: SliverFillRemaining asks its child's intrinsic height, which a
            // LayoutBuilder cannot give.
            SliverLayoutBuilder(
              builder: (context, c) => SliverFillRemaining(
                hasScrollBody: false,
                child: Align(
                    alignment: Alignment.bottomCenter, child: _ThirdLayer(state: state, width: c.crossAxisExtent)),
              ),
            )
          else
            const SliverToBoxAdapter(child: SizedBox(height: _gap)),
        ]);
      },
    );
  }
}

/// The overview's first row: equal blocks across the whole width. 项目 (in a project or the free zone only), 等你,
/// 在忙/空闲, 设备, 今日算力 and 流量, each counting what is in the scope. Every block does something on a tap: the
/// ones counting sessions (等你, 在忙/空闲, 流量) filter the wall to them (again: off); the others open their detail
/// (项目 the 项目 page, 设备 the 设备 page, 今日算力 the AI 用量 detail).
class _MetricsRow extends StatelessWidget {
  const _MetricsRow({required this.state, required this.entries, this.scopeName, this.cols});
  final MainState state;

  /// The sessions counted: every one in 全部, the scope's otherwise.
  final List<SessionEntry> entries;

  /// The project's name (自由区 for the free zone); null in 全部, which has no 项目 block.
  final String? scopeName;

  /// The scope's device columns; null in 全部, where every device counts.
  final List<DeviceColumn>? cols;

  /// The 画布 block of [project]: what its canvas is like; a tap opens it.
  _MetricCell _canvasCell(RappTokens t, UiML10n w, String project) {
    final open = state.canvas;
    final away = open != null && open.project == project && state.canvasDetached
        ? (open.file == null ? w.overviewCanvas : canvasName(open.file!))
        : null;
    final words = canvasEntryWords(state.canvasIndex.of(project), now: state.now(), away: away);
    return _MetricCell(
      cellKey: 'count-canvas',
      mark: Icon(Icons.dashboard_outlined, size: 14, color: t.muted),
      title: w.overviewCanvas,
      value: words.value,
      sub: words.sub,
      name: true,
      onTap: (cell) => openProjectCanvas(cell, state, project),
    );
  }

  /// The 项目 block (SF-261221-01): large, who runs the project (自由区: its 畅想家); the project's own name is in the
  /// title, or first in the line below where the title has no room for it. A tap on the name picks who it is, anywhere else opens the 项目 page.
  _MetricCell _projectCell(RappTokens t, UiML10n w, String name) {
    final pms = state.projectPms, info = state.pmDevice;
    final project = state.currentProject;
    final role = project == null ? gardenerBlock(pms, info, w) : projectPmBlock(pms, project, info, w);
    final sessions = w.overviewSessions(entries.length);
    final warning = role.warning(w);
    return _MetricCell(
      cellKey: 'count-project',
      mark: Icon(Icons.folder_outlined, size: 14, color: t.muted),
      titleHead: name,
      title: role.role,
      value: role.name,
      name: true,
      muted: !role.someone,
      subHead: role.device,
      subParts: [?warning, sessions],
      keepSub: warning != null,
      subColour: warning == null ? null : t.warn,
      label: role.label(w, scope: name, sessions: sessions),
      valueTap: (
        key: project == null ? 'count-gardener' : 'count-project-pm',
        said: role.said,
        onTap: (cell) => unawaited(project == null
            ? showGardenerPicker(cell, pms: pms, info: info)
            : showProjectPmPicker(cell, pms: pms, project: project, projectName: name, info: info)),
      ),
      onTap: (_) => project == null ? state.showPanel(PanelTab.projects) : state.showProject(project),
    );
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final scope = cols;
    final ids = [for (final c in scope ?? const <DeviceColumn>[]) ?c.id];
    final devices = scope == null ? state.deviceCount : ids.length;
    // 本机 stands on the scope's wall too, but the scope counts the other devices only.
    final online = scope == null ? state.onlineDevices : scope.where((c) => c.id != null && c.lamp == Lamp.active).length;
    final c = overviewCounts(entries, online: online, devices: devices);
    final load = tightestLoad(scope == null ? state.deviceLoads.values : [for (final id in ids) ?state.deviceLoad(id)]);
    // 今日算力 (SF-261213-23): every device of the scope, offline ones with their last numbers of today.
    final aiInputs = state.aiComputeInputs(ids: scope == null ? null : ids);
    final compute = computeToday(aiInputs, state.now());
    // Their tasks, where counting a session once or another time zone needs them.
    WidgetsBinding.instance.addPostFrameCallback((_) => state.wantAiDayTasks(aiInputs));
    final traffic = !state.embeds
        ? null
        : scope == null
            ? state.totalBytesPerSecond
            : entries.fold<int>(0, (n, e) => n + (e.bytesPerSecond ?? 0));
    final needs = c.waiting + c.disconnected;
    final filter = state.wallFilter;
    final streaming = entries.where((e) => wallKeeps(WallFilter.streaming, e)).length;
    // A filter block taps while it has something to show, and always while it is the one on (to turn it off).
    void Function(BuildContext)? filterTap(WallFilter f, int n) =>
        n != 0 || filter == f ? (_) => state.toggleWallFilter(f) : null;
    // 本机 is always up; the lamp goes out when no device of the scope (in 全部: no added one) is.
    final allOff = scope == null ? devices > 1 && online <= 1 : online == 0;
    final w = context.uiMWords;
    // Who looks after the scope, read again when the row shows or changes, at most every 20 s.
    if (scopeName != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) => unawaited(state.projectPms.refreshSoon()));
    }
    final cells = <_MetricCell>[
      if (scopeName case final name?) _projectCell(t, w, name),
      // The project's canvas, beside it (canvas plan C14): a project's scope only, where there is a canvas page.
      if (state.currentProject case final project? when scopeName != null && caps.canvas != CanvasHost.none)
        _canvasCell(t, w, project),
      _MetricCell(
        cellKey: 'count-waiting',
        mark: StatusLamp(c.waiting == 0 && c.disconnected != 0 ? Lamp.disconnected : Lamp.waiting, size: 14),
        title: w.overviewWaiting,
        value: '${c.waiting}',
        muted: c.waiting == 0,
        sub: c.disconnected == 0 ? '' : w.overviewDisconnected(c.disconnected),
        alert: c.waiting != 0 ? Lamp.waiting : (c.disconnected != 0 ? Lamp.disconnected : null),
        onTap: filterTap(WallFilter.waiting, needs),
        selected: filter == WallFilter.waiting,
      ),
      _MetricCell(
        cellKey: 'count-busy',
        mark: StatusLamp(c.active == 0 ? Lamp.idle : Lamp.active, size: 14),
        title: w.overviewBusyIdle,
        value: '${c.active}/${c.idle}',
        muted: c.active == 0 && c.idle == 0,
        sub: c.connecting == 0 ? '' : w.overviewConnecting(c.connecting),
        onTap: filterTap(WallFilter.busy, c.active),
        selected: filter == WallFilter.busy,
      ),
      _MetricCell(
        cellKey: 'count-devices',
        mark: StatusLamp(allOff ? Lamp.offline : Lamp.active, size: 14),
        title: w.overviewDevicesBusyOnline,
        value: '${busyDevices(entries).clamp(0, online)}/$online',
        muted: allOff,
        sub: load == null ? w.overviewDeviceTotal(devices) : '${w.overviewHeadroom('${load.headroom}')} · ${tightestWord(load)}',
        subColour: load == null ? null : loadColour(t, load.level),
        onTap: (_) => state.showPanel(PanelTab.devices),
      ),
      _MetricCell(
        cellKey: 'count-compute',
        mark: Icon(Icons.bolt, size: 14, color: t.muted),
        title: w.overviewComputeToday,
        value: compute.value,
        muted: compute.value == '—',
        widest: computeWidest,
        sub: compute.sub,
        // A narrow block drops the cost, then the tasks. What the two numbers are: on a hover or a long press.
        subParts: compute.counted == 0 ? null : compute.subParts,
        tip: computeTip,
        onTap: aiInputs.isEmpty
            ? null
            : (cell) async {
                if (aiInputs.length == 1) return openAiUsageDetail(cell, state, aiInputs.single.id);
                // Several devices: each one's numbers, 刷新, and its detail on a tap; a dropdown under the block.
                await showComputeMenu(cell, state, ids: scope == null ? null : ids);
              },
      ),
      _MetricCell(
        cellKey: 'count-traffic',
        mark: LevelBars(traffic ?? 0),
        title: w.overviewTraffic,
        value: traffic == null ? '—' : formatRate(traffic),
        widest: _widestRate,
        muted: traffic == null,
        onTap: traffic == null ? null : filterTap(WallFilter.streaming, streaming),
        selected: filter == WallFilter.streaming,
      ),
    ];
    // The lamps here are a summary, not a session: they stay still (K7).
    return MediaQuery(
      data: MediaQuery.of(context).copyWith(disableAnimations: true),
      child: SizedBox(
        key: const Key('counts'),
        height: _bandHeight,
        child: LayoutBuilder(builder: (context, box) {
          final n = cells.length;
          final each = (box.maxWidth - (n + 1) * _gap) / n;
          final narrow = each < _minCellWidth;
          // Every block at one value size and one title size, whatever each one says.
          final sizes = _rowSizes(context, cells, narrow ? _cellWidth : each);
          Widget typed(Widget w) => _RowType(value: sizes.value, title: sizes.title, child: w);
          // Too narrow to share the width: fixed blocks that scroll sideways.
          if (narrow) {
            return typed(ListView(
              scrollDirection: Axis.horizontal,
              padding: const EdgeInsets.all(_gap),
              children: [
                for (final (i, cell) in cells.indexed) ...[
                  if (i > 0) const SizedBox(width: _gap),
                  SizedBox(width: _cellWidth, child: cell),
                ],
              ],
            ));
          }
          return typed(Padding(
            padding: const EdgeInsets.all(_gap),
            child: Row(children: [
              for (final (i, cell) in cells.indexed) ...[
                if (i > 0) const SizedBox(width: _gap),
                Expanded(child: cell),
              ],
            ]),
          ));
        }),
      ),
    );
  }
}

/// Under the counts row while a filter is on: what the wall keeps, how many, and 清除; with none, a line that says so.
class _FilterLine extends StatelessWidget {
  const _FilterLine({required this.state, required this.filter, required this.count});
  final MainState state;
  final WallFilter filter;
  final int count;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.uiMWords;
    final word = wallFilterWord(filter, w);
    return Padding(
      padding: const EdgeInsets.fromLTRB(_gap, 0, _gap, _gap),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [
          Flexible(
            child: Text(w.overviewFilterLine(word, count),
                key: const Key('wall-filter-line'),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(color: t.text)),
          ),
          const SizedBox(width: 8),
          RappButton.quiet(key: const Key('wall-filter-clear'), label: w.overviewClearFilter, onPressed: state.clearWallFilter),
        ]),
        if (count == 0)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Text(w.overviewFilterEmpty(word), key: const Key('wall-filter-empty'), style: TextStyle(color: t.muted)),
          ),
      ]),
    );
  }
}

/// One block: its mark and title, the value large, and one line under it.
class _MetricCell extends StatelessWidget {
  const _MetricCell({
    required this.cellKey,
    required this.mark,
    required this.title,
    required this.value,
    this.sub = '',
    this.subColour,
    this.muted = false,
    this.alert,
    this.name = false,
    this.onTap,
    this.selected = false,
    this.subParts,
    this.tip,
    this.widest,
    this.titleHead,
    this.subHead,
    this.keepSub = false,
    this.label,
    this.valueTap,
  });

  final String cellKey;

  /// Before [title], joined with 「 · 」. Where there is no room for both it goes to the line under the value instead,
  /// before [subParts] (after a kept warning), and [subHead] is left out.
  final String? titleHead;

  /// Before [subParts] where there is room, cut with an ellipsis; not shown when too little of it would be.
  final String? subHead;

  /// The first of [subParts] is always there, cut if it must be.
  final bool keepSub;

  /// What a screen reader says of the block, instead of its lines one after another.
  final String? label;

  /// The value is a button of its own, apart from the block (项目's 项目经理): its key, what it says on a hover and to a
  /// screen reader, and its tap, given the block's context.
  final ({String key, String said, void Function(BuildContext cell) onTap})? valueTap;

  /// [sub] in parts, most needed first: as many whole parts as fit, from the first, joined with 「 · 」; none when
  /// even the first does not fit. Never cut, never shrunk.
  final List<String>? subParts;

  /// What a hover or a long press says about the block.
  final String? tip;

  /// The widest value the block shows, when its value changes width as it changes: the row's size is worked out
  /// for it, so it does not jump.
  final String? widest;

  /// A lamp, the traffic bars or an icon, before [title].
  final Widget mark;
  final String title;
  final String value;
  final String sub;
  final Color? subColour;
  final bool muted;

  /// Something needs the person (等你, 已断开): accent frame and this lamp's backdrop.
  final Lamp? alert;

  /// The value is a name: cut with an ellipsis instead of shrunk.
  final bool name;

  /// A tap, given the block's context (where a menu opens).
  final void Function(BuildContext cell)? onTap;

  /// Its filter is on: raised, as a picked button is.
  final bool selected;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final radius = BorderRadius.circular(t.r);
    final backdrop = alert == null ? null : rowBackdrop(alert!, t);
    final caption = Theme.of(context).textTheme.bodySmall;
    // Paper: a block whose filter is on is solid black, everything on it white.
    final block = selected && t.eink;
    Color ink(Color c) => block ? t.pickInk : c;
    final shownMark = block ? ColorFiltered(colorFilter: ColorFilter.mode(t.pickInk, BlendMode.srcIn), child: mark) : mark;
    // Every block of the row at the same sizes (SF-261213-32), worked out so that each value and title fits whole;
    // a name is cut with an ellipsis instead. The FittedBoxes are only a guard.
    final type = _RowType.of(context);
    final valueSize = type?.value ?? _valueSize;
    final titleStyle = caption?.copyWith(color: ink(t.muted), fontSize: type?.title);
    Widget fit(Widget w) => name ? w : FittedBox(fit: BoxFit.scaleDown, alignment: Alignment.centerLeft, child: w);
    final own = valueTap;
    // With a button of its own inside, the block says its label itself and leaves the button to be found apart.
    Widget quiet(Widget w) => own == null ? w : ExcludeSemantics(child: w);
    Widget valueBox = fit(Text(
      value,
      key: Key('$cellKey-value'),
      maxLines: 1,
      overflow: name ? TextOverflow.ellipsis : null,
      style: _valueStyle(t, valueSize).copyWith(color: ink(muted ? t.muted : t.text)),
    ));
    if (own != null) {
      valueBox = Tooltip(
        message: own.said,
        excludeFromSemantics: true,
        child: Semantics(
          button: true,
          label: own.said,
          excludeSemantics: true,
          onTap: () => own.onTap(context),
          child: Material(
            type: MaterialType.transparency,
            child: InkWell(
              key: Key(own.key),
              onTap: () => own.onTap(context),
              borderRadius: radius,
              // As wide as the name, so the rest of the block stays the block's; 「—」 is still wide enough for a finger.
              child: ConstrainedBox(constraints: const BoxConstraints(minWidth: 44), child: valueBox),
            ),
          ),
        ),
      );
    }
    // [moved]: [titleHead], when it had no room in the title.
    Widget lines(String title, {String? moved}) => Column(
          mainAxisAlignment: MainAxisAlignment.center,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            quiet(Row(children: [
              shownMark,
              const SizedBox(width: 6),
              Expanded(
                child: FittedBox(
                  fit: BoxFit.scaleDown,
                  alignment: Alignment.centerLeft,
                  child: Text(title, key: Key('$cellKey-title'), maxLines: 1, style: titleStyle),
                ),
              ),
            ])),
            valueBox,
            if (subParts case final parts? when parts.isNotEmpty)
              quiet(_FittedParts(
                  key: Key('$cellKey-sub'),
                  head: moved == null ? subHead : null,
                  parts: moved == null ? parts : [if (keepSub) parts.first, moved, ...parts.skip(keepSub ? 1 : 0)],
                  keepFirst: keepSub || moved != null,
                  tight: moved != null,
                  style: caption?.copyWith(color: ink(subColour ?? t.muted))))
            else
              Text(sub,
                  key: Key('$cellKey-sub'),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: caption?.copyWith(color: ink(subColour ?? t.muted))),
          ],
        );
    final body = Padding(
      padding: const EdgeInsets.symmetric(horizontal: _cellPad, vertical: 4),
      child: switch (titleHead) {
        null => lines(title),
        final head => LayoutBuilder(builder: (context, box) {
            final width = _widthOf(context, titleStyle), room = box.maxWidth - _markRoom;
            // The spaces around the dot go first: they are as wide as two letters, and a short name then stays.
            for (final dot in const [' · ', '·']) {
              final both = '$head$dot$title';
              if (width(both) <= room) return lines(both);
            }
            return lines(title, moved: head);
          }),
      },
    );
    final frame = Container(
      key: Key('frame-$cellKey'),
      decoration: block
          ? BoxDecoration(color: t.pickFill, borderRadius: radius, border: t.frame(t.text))
          : selected
              ? t.raiseBox(border: t.select)
              : t.panelBox(border: alert != null ? t.attention : t.line),
      child: Stack(children: [
        if (backdrop != null) Positioned.fill(child: DecoratedBox(decoration: backdrop)),
        body,
      ]),
    );
    final label = this.label ?? [title, value, if (sub.isNotEmpty) sub, ?tip].join(' ');
    final cell = SizedBox(
      key: Key(cellKey),
      height: 88,
      child: onTap == null
          ? Semantics(container: true, label: label, excludeSemantics: true, child: frame)
          : Semantics(
              button: true,
              selected: selected,
              label: label,
              container: own != null,
              explicitChildNodes: own != null,
              excludeSemantics: own == null,
              onTap: () => onTap!(context),
              child: Material(
                type: MaterialType.transparency,
                child: InkWell(
                    onTap: () => onTap!(context), excludeFromSemantics: own != null, borderRadius: radius, child: frame),
              ),
            ),
    );
    // Hover on a desktop, a long press on a touch screen; the words are in [label] already.
    return tip == null ? cell : Tooltip(message: tip, excludeFromSemantics: true, child: cell);
  }
}

/// How wide a line is in [style] here.
double Function(String) _widthOf(BuildContext context, TextStyle? style) {
  final drawn = DefaultTextStyle.of(context).style.merge(style);
  final scaler = MediaQuery.textScalerOf(context);
  final direction = Directionality.of(context);
  return (s) {
    final p = TextPainter(text: TextSpan(text: s, style: drawn), textDirection: direction, textScaler: scaler, maxLines: 1)
      ..layout();
    final w = p.width;
    p.dispose();
    return w;
  };
}

/// A block's line under its value, in [parts] most needed first: as many whole parts as fit the width, joined with
/// 「 · 」; nothing when even the first is too wide. Never an ellipsis, never shrunk: the same size as every block's.
/// Only [head], before them (a device's name), is cut to make room, and is left out when fewer than [_leastHead] of its
/// characters would show. With [keepFirst] the first part stays whatever the width, cut with an ellipsis if it must be.
/// With [tight] the spaces around the dots go before a part does.
class _FittedParts extends StatelessWidget {
  const _FittedParts(
      {super.key, this.head, required this.parts, this.keepFirst = false, this.tight = false, this.style});
  final String? head;
  final bool keepFirst, tight;
  final List<String> parts;
  final TextStyle? style;

  /// 「Bruc…」 says nothing.
  static const _leastHead = 6;

  String _line(double room, double Function(String) width) {
    for (var n = parts.length; n > 0; n--) {
      for (final dot in [' · ', if (tight) '·']) {
        final s = parts.take(n).join(dot);
        if (width(s) > room) continue;
        final head = this.head;
        if (head == null || n < parts.length) return s;
        final whole = '$head · $s';
        if (width(whole) <= room) return whole;
        final letters = head.characters;
        for (var k = letters.length - 1; k >= _leastHead; k--) {
          final cut = '${letters.take(k).toString().trimRight()}… · $s';
          if (width(cut) <= room) return cut;
        }
        return s;
      }
    }
    return keepFirst && parts.isNotEmpty ? parts.first : '';
  }

  @override
  Widget build(BuildContext context) {
    final width = _widthOf(context, style);
    return LayoutBuilder(
      builder: (context, box) => Text(_line(box.maxWidth, width),
          maxLines: 1, softWrap: false, overflow: keepFirst ? TextOverflow.ellipsis : null, style: style),
    );
  }
}

/// One device on the wall: its column, or its card while folded. [key] is the device id, `local` for 本机.
typedef WallItem = ({String key, bool folded, Widget child});

/// How long a column takes to fold into its card and fly to the deck, or to fly back out and open.
const deckFlight = Duration(milliseconds: 420);

/// The device wall: the folded devices' cards stand in one deck at the far left, evenly spaced under 本机 (its card
/// first when it is folded, its open column on top when it is not); the open columns fill the rest and wrap into rows
/// when they do not fit across. A device that folds shrinks into a card and flies to its place in the deck; one that
/// opens flies back out to its column. Nothing flies when the system asks for less motion.
class _Wall extends StatefulWidget {
  const _Wall({required this.items, this.onMove});
  final List<WallItem> items;

  /// Device [key] was dragged onto device [target] ([_DeviceDrag]); null: the wall takes no drops.
  final void Function(String key, String target)? onMove;

  @override
  State<_Wall> createState() => _WallState();
}

typedef _Flight = ({String key, Rect from, Rect to, bool toCard});

class _WallState extends State<_Wall> with SingleTickerProviderStateMixin {
  final _stack = GlobalKey();
  final _columns = <String, GlobalKey>{};
  final _cards = <String, GlobalKey>{};

  /// One motion for one change: the flights and the columns that slide to their new places move together.
  late final AnimationController _move;

  @override
  void initState() {
    super.initState();
    _move = AnimationController(vsync: this, duration: deckFlight)
      ..addStatusListener((s) {
        if (s == AnimationStatus.completed && mounted) {
          setState(() {
            _flights.clear();
            _shifts.clear();
            _landing.clear();
          });
        }
      });
  }

  /// Where a flight lands is hidden until it has landed.
  final _landing = <String>{};
  final _flights = <_Flight>[];

  /// A column or card that only moved (another one folded or opened): how far it was from where it is now.
  final _shifts = <String, Offset>{};

  GlobalKey _keyOf(String key, bool folded) => (folded ? _cards : _columns).putIfAbsent(key, GlobalKey.new);

  /// Where [k]'s widget is, in the wall's coordinates; null while it is not laid out.
  Rect? _rectOf(GlobalKey k) {
    final box = k.currentContext?.findRenderObject();
    final stack = _stack.currentContext?.findRenderObject();
    if (box is! RenderBox || stack is! RenderBox || !box.hasSize || !box.attached) return null;
    return box.localToGlobal(Offset.zero, ancestor: stack) & box.size;
  }

  @override
  void didUpdateWidget(_Wall old) {
    super.didUpdateWidget(old);
    final now = {for (final i in widget.items) i.key: i.folded};
    // Only a fold or an open moves things; a device coming or going (another scope) does not fly.
    final changed = [for (final i in old.items) if (now[i.key] != null && now[i.key] != i.folded) i.key];
    // The same devices in another order (one was dragged): they slide to their new places.
    final keys = [for (final i in widget.items) i.key], oldKeys = [for (final i in old.items) i.key];
    final reordered = !listEquals(keys, oldKeys) && setEquals(keys.toSet(), oldKeys.toSet());
    if ((changed.isEmpty && !reordered) || MediaQuery.disableAnimationsOf(context)) return;
    // Still laid out where they were: the frame that moves them has not been built yet.
    final before = <String, Rect>{
      for (final i in old.items)
        if (now[i.key] != null)
          i.key: ?_rectOf(_keyOf(i.key, i.folded)),
    };
    _landing.addAll(changed.where(before.containsKey));
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      setState(() {
        _flights.clear();
        _shifts.clear();
        for (final MapEntry(:key, value: from) in before.entries) {
          final folded = now[key]!;
          final to = _rectOf(_keyOf(key, folded));
          if (to == null) {
            _landing.remove(key);
          } else if (changed.contains(key)) {
            _flights.add((key: key, from: from, to: to, toCard: folded));
          } else if (from.topLeft != to.topLeft) {
            _shifts[key] = from.topLeft - to.topLeft;
          }
        }
      });
      _move.forward(from: 0);
    });
  }

  @override
  void dispose() {
    _move.dispose();
    super.dispose();
  }

  double get _p => Curves.easeInOutCubic.transform(_move.value);

  Widget _place(WallItem i) {
    final placed = Opacity(
      opacity: _landing.contains(i.key) ? 0 : 1,
      alwaysIncludeSemantics: true,
      child: KeyedSubtree(key: _keyOf(i.key, i.folded), child: i.child),
    );
    final shift = _shifts[i.key];
    if (shift == null) return _target(i, placed);
    // Painted from where it was to where it is; laid out (and tapped) where it is.
    return _target(
      i,
      AnimatedBuilder(
        animation: _move,
        builder: (context, child) => Transform.translate(offset: shift * (1 - _p), child: child),
        child: placed,
      ),
    );
  }

  /// [child] (device [i]) taking a device dragged onto it: outlined while one is over it.
  Widget _target(WallItem i, Widget child) {
    final onMove = widget.onMove;
    if (onMove == null) return child;
    return DragTarget<_DeviceKey>(
      onWillAcceptWithDetails: (d) => d.data.key != i.key,
      onAcceptWithDetails: (d) => onMove(d.data.key, i.key),
      builder: (context, over, _) {
        if (over.isEmpty) return child;
        final t = RappTokens.of(context);
        return DecoratedBox(
          key: Key('wall-drop-${i.key}'),
          position: DecorationPosition.foreground,
          decoration: BoxDecoration(border: Border.all(color: t.accent, width: 2), borderRadius: BorderRadius.circular(t.r)),
          child: child,
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final items = widget.items;
    final local = items.where((i) => i.key == 'local').firstOrNull;
    final localOpen = local != null && !local.folded;
    final cards = [for (final i in items) if (i.folded) i];
    final open = [for (final i in items) if (!i.folded && i.key != 'local') i];
    return Stack(key: _stack, clipBehavior: Clip.none, children: [
      LayoutBuilder(builder: (context, box) {
        final plan = wallPlan(box.maxWidth, open: open.length, localOpen: localOpen, cards: cards.isNotEmpty);
        // The deck is as wide as what heads it: 本机's open column (as wide as the first row's), else one card.
        final deck = localOpen || cards.isNotEmpty
            ? SizedBox(
                key: const Key('deck'),
                width: plan.deck,
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  if (localOpen) _ColumnWidth(width: plan.deck, child: _place(local)),
                  if (localOpen && cards.isNotEmpty) const SizedBox(height: _gap),
                  Wrap(spacing: _gap, runSpacing: _gap, children: [for (final c in cards) _place(c)]),
                ]),
              )
            : null;
        // Right of the deck: the open columns row by row, all as wide as the first row's. The first row shares its
        // whole width (Expanded, so no rounding leaves a sliver or wraps); a shorter row after it leaves the right empty.
        final rows = <Widget>[];
        var at = 0;
        for (final n in plan.rows) {
          final first = rows.isEmpty;
          if (!first) rows.add(const SizedBox(height: _gap));
          rows.add(Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            for (var j = 0; j < n; j++) ...[
              if (j > 0) const SizedBox(width: _gap),
              if (first)
                Expanded(child: _ColumnWidth(width: plan.col, child: _place(open[at + j])))
              else
                SizedBox(width: plan.col, child: _ColumnWidth(width: plan.col, child: _place(open[at + j]))),
            ],
          ]));
          at += n;
        }
        return Row(key: const Key('wall'), crossAxisAlignment: CrossAxisAlignment.start, children: [
          ?deck,
          if (deck != null && open.isNotEmpty) const SizedBox(width: _gap),
          Expanded(child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: rows)),
        ]);
      }),
      for (final f in _flights)
        AnimatedBuilder(
          key: Key('flight-${f.key}'),
          animation: _move,
          builder: (context, _) {
            final p = _p;
            final r = Rect.lerp(f.from, f.to, p)!;
            // Dealt like a card: a slight turn on the way, square again where it lands.
            final turn = math.sin(math.pi * p) * (f.toCard ? -0.12 : 0.12);
            return Positioned.fromRect(
              rect: r,
              child: IgnorePointer(
                child: Transform.rotate(
                  angle: turn,
                  child: DecoratedBox(
                    decoration: t.panelBox(border: t.text).copyWith(
                      boxShadow: t.shadows([
                        BoxShadow(
                          color: const Color(0x66000000),
                          blurRadius: 18 * math.sin(math.pi * p),
                          offset: Offset(0, 8 * math.sin(math.pi * p)),
                        ),
                      ]),
                    ),
                  ),
                ),
              ),
            );
          },
        ),
    ]);
  }
}

/// A folded device: a vertical badge, at an ID card's proportions (54 × 85.6 mm), the same size for every device.
const _foldedWidth = 60.0;
const _foldedHeight = _foldedWidth * 85.6 / 54;

/// What a folded badge warns of instead of its lamp: the device's load or its AI quota at 注意 or 危险.
typedef BadgeAlert = ({bool danger, String text});

/// The badge's warning for a device ([load] and [usage] as its column has them); null while there is none.
BadgeAlert? badgeAlert(DeviceLoad? load, ({AiUsage usage, bool offline})? usage) {
  final quota = usage == null || usage.offline ? null : aiQuotaLine(usage.usage);
  final loadLevel = load?.level ?? LoadLevel.normal;
  final aiLevel = quota?.level ?? AiLevel.ok;
  if (loadLevel == LoadLevel.normal && aiLevel == AiLevel.ok) return null;
  final words = [
    if (loadLevel != LoadLevel.normal)
      load!.warnings.where((w) => w.level == loadLevel).map((w) => w.text).where((t) => t.isNotEmpty).firstOrNull ??
          uiMNow.overviewHeadroom('${load.headroom ?? '—'}'),
    if (aiLevel != AiLevel.ok) quota!.text,
  ];
  return (danger: loadLevel == LoadLevel.danger || aiLevel == AiLevel.danger, text: words.join(uiMNow.overviewAlertSeparator));
}

/// A folded column, as a badge: the system mark as its photo, the name's initials, and the lamp (a warning sign in
/// 注意 orange or 危险 red while the load or the AI quota is tight). One tap opens it; a long-press, a right-click or a
/// screen reader's 「菜单」 opens the column's menu ([_columnMenu]).
class _FoldedColumn extends StatelessWidget {
  const _FoldedColumn({required this.col, required this.onOpen, this.alert, this.menu});
  final DeviceColumn col;
  final VoidCallback onOpen;

  /// The column's menu, the same as when it is open; null: none.
  final CardMenu? menu;
  final BadgeAlert? alert;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final key = col.id ?? 'local';
    // 本机's badge says 本机: that is what tells this computer from the rest.
    final w = context.uiMWords;
    final name = col.id == null ? w.ovModelThisDevice : col.name;
    final short = col.id == null ? w.overviewThisDeviceBadge : badgeName(name);
    final warn = col.offline ? null : alert;
    final state = warn?.text ?? col.word;
    final face = col.offline ? t.muted : t.text;
    return _DeviceDrag(
      dragKey: key,
      name: name,
      child: SizedBox(
        key: Key('column-$key'),
        width: _foldedWidth,
        height: _foldedHeight,
        child: Tooltip(
          message: '$name · $state',
          excludeFromSemantics: true,
          child: CardGestures(
            label: w.overviewExpandLabel(name, state),
            onTap: onOpen,
            tapKey: Key('column-$key-folded'),
            menu: menu,
            more: false,
            radius: BorderRadius.circular(t.r),
            child: ExcludeSemantics(
              child: Container(
                decoration: t.panelBox(border: warn == null ? t.line : (warn.danger ? t.danger : t.warn)),
                padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 8),
                child: Column(children: [
                  const Spacer(),
                  // About the name's height (15) and the warning sign's (16), so no part outweighs the rest.
                  OsMark(col.os, key: Key('os-mark-$key'), size: 13),
                  const Spacer(),
                  FittedBox(
                    fit: BoxFit.scaleDown,
                    child: Text(
                      short,
                      key: Key('column-$key-badge-name'),
                      maxLines: 1,
                      style: TextStyle(fontWeight: FontWeight.w700, fontSize: 15, color: face),
                    ),
                  ),
                  const Spacer(),
                  if (warn != null)
                    Icon(Icons.warning_amber_rounded,
                        key: Key('column-$key-alert'), size: 16, color: warn.danger ? t.danger : t.warn)
                  else
                    StatusLamp(col.lamp),
                ]),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// The key of a device being dragged on the wall (`local` for 本机).
class _DeviceKey {
  const _DeviceKey(this.key);
  final String key;
}

/// Drags device [dragKey] ([name]) to another place on 全景: dropped on another device, it takes that one's place. A
/// mouse drags once it has moved as far as a finger would ([SlopDraggable]), so a click still taps; a finger drags
/// sideways, so the page still scrolls up and down under it.
class _DeviceDrag extends StatelessWidget {
  const _DeviceDrag({required this.dragKey, required this.name, required this.child});
  final String dragKey;
  final String name;
  final Widget child;

  static bool get _touch => switch (defaultTargetPlatform) {
        TargetPlatform.iOS || TargetPlatform.android => true,
        _ => false,
      };

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final feedback = Material(
      type: MaterialType.transparency,
      child: Container(
        key: Key('wall-drag-$dragKey'),
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
        decoration: t.panelBox(border: t.accent),
        child: Text(name, style: TextStyle(fontWeight: FontWeight.w600, color: t.text)),
      ),
    );
    final lifted = Opacity(opacity: .4, child: child);
    final data = _DeviceKey(dragKey);
    return _touch
        ? Draggable<_DeviceKey>(
            data: data, affinity: Axis.horizontal, feedback: feedback, childWhenDragging: lifted, child: child)
        : SlopDraggable<_DeviceKey>(data: data, feedback: feedback, childWhenDragging: lifted, child: child);
  }
}

class _Column extends StatelessWidget {
  const _Column({
    required this.state,
    required this.col,
    this.monitor,
    this.onFold,
    this.scoped = false,
    this.filtered = false,
    this.others = const [],
  });
  final MainState state;

  /// In a project or the free zone: what is open on this device outside it, folded into 「其他 N」 at the bottom.
  final List<SessionEntry> others;

  /// Under the counts row's filter: only the kept sessions; no default cards, favourites, terminals, guests or
  /// 打开应用.
  final bool filtered;

  /// In a project or the free zone: only its sessions and favourites; the default cards stay.
  final bool scoped;
  final DeviceColumn col;
  final ServiceMonitor? monitor;

  /// Folds the column to a strip: a button beside the name. Every column on the wall has one, so their names, lamps
  /// and cards line up across the row.
  final VoidCallback? onFold;

  /// One of the device's default 终端 / 桌面 cards: the same card and the same tap as a 常用 tile.
  Widget _defaultCard(BuildContext context, AppRef f, Widget? Function(String) noLock) => FavoriteBlock(
        favorite: f,
        keyPrefix: 'ov-default',
        role: '',
        label: state.labelOf(f),
        verb: state.favoriteVerb(f),
        onTap: state.hubUsable && !col.offline
            ? () => state.favoriteAction(f) == FavoriteAction.restore ? showTermRestore(context, state, f.device) : state.openFavorite(f)
            : null,
        middle: noLock(f.bundle),
      );

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final id = col.id;
    final small = Theme.of(context).textTheme.bodySmall;
    // 终端 first, 桌面 second on every remote device (user, 2026-11-30), in a project or 自由区 too: what is pinned
    // never comes and goes (user, 2026-12-04). They leave 常用 and the session list. The 桌面 slot holds the device's
    // desktop whatever project it is in, so it is read from every session, not only the scope's: the open one (or the
    // labelled one) first, else one the column has from elsewhere (在 X 上开着), so it is never there twice.
    final defaults = id == null || filtered
        ? null
        : deviceDefaults(id,
            entries: [for (final e in state.listed) if (e.id == id) e, ...col.entries, ...others],
            terms: state.hub?.termLists[id],
            apps: state.probes[id]?.apps);
    final shown = {defaults?.term?.key, defaults?.deskRef?.key, defaults?.desk?.key};
    // The Host's card is first in its column, above everything (host-card spec §4.1): taken out of the lists here,
    // before they are planned, so it is never under 「还有 N 个」 or 「其他 N」. Not under the counts row's filter.
    final localId = monitor?.status?.id;
    final hostDevice = filtered ? null : id ?? localId;
    final hostTerm = hostDevice == null ? null : hostTermOf(state, hostDevice);
    bool isHost(SessionEntry e) => isHostEntry(e, hostTerm);
    final hostIn = pickHost([for (final e in col.entries) if (e.key != defaults?.desk?.key) e], isHost);
    final hostOut = pickHost([for (final e in others) if (e.key != defaults?.desk?.key) e], isHost);
    final colKey = id ?? 'local';
    // ★ (SF-261213-21): in a scope only its own, as in the side panel. Each goes into the group of how it opens
    // (SF-261212-13): the streamed ones under 桌面, text terminals and the 终端 entry's ★ under 终端.
    final favorites = id == null || filtered
        ? const <AppRef>[]
        : [
            for (final f in state.scopeStars.inside)
              if (f.device == id) f,
          ];
    bool termFavorite(AppRef f) => f.bundle == termsEntry || isTermApp(f.bundle);
    // 本机's own cards: its rapp terminals and who is in. With either, the column is not empty.
    final localTerms = id == null && monitor?.localTerms != null && !filtered;
    // In a scope 本机's terminals split by it as sessions do (`<its service id>/<term id>`); not before it says its id.
    final localRows = localTerms ? MainState.localTermRows(monitor!.localTerms) : const <TermRow>[];
    final localAll = scoped && localId != null
        ? state.splitByScope(localRows, (r) => '$localId/${r.id}')
        : (inside: localRows, outside: const <TermRow>[]);
    bool isHostRow(TermRow r) => id == null && hostTerm != null && r.id == hostTerm;
    final localHost = (
      inside: pickHost(localAll.inside, isHostRow).rest,
      outside: pickHost(localAll.outside, isHostRow).rest,
    );
    // The column's Host card, worked out before the groups: its crew gather under it only while it shows.
    final load = state.columnLoad(id, local: monitor, offline: col.offline);
    // 本机's terminal rows and its Host card's row: one strain, one way to the front, one way to answer.
    final LocalRowWiring? localWiring = id != null
        ? null
        : (
            onFront: defaultTargetPlatform == TargetPlatform.macOS ||
                    defaultTargetPlatform == TargetPlatform.linux ||
                    defaultTargetPlatform == TargetPlatform.windows
                ? state.frontLocalTerm
                : null,
            onAnswer: localId == null
                ? null
                : (r, keys) => state.hub?.replyTerm(localId, r.id, seq: r.ps?.seq, keys: keys),
            onReset: state.resetLocalTerm,
            onQuit: localId == null ? null : (r) => quitLocalAction(state, localId, r),
            onRisk: localId == null ? null : (r) => riskAction(state, localId, r),
            onAdopt: localId == null ? null : (r) => adoptAction(state, localId, r),
          );
    final localStrain = id == null ? state.strainOf(state.localLoadId ?? '', load?.headroom) : null;
    final hostCard = hostDevice == null
        ? null
        : hostSlot(context, state, hostDevice,
            strain: localStrain ?? state.deviceStrain(hostDevice),
            local: localWiring,
            // Found only in 「其他」, it is still not outside: the Host belongs to no project (spec §4.1).
            entry: hostIn.host ?? hostOut.host);
    // 卡片分组 (card-groups spec): the column in three groups, each under its fixed card, one level in. The Host's crew
    // (what its terminal opened, however many steps on, or was handed to it) under its card; the other text terminals
    // under 终端; the other apps under 桌面. A group without its card stands flat where it is.
    final crewOf = hostCard == null || hostDevice == null ? null : hostTerm;
    bool crew(String term) =>
        crewOf != null &&
        isTermApp(term) &&
        openedByHost(term, device: hostDevice!, rows: state.termRowsOf(hostDevice));
    // In a project or the free zone only the crew in it (SF-261224-01, card-groups spec 2026-12-24): the rest stay
    // outside, in 「其他 N」 like any card. One rule for 本机's terminal rows and the other devices' cards: crew are
    // taken from what is inside only, so what shows is what the counts row counts.
    ({List<T> crew, List<T> rest}) crewFrom<T>(List<T> inside, String Function(T) termOf) => (
          crew: [for (final x in inside) if (crew(termOf(x))) x],
          rest: [for (final x in inside) if (!crew(termOf(x))) x],
        );
    final outside = hostOut.rest;
    final crewIn = crewFrom(hostIn.rest, (e) => e.app).crew;
    // Each ★ pinned at the top of its group, under the group's card, in ★ order, never folded (SF-261213-21): not
    // open, its 常用 card; open (here, 别处开着, labelled, a member) its session's card in the same place, and that
    // session not once more below. The pinned 终端 / 桌面, the Host and its crew stand for theirs already.
    final pinned = pinFavorites(favorites, crewFrom(hostIn.rest, (e) => e.app).rest, taken: {
      for (final k in shown) ?k,
      ?hostIn.host?.key,
      ?hostOut.host?.key,
      for (final e in crewIn) e.key,
    });
    final rest = pinned.rest;
    // 本机's crew: its terminal rows in the scope, taken out of 「终端」; those outside it stay in its 「其他 N」.
    final localIn = id == null ? crewFrom(localHost.inside, (r) => r.id) : (crew: const <TermRow>[], rest: localHost.inside);
    final localCrew = localIn.crew;
    final localSplit = (inside: localIn.rest, outside: localHost.outside);
    final localPlan = !localTerms
        ? null
        : localId == null
            ? (
                shown: localSplit.inside.take(MainState.wallShown).toList(),
                folded: localSplit.inside.skip(MainState.wallShown).toList(),
              )
            : state.columnPlan('local-terms', localSplit.inside, (r) => '$localId/${r.id}',
                (r) => state.localTermMatters(localId, r));
    final inbound = id == null && monitor != null && !filtered;
    final localBusy = localTerms || (inbound && (monitor!.status?.sessions.isNotEmpty ?? false));
    // 余力 (device-load §7), read where 需要你 reads it.
    final loadNow = columnLoadNow(state.hub, monitor, id);
    // 不锁屏 sits on this computer's 桌面 card; 本机 has none, so it shows nowhere there.
    Widget? noLock(String app) => id == null
        ? null
        : noLockFor(app,
            id: id, load: load, mac: col.os == DeviceOs.macos, onSet: (on) => state.setNoLock(id, on), say: state.say);
    Widget favoriteCard(AppRef f) => FavoriteBlock(
          state: state,
          favorite: f,
          label: state.labelOf(f),
          verb: state.favoriteVerb(f),
          onTap: state.hubUsable && !col.offline
              ? () => state.favoriteAction(f) == FavoriteAction.restore ? showTermRestore(context, state, f.device) : state.openFavorite(f)
              : null,
          middle: noLock(f.bundle),
        );
    // A ★'s place: its session's card while open, else its 常用 card.
    Widget pinCard(Pin p) => switch (p.entry) {
          final e? => SessionBlock(state: state, entry: e, middle: noLock(e.app)),
          null => favoriteCard(p.favorite),
        };
    // One group: its card, what is under it (each in its kept place, by what a person keeps in mind, the rest under
    // its own 「还有 N 个」 at its end). [cards] builds the cards of a part, [less] levels less far in (under the fold
    // row, which is in already). Null when it has neither card nor anything. With no [name], the one flat list of the
    // column under the counts row's filter, keyed as it was before the groups (`column-<col>`). [pins]: the group's
    // ★ cards, right under its card and before what is open, never folded (the user picked them, a few at most).
    Widget? group<T>(
      String? name, {
      Widget? card,
      required List<T> items,
      required String Function(T) keyOf,
      required bool Function(T) matters,
      required List<Widget> Function(List<T> part, {required bool under}) cards,
      List<Widget> pins = const [],
      bool Function(T)? placeholder,
    }) {
      if (card == null && items.isEmpty && pins.isEmpty) return null;
      // Which show and which fold under 「还有 N 个」: by what a person keeps in mind, each keeping its place. The
      // placeholders (a pinned member whose terminal is gone, SF-261215-01) never take a place before what runs:
      // after it, while the column has room ([MainState.wallShown]), the rest at the end of 「还有 N 个」.
      final last = placeholder == null ? const [] : [for (final i in items) if (placeholder(i)) i];
      final live = last.isEmpty ? items : [for (final i in items) if (!last.contains(i)) i];
      final planned = state.columnPlan(name == null ? 'column-$colKey' : 'column-$colKey-$name', live, keyOf, matters);
      final room = planned.folded.isNotEmpty ? 0 : math.max(0, MainState.wallShown - planned.shown.length);
      final plan = (
        shown: [...planned.shown, ...last.take(room).cast<T>()],
        folded: [...planned.folded, ...last.skip(room).cast<T>()],
      );
      final under = card != null;
      final more = name == null ? colKey : '$colKey-$name';
      return Column(
          key: name == null ? null : Key('column-$colKey-$name'),
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
        ?card,
        for (final (i, w) in [
          for (final w in pins) under ? Padding(padding: const EdgeInsets.only(left: termIndent), child: w) : w,
          ...cards(plan.shown, under: under),
        ].indexed) ...[
          if (i > 0 || card != null) const SizedBox(height: 8),
          w,
        ],
        if (plan.folded.isNotEmpty)
          Padding(
            padding: const EdgeInsets.only(top: 4),
            child: FoldMore(
              foldKey: 'column-$more-more',
              label: context.uiMWords.overviewMoreCount(plan.folded.length),
              closeLabel: context.commonWords.hide,
              indent: under ? termIndent : 0,
              open: state.columnMoreOpen(more),
              onToggle: () => state.openColumnMore(more, !state.columnMoreOpen(more)),
              children: [
                for (final w in cards(plan.folded, under: under)) ...[const SizedBox(height: 8), w],
              ],
            ),
          ),
      ]);
    }

    // A text terminal's card picks up to go to its Host, or back (adopt-term spec §2.2.1).
    Widget dragged(String device, String term, Widget card) => !isTermApp(term)
        ? card
        : AdoptDragSource(state: state, device: device, row: state.listedTermRow(device, term), child: card);
    List<Widget> blocks(List<SessionEntry> part, {required bool under, String? host}) => [
          for (final (entry: e, :depth, :by) in nestEntries(state, part, under: under, host: host))
            dragged(
                e.id,
                e.app,
                SessionBlock(
                    state: state,
                    entry: e,
                    middle: noLock(e.app),
                    depth: depth,
                    by: by)),
        ];
    final hostGroup = id == null
        ? group<TermRow>('host',
            card: hostCard,
            items: localCrew,
            keyOf: (r) => '$localId/${r.id}',
            matters: (r) => state.localTermMatters(localId!, r),
            cards: (part, {required under}) => [
                  for (final (item: r, :depth, :by)
                      in nestItems(state, part, device: (_) => localId!, term: (r) => r.id, under: under, host: crewOf))
                    Padding(
                      padding: EdgeInsets.only(left: termIndent * depth),
                      child: AdoptDragSource(
                        state: state,
                        device: localId!,
                        row: r,
                        child: termRowCard(
                        context,
                        r,
                        by: by,
                        onTap: switch (localWiring?.onFront) { final f? => () => f(r.id), _ => null },
                        onReset: switch (localWiring?.onReset) { final f? => () => f(r.id), _ => null },
                        quit: localWiring?.onQuit?.call(r),
                        adopt: localWiring?.onAdopt?.call(r),
                        strain: localStrain!,
                        now: state.now(),
                        onAnswer: switch (localWiring?.onAnswer) { final a? => (keys) => a(r, keys), _ => null },
                        policy: state.modelPolicyOf(localId),
                      ),
                      ),
                    ),
                ])
        : group<SessionEntry>('host',
            card: hostCard,
            items: crewIn,
            keyOf: (e) => e.key,
            matters: state.entryMatters,
            placeholder: (e) => e.standby == Standby.stopped,
            cards: (part, {required under}) => blocks(part, under: under, host: crewOf));
    // Under the counts row's filter there are no cards: one list, as before the groups (spec: 照原来的位置平排).
    final termGroup = group<SessionEntry>(filtered ? null : 'term',
        // Where a card handed to the Host is dragged back (adopt-term spec §2.2.1).
        card: switch (defaults?.term) {
          final f? => AdoptDropTarget(
              state: state, device: f.device, kind: AdoptDropKind.back, child: _defaultCard(context, f, noLock)),
          _ => null,
        },
        items: [for (final e in rest) if (filtered || isTermApp(e.app)) e],
        keyOf: (e) => e.key,
        matters: state.entryMatters,
            placeholder: (e) => e.standby == Standby.stopped,
        cards: blocks,
        pins: [for (final p in pinned.pins) if (termFavorite(p.favorite)) pinCard(p)]);
    final deskGroup = filtered
        ? null
        : group<SessionEntry>('desk',
        card: switch (defaults) {
          (desk: final e?, deskRef: _, term: _) => SessionBlock(state: state, entry: e, middle: noLock(e.app)),
          (deskRef: final f?, desk: _, term: _) => _defaultCard(context, f, noLock),
          _ => null,
        },
        items: [for (final e in rest) if (!isTermApp(e.app)) e],
        keyOf: (e) => e.key,
        matters: state.entryMatters,
            placeholder: (e) => e.standby == Standby.stopped,
        cards: blocks,
        pins: [for (final p in pinned.pins) if (!termFavorite(p.favorite)) pinCard(p)]);
    final groups = [?hostGroup, ?termGroup, ?deskGroup];
    final name = Text(
      col.name,
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      style: TextStyle(fontWeight: FontWeight.w600, color: col.offline ? t.muted : t.text),
    );
    // The column's menu (card-menu spec §4.1): the ⋯ beside the name, and a long-press or right-click on the name and
    // the lines under it. A tap there does nothing: the column has no session to go into.
    final menu = _columnMenu(context, state, col, monitor: monitor, filtered: filtered, onFold: onFold);
    final heading = Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      if (onFold == null && menu == null)
        name
      else
        Row(children: [
          // The column's label says the name already.
          Expanded(child: ExcludeSemantics(child: name)),
          if (menu != null) _ColumnMore(keyName: colKey, name: col.name, menu: menu),
          // A touch-sized target.
          if (onFold != null) Semantics(
            button: true,
            label: context.uiMWords.overviewFoldName(col.name),
            excludeSemantics: true,
            onTap: onFold,
            child: InkWell(
              key: Key('column-$colKey-fold'),
              borderRadius: BorderRadius.circular(t.r),
              onTap: onFold,
              child: SizedBox.square(dimension: 44, child: Icon(Icons.chevron_left, size: 18, color: t.muted)),
            ),
          ),
        ]),
      const SizedBox(height: 2),
      Row(children: [
        OsMark(col.os, key: Key('os-mark-$colKey')),
        const SizedBox(width: 6),
        StatusLamp(col.lamp),
        const SizedBox(width: 6),
        Flexible(
          child: Text(
            col.path.isEmpty ? col.word : '${col.word} · ${col.path}',
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: small?.copyWith(color: t.muted),
          ),
        ),
      ]),
    ]);
    return SizedBox(
      key: Key('column-${id ?? 'local'}'),
      // As wide as the wall gives it: its row's share, or the deck's for 本机.
      width: _ColumnWidth.of(context),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Padding(
          padding: const EdgeInsets.only(bottom: 8),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            // The heading drags the column to another place on the wall.
            _DeviceDrag(
              dragKey: colKey,
              name: col.name,
              child: menu == null ? heading : CardGestures(label: col.name, menu: menu, more: false, child: heading),
            ),
            if (col.prelogin)
              Padding(
                padding: const EdgeInsets.only(top: 2),
                child: Text(preloginCardText, style: small?.copyWith(color: t.muted)),
              ),
            // The component cards, in the registry's order (components spec §8.3); a component that is off takes no
            // room. 系统资源's is the 余力 row (gone while it is off); AI 用量's card right under it.
            LoadRow(
              id: id ?? 'local',
              load: load,
              loadNow: loadNow,
              // 资源诊断 (SF-261211-01 §11): macOS devices only; 本机 by its own id.
              onDiagnose: switch (id ?? state.localLoadId) {
                final d? when state.canDiagnose(d) => () => openDiag(context, state, d),
                _ => null,
              },
            ),
            aiUsageCardOf(context, state, id),
          ]),
        ),
        // The sessions, then this device's favourites that are not open (one tap opens one). The page scrolls,
        // so the column is as tall as what it holds.
        Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          // The Host's group, first of all.
          if (hostGroup != null) ...[
            hostGroup,
            if (localTerms || termGroup != null || deskGroup != null) const SizedBox(height: 14),
          ],
          // The text terminals rapp-term runs here, first: the ones other devices can open too.
          if (localTerms)
            Padding(
              padding: const EdgeInsets.only(bottom: 14),
              child: switch (localId) {
                // Where one of this machine's terminals handed to its Host is dragged back (adopt-term spec §2.2.1).
                final me? => (Widget w) => AdoptDropTarget(state: state, device: me, kind: AdoptDropKind.back, child: w),
                _ => (Widget w) => w,
              }(LocalTerms(
                rows: localPlan!.shown,
                folded: localPlan.folded,
                others: localSplit.outside,
                foldKey: 'column-local',
                moreOpen: state.columnMoreOpen('local'),
                onMore: (open) => state.openColumnMore('local', open),
                otherOpen: state.columnOtherOpen('local'),
                onOther: (open) => state.openColumnOther('local', open),
                device: localId,
                byOf: localId == null ? null : (r) => state.termByOf(localId, r.id),
                parentLives: state.parentLives,
                deviceName: state.loadDeviceName,
                onNew: state.newLocalTermBusy ? null : state.newLocalTerm,
                onClean: localId != null && state.canClean(localId) ? () => cleanTermsOf(context, state, localId) : null,
                strain: localStrain!,
                now: state.now(),
                onFront: localWiring!.onFront,
                onAnswer: localWiring.onAnswer,
                onReset: localWiring.onReset,
                onQuit: localWiring.onQuit,
                onRisk: localWiring.onRisk,
                onAdopt: localWiring.onAdopt,
                dragOf: localId == null
                    ? null
                    : (r, card) => AdoptDragSource(state: state, device: localId, row: r, child: card),
                modelPolicy: localId == null ? null : state.modelPolicyOf(localId),
              )),
            ),
          // 终端's group, then 桌面's, 14 apart (8 between the cards in one).
          for (final (i, g) in [?termGroup, ?deskGroup].indexed) ...[
            if (i > 0) const SizedBox(height: 14),
            g,
          ],
          if (groups.isEmpty && !localBusy) Text(context.uiMWords.overviewNoApps, style: TextStyle(color: t.muted)),
          // Who is in on this machine: not tasks, so they follow the sessions and open nothing.
          if (inbound)
            InboundGroup(
              sessions: monitor!.status?.sessions ?? const [],
              known: state.knownName,
              now: state.now,
              onKick: monitor!.kick,
              labels: monitor!.labels == null
                  ? null
                  : LocalLabels(
                      table: monitor!.labels!,
                      set: (app, title, note) => monitor!.setLabel(app, title: title, note: note),
                      reset: monitor!.resetLabel,
                      say: state.say,
                    ),
            ),
          // In a scope, what else is open on this device: one quiet row at the bottom, a tap unfolds it.
          if (outside.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: FoldMore(
                foldKey: 'column-$colKey-other',
                label: context.uiMWords.otherFoldCount(outside.length),
                open: state.columnOtherOpen(colKey),
                onToggle: () => state.openColumnOther(colKey, !state.columnOtherOpen(colKey)),
                waiting: outside.any((e) => e.lamp == Lamp.waiting),
                dim: true,
                children: [
                  for (final (entry: e, :depth, :by) in nestEntries(state, outside)) ...[
                    const SizedBox(height: 8),
                    SessionBlock(state: state, entry: e, middle: noLock(e.app), outside: true, depth: depth, by: by),
                  ],
                ],
              ),
            ),
          // In a scope, its terminals that ended (SF-261218-04): no card each, one grey line at the end; a tap opens the
          // scope's 恢复终端 list of this device.
          if (scoped && !filtered && (id ?? localId) != null)
            EndedLine(state: state, device: (id ?? localId)!, colKey: colKey),
        ]),
        // rapp's own services this device uses (中心服务, LLM 网关), only on 本机.
        if (id == null && !filtered)
          LocalServices(
            sync: state.stateSync,
            llm: state.llm,
            llmApi: state.llmApi,
            hostApi: monitor ?? state.hub,
            localId: monitor?.status?.id,
            nameOf: state.deviceName,
            onWho: () => openWhoPage(context, state.whoDir, nameOf: state.deviceName),
          ),
        // The version, and on a remote column 打开应用 at the right: all its apps in one menu.
        if ((col.version != null || id != null) && !filtered)
          Padding(
            padding: EdgeInsets.only(top: id == null ? 14 : 6),
            child: Row(children: [
              Expanded(
                child: col.version == null
                    ? const SizedBox.shrink()
                    : Text(col.version!,
                        key: Key('version-${id ?? 'local'}'),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: small?.copyWith(color: t.muted)),
              ),
              if (id != null) _OpenAppsLink(id: id, name: col.name, enabled: state.hubUsable && !col.offline, state: state),
            ]),
          ),
      ]),
    );
  }
}

/// A device column's menu (card-menu spec §4.1), the same on the open column and on its folded strip: the device in
/// short on top; first its Host (host-card spec §3) wherever the device says how its Host is, one row and no other
/// (SF-261213-22: 上岗, 重新上岗, 下岗 and 设置 are on the Host card's own menu); then 「重连」 (another device), 「改名…」 (本机, once its service has said its name), 「组件…」, 「文档」 (on a phone or tablet, a device that keeps some), 「终端 app…」 (本机), 「折叠」 ([onFold]) or 「展开」
/// ([onOpen]); then the device's projects (本机 by its service's id; none without a project or under the counts row's
/// filter). Null: nothing in it.
CardMenu? _columnMenu(BuildContext context, MainState state, DeviceColumn col,
    {ServiceMonitor? monitor, bool filtered = false, VoidCallback? onFold, VoidCallback? onOpen}) {
  final id = col.id;
  final k = id ?? 'local';
  final w = context.uiMWords;
  final m = monitor;
  final localName = id == null ? m?.status?.name ?? '' : '';
  // A device the user folded (SF-261212-11) is not connected: what needs it waits until it is open, and 「展开」 is its
  // 「重连」 (the same action), so the menu does not offer both.
  final leftAlone = id != null && state.deviceFolded(id);
  final components = leftAlone ? null : componentsSourceOf(state, id);
  final termApps = id == null && showsTermApps(state.localOs, m?.localTerms?.own?.launchers ?? const []);
  final tagId = filtered || state.projects.isEmpty ? null : id ?? m?.status?.id;
  final hostId = id ?? m?.status?.id;
  final host = hostId == null ? null : state.hostPresenceOf(hostId);
  final fold = onFold ?? onOpen;
  final actions = [
    if (id != null && !leftAlone)
      CardMenuAction(
        key: Key('column-menu-reconnect-$k'),
        label: w.overviewReconnect,
        enabled: state.hubUsable && state.probes[id]?.lamp != Lamp.connecting,
        onPick: (_, _) => state.reconnectDevice(id),
      ),
    if (m != null && localName.isNotEmpty)
      CardMenuAction(
        key: const Key('column-menu-rename-local'),
        label: w.overviewRename,
        onPick: (c, _) => askDeviceName(c,
            current: m.status?.name ?? localName, save: (n) => _saveLocalName(state, m, n)),
      ),
    if (components != null)
      CardMenuAction(
        key: Key('column-menu-components-$k'),
        label: w.overviewComponents,
        onPick: (c, _) => openComponentsPage(c, components),
      ),
    if (id != null && !leftAlone && listsDocuments(state, id))
      CardMenuAction(
        key: Key('column-menu-documents-$k'),
        label: w.overviewDocuments,
        onPick: (c, _) => openDocumentsPage(c, state, id),
      ),
    if (id != null && !leftAlone && state.canClean(id))
      CardMenuAction(
        key: const Key('column-menu-clean'),
        label: w.cleanMenu,
        onPick: (c, _) => cleanTermsOf(c, state, id),
      ),
    if (termApps)
      CardMenuAction(
        key: Key('column-menu-term-apps-$k'),
        label: w.overviewTermApps,
        onPick: (c, _) => Navigator.of(c).push(MaterialPageRoute<void>(builder: (_) => TermAppsPage(state: state))),
      ),
    if (fold != null)
      CardMenuAction(
        key: Key('column-menu-fold-$k'),
        label: onFold != null ? w.overviewFold : w.overviewExpand,
        onPick: (_, _) async => fold(),
      ),
  ];
  final primary = host == null ? null : _hostAction(state, w, hostId!, k, host);
  final projects = tagId == null ? null : ProjectTarget.device(state, tagId);
  if (primary == null && actions.isEmpty && projects == null) return null;
  return CardMenu(
    detail: CardDetail(
      lines: cardLines(
        title: id == null ? (localName.isEmpty ? w.ovModelThisDevice : localName) : col.name,
        kind: null,
        others: [osWord(col.os), col.word, col.path],
      ),
    ),
    offerDetail: false,
    primary: primary,
    actions: actions,
    projects: projects,
  );
}

/// The Host's one row in device [id]'s menu by how it is now (host-card spec §3, SF-261213-22): only `on` has a card
/// on the wall, and the row goes there; without a card it is the one thing to do then (set it up, wake it, put it to
/// work now, open its settings).
CardMenuAction _hostAction(MainState state, UiML10n w, String id, String keyName, HostPresence p) {
  // Asked for when the row shows, not every time the column does: the profiles are looked up from the row's own
  // context, so the wall does not rebuild with them.
  Widget avatar({bool lamp = false}) => Builder(builder: (c) {
        final profiles = HostProfilesScope.maybeOf(c);
        profiles?.touch(id);
        return HostAvatar(
          name: p.name,
          id: id,
          bytes: profiles?.avatarOf(id),
          size: 22,
          lamp: !lamp ? null : switch (state.hostRowOf(id)) { final r? => MainState.localTermLamp(r), _ => null },
        );
      });
  final (label, lead) = switch (p.kind) {
    HostKind.none => ('$hostSetUpWord…', null),
    HostKind.off => (w.overviewWakeHost(p.name), avatar()),
    HostKind.starting => (w.overviewHostStarting(p.name), null),
    HostKind.failed => (w.overviewHostFailed(p.name), null),
    HostKind.on => ('Host · ${p.name}', avatar(lamp: true)),
  };
  return CardMenuAction(
    key: Key('column-menu-host-$keyName'),
    label: label,
    lead: lead,
    onPick: (c, _) => _pickHost(c, state, id, p.kind),
  );
}

/// A pick of the Host's row, by how it was when the menu opened.
Future<void> _pickHost(BuildContext context, MainState state, String id, HostKind kind) async {
  switch (kind) {
    case HostKind.none:
      await openHostSetUp(context, id);
    case HostKind.off:
      await state.wakeHost(id);
    case HostKind.failed:
      await openHostSettings(context, id);
    case HostKind.on:
      state.revealCard('host-slot-$id', device: id);
    case HostKind.starting:
      await onboardHostFromMenu(context, state, id);
  }
}

/// The ⋯ beside a column's name, 44 square: the column's [menu], under it.
class _ColumnMore extends StatelessWidget {
  const _ColumnMore({required this.keyName, required this.name, required this.menu});
  final String keyName;
  final String name;
  final CardMenu menu;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Builder(builder: (anchor) {
      void open() {
        final box = anchor.findRenderObject()! as RenderBox;
        unawaited(showCardMenu(anchor, box.localToGlobal(Offset(0, box.size.height)), menu));
      }

      return Semantics(
        button: true,
        label: context.uiMWords.overviewColumnMenu(name),
        excludeSemantics: true,
        onTap: open,
        child: InkWell(
          key: Key('column-$keyName-menu'),
          borderRadius: BorderRadius.circular(t.r),
          onTap: open,
          child: SizedBox.square(dimension: 44, child: Icon(Icons.more_horiz, size: cardMoreGlyphSize, color: t.muted)),
        ),
      );
    });
  }
}

/// 「打开应用 ▾」at the foot of a remote column; a tap opens the device's app menu right under it.
class _OpenAppsLink extends StatelessWidget {
  const _OpenAppsLink({required this.id, required this.name, required this.enabled, required this.state});
  final String id;
  final String name;
  final bool enabled;
  final MainState state;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final color = enabled ? t.info : t.fade(t.muted, 0.6);
    final style = Theme.of(context).textTheme.bodySmall?.copyWith(color: color);
    return Builder(builder: (anchor) {
      final onTap = enabled ? () => showOpenAppsMenu(anchor, state, id) : null;
      return Semantics(
        button: true,
        enabled: enabled,
        label: context.uiMWords.overviewOpenAppsLabel(name),
        excludeSemantics: true,
        onTap: onTap,
        child: InkWell(
          key: Key('open-apps-$id'),
          borderRadius: BorderRadius.circular(t.r),
          onTap: onTap,
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 48),
            child: Padding(
              padding: const EdgeInsets.only(left: 8),
              child: Row(mainAxisSize: MainAxisSize.min, children: [
                Text(context.uiMWords.overviewOpenApps, style: style),
                Icon(Icons.arrow_drop_down, size: 18, color: color),
              ]),
            ),
          ),
        ),
      );
    });
  }
}

/// The least width of a project cell (自由区 and the projects).
const _projectCellWidth = 200.0;

/// At most this many project cells stand in a row (SF-261213-24): they are narrower than the device columns (5).
const _maxProjectCols = 6;

/// Project cells in rows by [rowPlan], like the device wall (SF-261213-24): the first row fills the width, the rows
/// after it keep its cell width and start at the left.
class _ProjectGrid extends StatelessWidget {
  const _ProjectGrid({super.key, required this.children, this.width});
  final List<Widget> children;

  /// The width to lay out across; null: the width it is given (a LayoutBuilder, which has no intrinsic size).
  final double? width;

  @override
  Widget build(BuildContext context) {
    final w = width;
    if (w != null) return _rows(w);
    return LayoutBuilder(builder: (context, box) => _rows(box.maxWidth));
  }

  Widget _rows(double width) {
    final plan = rowPlan(width, children.length, min: _projectCellWidth, most: _maxProjectCols);
    final rows = <Widget>[];
    var at = 0;
    for (final n in plan.rows) {
      final first = rows.isEmpty;
      if (!first) rows.add(const SizedBox(height: _gap));
      rows.add(Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
        for (var j = 0; j < n; j++) ...[
          if (j > 0) const SizedBox(width: _gap),
          // The first row shares its whole width (Expanded, so no rounding leaves a sliver); later rows keep its width.
          if (first) Expanded(child: children[at + j]) else SizedBox(width: plan.col, child: children[at + j]),
        ],
      ]));
      at += n;
    }
    return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: rows);
  }
}

/// The project row: 自由区 first, then the projects, in rows like the device wall (SF-261213-24); a tap on any goes to
/// its 全景 (SF-261214-01). No projects (or in a scope, where they are 其他 N 个项目 under the wall): nothing at all
/// (project spec §5). Clips and transfers are on the
/// panel's 资源 tab (SF-261213-05).
class _ThirdLayer extends StatelessWidget {
  const _ThirdLayer({required this.state, this.width});
  final MainState state;

  /// The page's width, where the row stands in a SliverFillRemaining (see [_ProjectGrid.width]).
  final double? width;

  @override
  Widget build(BuildContext context) {
    final projects = state.scope.filters ? const <Project>[] : orderedProjects(state.projects);
    if (projects.isEmpty) return const SizedBox.shrink();
    return Padding(
      padding: const EdgeInsets.all(_gap),
      child: _ProjectGrid(key: const Key('ov-projects'), width: width == null ? null : width! - 2 * _gap, children: [
        _FreeZoneCell(state: state),
        for (final p in projects) _ProjectCell(state: state, project: p),
      ]),
    );
  }
}

/// A framed, tappable third-layer cell.
class _Cell extends StatelessWidget {
  const _Cell({
    required this.cellKey,
    required this.label,
    required this.onTap,
    required this.child,
  });
  final String cellKey;
  final String label;
  final VoidCallback onTap;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return SizedBox(
      key: Key(cellKey),
      // As wide as its place in the grid ([_ProjectGrid]).
      height: 88,
      child: Semantics(
        button: true,
        label: label,
        excludeSemantics: true,
        onTap: onTap,
        child: Material(
          type: MaterialType.transparency,
          child: InkWell(
            onTap: onTap,
            borderRadius: BorderRadius.circular(t.r),
            child: Container(
              decoration: t.panelBox(border: t.line),
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
              child: child,
            ),
          ),
        ),
      ),
    );
  }
}

class _FreeZoneCell extends StatelessWidget {
  const _FreeZoneCell({required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final entries = [
      for (final e in state.listed)
        if (inScope(const Scope.freeZone(), state.tagsOfSession(e.key), state.projects)) e,
    ];
    return _Cell(
      cellKey: 'ov-project-free-zone',
      label: MainState.freeZoneLabel,
      onTap: state.switchFreeZone,
      child: Column(mainAxisAlignment: MainAxisAlignment.center, crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(
          MainState.freeZoneLabel,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: TextStyle(color: t.text, fontWeight: FontWeight.w600),
        ),
        const SizedBox(height: 6),
        Wrap(spacing: 6, runSpacing: 4, children: [
          for (final e in entries) StatusLamp(e.lamp),
        ]),
      ]),
    );
  }
}

/// A project's cell, here and under 其他 N 个项目: a tap goes to the project, on its 全景 (SF-261214-01), as the
/// 自由区 cell does.
class _ProjectCell extends StatelessWidget {
  const _ProjectCell({required this.state, required this.project});
  final MainState state;
  final Project project;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return _Cell(
      cellKey: 'ov-project-${project.id}',
      label: project.name,
      onTap: () => state.switchProject(project.id),
      child: Column(mainAxisAlignment: MainAxisAlignment.center, crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(
          project.name,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: TextStyle(color: t.text, fontWeight: FontWeight.w600),
        ),
        const SizedBox(height: 6),
        Wrap(spacing: 6, runSpacing: 4, children: [
          for (final m in project.members) StatusLamp(state.memberLamp(m)),
        ]),
      ]),
    );
  }
}

/// 本机名 from the overview's box: like 名称 on the 本机 page, the center first when it keeps names, then this
/// computer's service. Throws what the box shows: `bad name` for a name the rule refuses, or the words to say.
Future<void> _saveLocalName(MainState state, ServiceMonitor m, String name) async {
  final clean = DeviceNames.clean(name);
  if (clean == null) throw ServiceException('bad name');
  Future<String?> here(String n) async {
    final r = await m.setName(n);
    return r == null ? upgradeServiceText : (r ? null : renameFailedText);
  }

  final names = state.names;
  final id = m.status?.id;
  final said = names != null && names.available && id != null && id.isNotEmpty
      ? await renameDevice(names, id, clean, here)
      : await here(clean);
  if (said != null) throw said;
}
