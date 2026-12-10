// The overview (全景): status counts, the device wall, and (Task 4) the project/resource layer.
// It takes the stage's place; the top bar and overlays stay as they are.
import 'dart:math' as math;

import 'package:flutter/foundation.dart' show defaultTargetPlatform;
import 'package:flutter/material.dart';

import '../embed/traffic_label.dart';
import '../host_presence.dart';
import '../host_profile_model.dart' show HostProfilesScope;
import '../hub_client.dart' show TermRow;
import '../service_client.dart';
import 'access_setup.dart' show openAccessPage;
import 'ai_usage_card.dart' show aiUsageCardOf, openAiUsageDetail;
import 'components_page.dart' show ComponentsSource, componentsSourceOf, openComponentsPage;
import 'controls.dart' show RappButton, RappMenuItem, menuAt, showRappMenu;
import 'inbound.dart';
import 'lan_start.dart';
import 'lamp.dart';
import 'device_os.dart';
import 'device_name_dialog.dart';
import '../pages/rename_device.dart' show renameDevice, renameFailedText, upgradeServiceText;
import '../state/device_names.dart' show DeviceNames;
import '../ai_usage_model.dart' show AiLevel, AiPeriod, AiUsage, aiHours, aiQuotaLine;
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
import 'host_avatar.dart';
import 'host_settings_page.dart' show openHostSettings, openHostSetUp;
import 'host_slot.dart';
import 'prefs.dart' show FirstLayer;
import 'project_tags.dart' show showDeviceTagList;
import 'projects.dart' show orderedProjects;
import 'scope.dart' show Scope, ScopeKind, inScope;
import 'session_block.dart';
import 'session_model.dart' show SessionEntry;
import 'term_apps.dart' show TermAppsPage, showsTermApps;
import 'term_restore_dialog.dart' show showTermRestore;
import 'workspace_store.dart';
import 'tokens.dart';

const _gap = 12.0;
const _colWidth = 220.0;
const _cellWidth = 150.0;

/// Below this, the first row's blocks stop sharing the width and scroll sideways at [_cellWidth].
const _minCellWidth = 108.0;

/// Height of the counts row and of the project/resource row.
const _bandHeight = 88 + 2 * _gap;

/// The corner illustration's largest side, in logical pixels.
const overviewArtMaxSide = 440.0;

class Overview extends StatelessWidget {
  const Overview({super.key, required this.state, this.monitor});
  final MainState state;

  /// This machine's service: who is in (正在被接入, on the 本机 column). Null where there is none (iOS).
  final ServiceMonitor? monitor;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge([state, state.resources, ?monitor]),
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
        List<DeviceColumn> columnsOf(List<SessionEntry> es) => deviceColumns(
              hosts: hosts,
              probes: state.probes,
              // The labelled sessions that are not open stand at the end of their device's column (not counted).
              entries: es,
              name: state.deviceName,
              localVersion: state.hub?.version,
              localOs: state.localOs,
              localName: monitor?.status?.name,
            );
        // In a scope: 本机 always, a device tagged with the project (or 自由区) always (only the scope's things in
        // the column), any other device while something of the scope is open on it (here, elsewhere, or a terminal).
        final scopeCols = columnsOf(split.inside)
            .where((c) => !scoped || c.id == null || c.entries.isNotEmpty || state.deviceInScope(c.id!))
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
        // A folded badge's right-click or long-press opens its device's 「所属项目」 list (none without a project).
        ValueChanged<Offset>? deviceTags(BuildContext context, String? id) => id == null || state.projects.isEmpty
            ? null
            : (at) => showDeviceTagList(context, at, state: state, deviceId: id);
        return Stack(children: [
          Positioned.fill(child: OverviewArt(projectsFirst: projectsFirst)),
          // The page scrolls up and down; the wall wraps its columns into rows when they do not fit across
          // (iPad spec §7.2). With room to spare the project/resource row still sits at the bottom.
          CustomScrollView(key: const Key('overview'), slivers: [
            SliverToBoxAdapter(
              child: scoped
                  ? _MetricsRow(
                      state: state,
                      entries: inScoped,
                      scopeName: scope.projectId == null
                          ? '自由区'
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
                        onAdd: () {
                          state.askAddDevice();
                          state.showPanel(PanelTab.devices);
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
            if (projectsFirst) SliverToBoxAdapter(child: _ThirdLayer(state: state)),
            SliverPadding(
              padding: const EdgeInsets.symmetric(horizontal: _gap),
              sliver: SliverToBoxAdapter(
                child: _Wall(items: [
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
                                  onTags: deviceTags(context, monitor?.status?.id)),
                            )
                    else if (state.deviceFolded(c.id!))
                      (
                        key: c.id!,
                        folded: true,
                        child: _FoldedColumn(
                            col: c,
                            alert: badgeAlert(state.columnLoad(c.id, offline: c.offline), state.aiUsageOf(c.id)),
                            onOpen: () => state.foldDevice(c.id!, false),
                            onTags: deviceTags(context, c.id)),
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
                    label: '其他 $otherCount 个项目',
                    waiting: (includeFreeZone && state.freeZoneWaiting) || outProjects.any((p) => state.projectWaiting(p.id)),
                    resetToken: state.scopeEpoch,
                    children: [
                      Align(
                        alignment: Alignment.centerLeft,
                        child: Padding(
                          padding: const EdgeInsets.symmetric(vertical: _gap),
                          child: Wrap(spacing: _gap, runSpacing: _gap, children: [
                            if (includeFreeZone) _FreeZoneCell(state: state),
                            for (final p in outProjects)
                              _ProjectCell(state: state, project: p, onTap: () => state.switchProject(p.id)),
                          ]),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            if (!projectsFirst)
              SliverFillRemaining(
                hasScrollBody: false,
                child: Align(alignment: Alignment.bottomCenter, child: _ThirdLayer(state: state)),
              )
            else
              const SliverToBoxAdapter(child: SizedBox(height: _gap)),
          ]),
        ]);
      },
    );
  }
}

/// The theme's illustration ([RappTokens.overviewArt]), behind the device wall's bottom-right corner,
/// just above the project/resource row. Decoration only: it takes no pointer events, is hidden from
/// screen readers, and a missing or unreadable file paints nothing.
class OverviewArt extends StatelessWidget {
  const OverviewArt({super.key, this.projectsFirst = false});

  /// The project row is above the wall, so the wall's corner is the bottom edge.
  final bool projectsFirst;

  @override
  Widget build(BuildContext context) {
    final asset = RappTokens.of(context).overviewArtAsset;
    if (asset == null) return const SizedBox.shrink();
    return LayoutBuilder(builder: (context, c) {
      // Between the counts row and the project/resource row; at most 45% of the width.
      final side = math.min(overviewArtMaxSide, math.min(c.maxWidth * .45, c.maxHeight - 2 * _bandHeight));
      if (side < 48) return const SizedBox.shrink();
      final px = (side * MediaQuery.devicePixelRatioOf(context)).round();
      return Stack(children: [
        Positioned(
          right: _gap,
          bottom: projectsFirst ? 0 : _bandHeight,
          width: side,
          height: side,
          child: IgnorePointer(
            child: ExcludeSemantics(
              child: Image.asset(
                asset,
                key: const Key('overview-art'),
                fit: BoxFit.contain,
                cacheWidth: px,
                filterQuality: FilterQuality.medium,
                errorBuilder: (_, _, _) => const SizedBox.shrink(),
              ),
            ),
          ),
        ),
      ]);
    });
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
    final compute = computeToday(scope == null
        ? [for (final d in state.aiDeviceUsages) d.usage]
        : [
            for (final id in ids)
              if (state.aiUsageOf(id) case (usage: final u, offline: false)) u,
          ]);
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
    // 今日算力's devices, as the block sums them: this machine as null.
    final aiDevices = scope == null
        ? [for (final d in state.aiDeviceUsages) (id: d.id == state.localLoadId ? null : d.id, name: d.name, usage: d.usage)]
        : [
            for (final id in ids)
              if (state.aiUsageOf(id) case (usage: final u, offline: false)) (id: id, name: state.deviceName(id), usage: u),
          ];
    // 本机 is always up; the lamp goes out when no device of the scope (in 全部: no added one) is.
    final allOff = scope == null ? devices > 1 && online <= 1 : online == 0;
    final cells = <Widget>[
      if (scopeName case final name?)
        _MetricCell(
          cellKey: 'count-project',
          mark: Icon(Icons.folder_outlined, size: 14, color: t.muted),
          title: '项目',
          value: name,
          small: true,
          name: true,
          sub: '${entries.length} 个会话',
          onTap: (_) => switch (state.currentProject) {
            final id? => state.showProject(id),
            null => state.showPanel(PanelTab.projects),
          },
        ),
      _MetricCell(
        cellKey: 'count-waiting',
        mark: StatusLamp(c.waiting == 0 && c.disconnected != 0 ? Lamp.disconnected : Lamp.waiting, size: 14),
        title: '等你',
        value: '${c.waiting}',
        muted: c.waiting == 0,
        sub: c.disconnected == 0 ? '' : '已断开 ${c.disconnected}',
        alert: c.waiting != 0 ? Lamp.waiting : (c.disconnected != 0 ? Lamp.disconnected : null),
        onTap: filterTap(WallFilter.waiting, needs),
        selected: filter == WallFilter.waiting,
      ),
      _MetricCell(
        cellKey: 'count-busy',
        mark: StatusLamp(c.active == 0 ? Lamp.idle : Lamp.active, size: 14),
        title: '在忙/空闲',
        value: '${c.active}/${c.idle}',
        muted: c.active == 0 && c.idle == 0,
        sub: c.connecting == 0 ? '' : '连接中 ${c.connecting}',
        onTap: filterTap(WallFilter.busy, c.active),
        selected: filter == WallFilter.busy,
      ),
      _MetricCell(
        cellKey: 'count-devices',
        mark: StatusLamp(allOff ? Lamp.offline : Lamp.active, size: 14),
        title: '设备 忙/在线',
        value: '${busyDevices(entries).clamp(0, online)}/$online',
        muted: allOff,
        sub: load == null ? '共 $devices 台' : '余力 ${load.headroom} · ${tightestWord(load)}',
        subColour: load == null ? null : loadColour(t, load.level),
        onTap: (_) => state.showPanel(PanelTab.devices),
      ),
      _MetricCell(
        cellKey: 'count-compute',
        mark: Icon(Icons.bolt, size: 14, color: t.muted),
        title: '今日算力',
        value: compute.value,
        muted: compute.value == '—',
        sub: compute.sub,
        onTap: aiDevices.isEmpty
            ? null
            : (cell) async {
                if (aiDevices.length == 1) return openAiUsageDetail(cell, state, aiDevices.single.id);
                // Several devices: which one first.
                final box = cell.findRenderObject() as RenderBox;
                final i = await showRappMenu<int>(
                  cell,
                  position: menuAt(cell, box.localToGlobal(Offset(0, box.size.height))),
                  items: [
                    for (final (i, d) in aiDevices.indexed)
                      RappMenuItem<int>(
                        key: Key('compute-device-${d.id ?? 'local'}'),
                        value: i,
                        label: '${d.name} · ${aiHours((d.usage.today ?? const AiPeriod()).busyMin)}',
                      ),
                  ],
                );
                if (i != null && cell.mounted) await openAiUsageDetail(cell, state, aiDevices[i].id);
              },
      ),
      _MetricCell(
        cellKey: 'count-traffic',
        mark: LevelBars(traffic ?? 0),
        title: '流量',
        value: traffic == null ? '—' : formatRate(traffic),
        muted: traffic == null,
        small: true,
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
          // Too narrow to share the width: fixed blocks that scroll sideways.
          if (each < _minCellWidth) {
            return ListView(
              scrollDirection: Axis.horizontal,
              padding: const EdgeInsets.all(_gap),
              children: [
                for (final (i, cell) in cells.indexed) ...[
                  if (i > 0) const SizedBox(width: _gap),
                  SizedBox(width: _cellWidth, child: cell),
                ],
              ],
            );
          }
          return Padding(
            padding: const EdgeInsets.all(_gap),
            child: Row(children: [
              for (final (i, cell) in cells.indexed) ...[
                if (i > 0) const SizedBox(width: _gap),
                Expanded(child: cell),
              ],
            ]),
          );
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
    final word = wallFilterWord(filter);
    return Padding(
      padding: const EdgeInsets.fromLTRB(_gap, 0, _gap, _gap),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [
          Flexible(
            child: Text('只看$word · $count 个会话',
                key: const Key('wall-filter-line'),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(color: t.text)),
          ),
          const SizedBox(width: 8),
          RappButton.quiet(key: const Key('wall-filter-clear'), label: '✕ 清除', onPressed: state.clearWallFilter),
        ]),
        if (count == 0)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Text('现在没有$word的会话', key: const Key('wall-filter-empty'), style: TextStyle(color: t.muted)),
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
    this.small = false,
    this.name = false,
    this.onTap,
    this.selected = false,
  });

  final String cellKey;

  /// A lamp, the traffic bars or an icon, before [title].
  final Widget mark;
  final String title;
  final String value;
  final String sub;
  final Color? subColour;
  final bool muted;

  /// Something needs the person (等你, 已断开): accent frame and this lamp's backdrop.
  final Lamp? alert;

  /// A longer value (a name, a rate) that does not fit 30px.
  final bool small;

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
    // A number or a rate shrinks to fit a narrow block; a name is cut with an ellipsis.
    Widget fit(Widget w) => name ? w : FittedBox(fit: BoxFit.scaleDown, alignment: Alignment.centerLeft, child: w);
    final body = Padding(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
      child: Column(
        mainAxisAlignment: MainAxisAlignment.center,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(children: [
            mark,
            const SizedBox(width: 6),
            // Narrow blocks shrink the words rather than cut them.
            Expanded(
              child: FittedBox(
                fit: BoxFit.scaleDown,
                alignment: Alignment.centerLeft,
                child: Text(title, maxLines: 1, style: caption?.copyWith(color: t.muted)),
              ),
            ),
          ]),
          fit(Text(
            value,
            key: Key('$cellKey-value'),
            maxLines: 1,
            overflow: name ? TextOverflow.ellipsis : null,
            style: TextStyle(
              fontFamily: small ? null : t.mono,
              fontFamilyFallback: small ? null : t.monoFallback,
              fontSize: small ? 20 : 30,
              height: small ? 1.65 : 1.1,
              fontWeight: FontWeight.w600,
              color: muted ? t.muted : t.text,
            ),
          )),
          Text(sub,
              key: Key('$cellKey-sub'),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: caption?.copyWith(color: subColour ?? t.muted)),
        ],
      ),
    );
    final frame = Container(
      key: Key('frame-$cellKey'),
      decoration: selected ? t.raiseBox(border: t.text) : t.panelBox(border: alert != null ? t.accent : t.line),
      child: Stack(children: [
        if (backdrop != null) Positioned.fill(child: DecoratedBox(decoration: backdrop)),
        body,
      ]),
    );
    final label = [title, value, if (sub.isNotEmpty) sub].join(' ');
    return SizedBox(
      key: Key(cellKey),
      height: 88,
      child: onTap == null
          ? Semantics(container: true, label: label, excludeSemantics: true, child: frame)
          : Semantics(
              button: true,
              selected: selected,
              label: label,
              excludeSemantics: true,
              onTap: () => onTap!(context),
              child: Material(
                type: MaterialType.transparency,
                child: InkWell(onTap: () => onTap!(context), borderRadius: radius, child: frame),
              ),
            ),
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
  const _Wall({required this.items});
  final List<WallItem> items;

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
    if (changed.isEmpty || MediaQuery.disableAnimationsOf(context)) return;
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
    if (shift == null) return placed;
    // Painted from where it was to where it is; laid out (and tapped) where it is.
    return AnimatedBuilder(
      animation: _move,
      builder: (context, child) => Transform.translate(offset: shift * (1 - _p), child: child),
      child: placed,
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
    // The deck is as wide as what heads it: 本机's open column, else one card.
    final deckWidth = localOpen ? _colWidth : _foldedWidth;
    final deck = localOpen || cards.isNotEmpty
        ? SizedBox(
            key: const Key('deck'),
            width: deckWidth,
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              if (localOpen) _place(local),
              if (localOpen && cards.isNotEmpty) const SizedBox(height: _gap),
              Wrap(spacing: _gap, runSpacing: _gap, children: [for (final c in cards) _place(c)]),
            ]),
          )
        : null;
    return Stack(key: _stack, clipBehavior: Clip.none, children: [
      Row(key: const Key('wall'), crossAxisAlignment: CrossAxisAlignment.start, children: [
        ?deck,
        if (deck != null && open.isNotEmpty) const SizedBox(width: _gap),
        Expanded(
          child: Wrap(spacing: _gap, runSpacing: _gap, children: [for (final o in open) _place(o)]),
        ),
      ]),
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
                      boxShadow: [
                        BoxShadow(
                          color: const Color(0x66000000),
                          blurRadius: 18 * math.sin(math.pi * p),
                          offset: Offset(0, 8 * math.sin(math.pi * p)),
                        ),
                      ],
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
          '余力 ${load.headroom ?? '—'}',
    if (aiLevel != AiLevel.ok) quota!.text,
  ];
  return (danger: loadLevel == LoadLevel.danger || aiLevel == AiLevel.danger, text: words.join('；'));
}

/// A folded column, as a badge: the system mark as its photo, the name's initials, and the lamp (a warning sign in
/// 注意 orange or 危险 red while the load or the AI quota is tight). One tap opens it.
class _FoldedColumn extends StatelessWidget {
  const _FoldedColumn({required this.col, required this.onOpen, this.alert, this.onTags});
  final DeviceColumn col;
  final VoidCallback onOpen;

  /// A right-click or long-press: the device's 「所属项目」 list at that point; null: none.
  final ValueChanged<Offset>? onTags;
  final BadgeAlert? alert;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final key = col.id ?? 'local';
    // 本机's badge says 本机: that is what tells this computer from the rest.
    final name = col.id == null ? '本机' : col.name;
    final short = col.id == null ? '本机' : badgeName(name);
    final warn = col.offline ? null : alert;
    final state = warn?.text ?? col.word;
    final face = col.offline ? t.muted : t.text;
    return SizedBox(
      key: Key('column-$key'),
      width: _foldedWidth,
      height: _foldedHeight,
      child: Tooltip(
        message: '$name · $state',
        excludeFromSemantics: true,
        child: Semantics(
          button: true,
          label: '展开 $name，$state',
          excludeSemantics: true,
          onTap: onOpen,
          child: GestureDetector(
            onSecondaryTapUp: onTags == null ? null : (d) => onTags!(d.globalPosition),
            onLongPressStart: onTags == null ? null : (d) => onTags!(d.globalPosition),
            child: Material(
              type: MaterialType.transparency,
              child: InkWell(
                key: Key('column-$key-folded'),
                onTap: onOpen,
                borderRadius: BorderRadius.circular(t.r),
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
      ),
    );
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
            ? () => state.favoriteVerb(f) == '恢复' ? showTermRestore(context, state, f.device) : state.openFavorite(f)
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
    // open desktop whatever project it is in, so it is read from every session, not only the scope's.
    final defaults = id == null || filtered
        ? null
        : deviceDefaults(id,
            entries: [for (final e in state.listed) if (e.id == id) e],
            terms: state.hub?.termLists[id],
            apps: state.probes[id]?.apps);
    final shown = {defaults?.term?.key, defaults?.deskRef?.key};
    // The Host's card is first in its column, above everything (host-card spec §4.1): taken out of the lists here,
    // before they are planned, so it is never under 「还有 N 个」 or 「其他 N」. Not under the counts row's filter.
    final localId = monitor?.status?.id;
    final hostDevice = filtered ? null : id ?? localId;
    final hostTerm = hostDevice == null ? null : hostTermOf(state, hostDevice);
    bool isHost(SessionEntry e) => isHostEntry(e, hostTerm);
    final hostIn = pickHost([for (final e in col.entries) if (e.key != defaults?.desk?.key) e], isHost);
    final hostOut = pickHost([for (final e in others) if (e.key != defaults?.desk?.key) e], isHost);
    final entries = hostIn.rest;
    final outside = hostOut.rest;
    final colKey = id ?? 'local';
    // 常用: in a scope only its own, as in the side panel.
    final favorites = id == null || filtered
        ? const <AppRef>[]
        : [
            for (final f in state.scopeFavorites.inside)
              if (f.device == id && !shown.contains(f.key)) f,
          ];
    // 本机's own cards: its rapp terminals and who is in. With either, the column is not empty.
    final localTerms = id == null && monitor?.localTerms != null && !filtered;
    // In a scope 本机's terminals split by it as sessions do (`<its service id>/<term id>`); not before it says its id.
    final localRows = localTerms ? MainState.localTermRows(monitor!.localTerms) : const <TermRow>[];
    final localAll = scoped && localId != null
        ? state.splitByScope(localRows, (r) => '$localId/${r.id}')
        : (inside: localRows, outside: const <TermRow>[]);
    bool isHostRow(TermRow r) => id == null && hostTerm != null && r.id == hostTerm;
    final localSplit = (
      inside: pickHost(localAll.inside, isHostRow).rest,
      outside: pickHost(localAll.outside, isHostRow).rest,
    );
    // Which show and which fold under 「还有 N 个」: by what a person keeps in mind, each keeping its place.
    final plan = state.columnPlan('column-$colKey', entries, (e) => e.key, state.entryMatters);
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
    final load = state.columnLoad(id, local: monitor, offline: col.offline);
    final loadNow = columnLoadNow(state.hub, monitor, id);
    // 本机's terminal rows and its Host card's row: one strain, one way to the front, one way to answer.
    final LocalRowWiring? localWiring = id != null
        ? null
        : (
            onFront: defaultTargetPlatform == TargetPlatform.macOS || defaultTargetPlatform == TargetPlatform.windows
                ? state.frontLocalTerm
                : null,
            onAnswer: localId == null
                ? null
                : (r, keys) => state.hub?.replyTerm(localId, r.id, seq: r.ps?.seq, keys: keys),
          );
    final localStrain = id == null ? state.strainOf(state.localLoadId ?? '', load?.headroom) : null;
    final hostCard = hostDevice == null
        ? null
        : hostSlot(context, state, hostDevice,
            strain: localStrain ?? state.deviceStrain(hostDevice),
            local: localWiring,
            // Found only in 「其他」, it is still not outside: the Host belongs to no project (spec §4.1).
            entry: hostIn.host ?? hostOut.host);
    // 不锁屏 sits on this computer's 桌面 card; 本机 has none, so it shows nowhere there.
    Widget? noLock(String app) => id == null
        ? null
        : noLockFor(app,
            id: id, load: load, mac: col.os == DeviceOs.macos, onSet: (on) => state.setNoLock(id, on), say: state.say);
    final name = Text(
      col.name,
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      style: TextStyle(fontWeight: FontWeight.w600, color: col.offline ? t.muted : t.text),
    );
    // 本机's name is where it is renamed: a tap opens the same box as 名称 on the 本机 settings page. Only with a
    // service that has said its name (not on iOS/Android).
    final m = monitor;
    final current = m?.status?.name ?? '';
    final title = id != null || m == null || current.isEmpty
        ? name
        : Semantics(
            button: true,
            label: '改名 ${col.name}',
            excludeSemantics: true,
            onTap: () => askDeviceName(context, current: current, save: (n) => _saveLocalName(state, m, n)),
            child: InkWell(
              key: const Key('column-local-name'),
              borderRadius: BorderRadius.circular(t.r),
              onTap: () => askDeviceName(context, current: current, save: (n) => _saveLocalName(state, m, n)),
              child: Align(alignment: Alignment.centerLeft, child: name),
            ),
          );
    // The column's 「⋯」: 「重连」 connects to another device anew, 「项目」 ticks the projects this device is tagged with (project-devices spec; 本机 by its
    // service's id, none without a project), 「组件…」 asks for the device's components (本机 only with a service),
    // 「终端 app…」 orders 本机's terminal apps.
    final components = componentsSourceOf(state, id);
    final tagId = filtered || state.projects.isEmpty ? null : id ?? monitor?.status?.id;
    final termApps = id == null && showsTermApps(state.localOs, monitor?.localTerms?.own?.launchers ?? const []);
    // Its Host (host-card spec §3): first in the menu wherever the device says how its Host is.
    final hostId = id ?? localId;
    final hostMenu = hostId != null && state.hostPresenceOf(hostId) != null ? hostId : null;
    final menu = id == null && components == null && tagId == null && !termApps && hostMenu == null
        ? null
        : _ColumnMenu(
            keyName: id ?? 'local',
            name: col.name,
            state: state,
            deviceId: id,
            tagId: tagId,
            components: components,
            termApps: termApps,
            hostDevice: hostMenu);
    return SizedBox(
      key: Key('column-${id ?? 'local'}'),
      width: _colWidth,
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Padding(
          padding: const EdgeInsets.only(bottom: 8),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            if (onFold == null && menu == null)
              title
            else
              Row(children: [
                Expanded(child: title),
                ?menu,
                // A touch-sized target.
                if (onFold != null) Semantics(
                  button: true,
                  label: '折叠 ${col.name}',
                  excludeSemantics: true,
                  onTap: onFold,
                  child: InkWell(
                    key: Key('column-${id ?? 'local'}-fold'),
                    borderRadius: BorderRadius.circular(t.r),
                    onTap: onFold,
                    child: SizedBox.square(dimension: 44, child: Icon(Icons.chevron_left, size: 18, color: t.muted)),
                  ),
                ),
              ]),
            const SizedBox(height: 2),
            Row(children: [
              OsMark(col.os, key: Key('os-mark-${id ?? 'local'}')),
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
            if (col.prelogin)
              Padding(
                padding: const EdgeInsets.only(top: 2),
                child: Text(preloginCardText, style: small?.copyWith(color: t.muted)),
              ),
            // The component cards, in the registry's order (components spec §8.3); a component that is off takes no
            // room. 系统资源's is the 余力 row (gone while it is off); AI 用量's card right under it.
            LoadRow(id: id ?? 'local', load: load, loadNow: loadNow),
            aiUsageCardOf(context, state, id),
          ]),
        ),
        // The sessions, then this device's favourites that are not open (one tap opens one). The page scrolls,
        // so the column is as tall as what it holds.
        Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          // The Host's card, first of all.
          if (hostCard != null) ...[
            hostCard,
            SizedBox(height: localTerms ? 14 : 8),
          ],
          // The text terminals rapp-term runs here, first: the ones other devices can open too.
          if (localTerms)
            Padding(
              padding: const EdgeInsets.only(bottom: 14),
              child: LocalTerms(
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
                strain: localStrain!,
                now: state.now(),
                onFront: localWiring!.onFront,
                onAnswer: localWiring.onAnswer,
              ),
            ),
          if (defaults?.term case final f?) ...[
            _defaultCard(context, f, noLock),
            const SizedBox(height: 8),
          ],
          if (defaults?.desk case final e?) ...[
            SessionBlock(state: state, entry: e, middle: noLock(e.app)),
            const SizedBox(height: 8),
          ] else if (defaults?.deskRef case final f?) ...[
            _defaultCard(context, f, noLock),
            const SizedBox(height: 8),
          ],
          if (entries.isEmpty &&
              hostCard == null &&
              defaults?.term == null &&
              defaults?.desk == null &&
              defaults?.deskRef == null &&
              !localBusy)
            Text('没有打开的 app', style: TextStyle(color: t.muted)),
          // What is open on the device: what a person keeps in mind (and enough to fill), each in its kept place;
          // the rest under 「还有 N 个」.
          for (final (i, (entry: e, :depth, :by)) in nestEntries(state, plan.shown).indexed) ...[
            if (i > 0) const SizedBox(height: 8),
            SessionBlock(state: state, entry: e, middle: noLock(e.app), depth: depth, by: by),
          ],
          if (plan.folded.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: FoldMore(
                foldKey: 'column-$colKey-more',
                label: '还有 ${plan.folded.length} 个',
                closeLabel: '收起',
                open: state.columnMoreOpen(colKey),
                onToggle: () => state.openColumnMore(colKey, !state.columnMoreOpen(colKey)),
                children: [
                  for (final (entry: e, :depth, :by) in nestEntries(state, plan.folded)) ...[
                    const SizedBox(height: 8),
                    SessionBlock(state: state, entry: e, middle: noLock(e.app), depth: depth, by: by),
                  ],
                ],
              ),
            ),
          // Who is in on this machine: not tasks, so they follow the sessions and open nothing.
          if (inbound)
            InboundGroup(
              sessions: monitor!.status?.sessions ?? const [],
              hosts: state.hub?.hosts ?? const [],
              now: state.now,
              onKick: monitor!.kick,
              names: state.names,
              labels: monitor!.labels == null
                  ? null
                  : LocalLabels(
                      table: monitor!.labels!,
                      set: (app, title, note) => monitor!.setLabel(app, title: title, note: note),
                      reset: monitor!.resetLabel,
                      say: state.say,
                    ),
            ),
          if (favorites.isNotEmpty) ...[
            Padding(
              padding: const EdgeInsets.only(top: 14, bottom: 6),
              child: Text('常用', style: small?.copyWith(color: t.muted, letterSpacing: t.labelSpacing * t.textSize)),
            ),
            for (final (i, f) in favorites.indexed) ...[
              if (i > 0) const SizedBox(height: 8),
              FavoriteBlock(
                state: state,
                favorite: f,
                label: state.labelOf(f),
                verb: state.favoriteVerb(f),
                onTap: state.hubUsable && !col.offline
                    ? () => state.favoriteVerb(f) == '恢复' ? showTermRestore(context, state, f.device) : state.openFavorite(f)
                    : null,
                middle: noLock(f.bundle),
              ),
            ],
          ],
          // In a scope, what else is open on this device: one quiet row at the bottom, a tap unfolds it.
          if (outside.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: FoldMore(
                foldKey: 'column-$colKey-other',
                label: '其他 ${outside.length}',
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

/// The ⋯ beside a column's name: its menu. 「组件…」 (components spec §8.3) opens the device's 组件 page.
class _ColumnMenu extends StatelessWidget {
  const _ColumnMenu(
      {required this.keyName,
      required this.name,
      required this.state,
      this.deviceId,
      this.tagId,
      this.components,
      this.termApps = false,
      this.hostDevice});
  final String keyName;
  final String name;
  final MainState state;

  /// The other device 「重连」 connects to anew; null on 本机.
  final String? deviceId;

  /// The device's id for 「项目」; null: no 「项目」 (no project yet, or 本机 without a service).
  final String? tagId;

  /// Null: no 「组件…」.
  final ComponentsSource? components;

  /// 「终端 app…」: 本机 only; another device's are under 设备 › 终端.
  final bool termApps;

  /// The device whose Host has the first row (本机 by its service's id); null: no Host row.
  final String? hostDevice;

  /// The Host's row by how it is now (host-card spec §3), or null.
  RappMenuItem<String>? _hostItem(BuildContext context, String id, HostPresence p) {
    final key = Key('column-menu-host-$keyName');
    Widget avatar({Lamp? lamp}) {
      final profiles = HostProfilesScope.maybeOf(context);
      profiles?.touch(id);
      return HostAvatar(name: p.name, id: id, bytes: profiles?.avatarOf(id), size: 22, lamp: lamp);
    }

    return switch (p.kind) {
      HostKind.none => RappMenuItem(value: 'host', label: '创建 Host…', key: key),
      HostKind.off => RappMenuItem(value: 'host', label: '唤醒 ${p.name}', lead: avatar(), key: key),
      HostKind.starting => RappMenuItem(value: 'host', label: '${p.name}正在起来', enabled: false, key: key),
      HostKind.failed => RappMenuItem(value: 'host', label: '${p.name}没起来 · 打开设置', key: key),
      HostKind.on => RappMenuItem(
          value: 'host',
          label: 'Host · ${p.name}',
          lead: avatar(lamp: switch (state.hostRowOf(id)) { final r? => MainState.localTermLamp(r), _ => null }),
          key: key),
    };
  }

  /// A pick of the Host's row, by how it was when the menu opened.
  Future<void> _host(BuildContext anchor, String id, HostKind kind) async {
    switch (kind) {
      case HostKind.none:
        await openHostSetUp(anchor, id);
      case HostKind.off:
        await state.wakeHost(id);
      case HostKind.failed:
        await openHostSettings(anchor, id);
      case HostKind.on:
        state.revealCard('host-slot-$id', device: id);
      case HostKind.starting:
        break;
    }
  }

  Future<void> _open(BuildContext anchor) async {
    final box = anchor.findRenderObject()! as RenderBox;
    final at = box.localToGlobal(Offset(0, box.size.height));
    final n = tagId == null ? 0 : state.deviceTagCount(tagId!);
    final hostId = hostDevice;
    final host = hostId == null ? null : state.hostPresenceOf(hostId);
    final hostItem = host == null ? null : _hostItem(anchor, hostId!, host);
    final rest = <RappMenuItem<String>>[
      if (deviceId case final id?)
        RappMenuItem(
            value: 'reconnect',
            label: '重连',
            enabled: state.hubUsable && state.probes[id]?.lamp != Lamp.connecting,
            key: Key('column-menu-reconnect-$keyName')),
      if (tagId != null)
        RappMenuItem(value: 'projects', label: n == 0 ? '项目 ▸' : '项目（$n）▸', key: Key('column-menu-projects-$keyName')),
      if (components != null)
        RappMenuItem(value: 'components', label: '组件…', key: Key('column-menu-components-$keyName')),
      if (termApps) RappMenuItem(value: 'term-apps', label: '终端 app…', key: Key('column-menu-term-apps-$keyName')),
    ];
    final pick = await showRappMenu<String>(
      anchor,
      position: menuAt(anchor, at),
      items: [
        ?hostItem,
        if (hostItem != null && rest.isNotEmpty) const RappMenuItem.divider(),
        ...rest,
      ],
    );
    if (pick == 'host' && anchor.mounted) await _host(anchor, hostId!, host!.kind);
    if (pick == 'reconnect') await state.reconnectDevice(deviceId!);
    // 「项目」 opens the same tick list as a card's 「#」, where the menu was.
    if (pick == 'projects' && anchor.mounted) await showDeviceTagList(anchor, at, state: state, deviceId: tagId!);
    if (pick == 'components' && anchor.mounted) await openComponentsPage(anchor, components!);
    if (pick == 'term-apps' && anchor.mounted) {
      await Navigator.of(anchor).push(MaterialPageRoute<void>(builder: (_) => TermAppsPage(state: state)));
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Builder(
      builder: (anchor) => Semantics(
        button: true,
        label: '$name 的菜单',
        excludeSemantics: true,
        onTap: () => _open(anchor),
        child: InkWell(
          key: Key('column-$keyName-menu'),
          borderRadius: BorderRadius.circular(t.r),
          onTap: () => _open(anchor),
          child: SizedBox.square(dimension: 44, child: Icon(Icons.more_horiz, size: 18, color: t.muted)),
        ),
      ),
    );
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
    final color = enabled ? t.on : t.muted.withValues(alpha: 0.6);
    final style = Theme.of(context).textTheme.bodySmall?.copyWith(color: color);
    return Builder(builder: (anchor) {
      final onTap = enabled ? () => showOpenAppsMenu(anchor, state, id) : null;
      return Semantics(
        button: true,
        enabled: enabled,
        label: '打开应用，$name',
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
                Text('打开应用', style: style),
                Icon(Icons.arrow_drop_down, size: 18, color: color),
              ]),
            ),
          ),
        ),
      );
    });
  }
}

const _projectCellWidth = 200.0;
const _resourcesWidth = 300.0;

/// Projects (scrolling) on the left, the resources cell pinned to the right (K13); no projects, no cell.
class _ThirdLayer extends StatelessWidget {
  const _ThirdLayer({required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    // In a scope the projects are 其他 N 个项目 under the wall; only the resources stay here.
    final projects = state.scope.filters ? const <Project>[] : orderedProjects(state.projects);
    return SizedBox(
      height: 88 + 2 * _gap,
      child: Row(children: [
        Expanded(
          // No projects: nothing here, not even a word (project spec §5).
          child: projects.isEmpty
              ? const SizedBox.shrink()
              : ListView.separated(
                  key: const Key('ov-projects'),
                  scrollDirection: Axis.horizontal,
                  padding: const EdgeInsets.all(_gap),
                  itemCount: projects.length + 1,
                  separatorBuilder: (_, _) => const SizedBox(width: _gap),
                  itemBuilder: (_, i) => i == 0
                      ? _FreeZoneCell(state: state)
                      : _ProjectCell(state: state, project: projects[i - 1]),
                ),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(0, _gap, _gap, _gap),
          child: _ResourcesCell(state: state),
        ),
      ]),
    );
  }
}

/// A framed, tappable third-layer cell.
class _Cell extends StatelessWidget {
  const _Cell({
    required this.cellKey,
    required this.width,
    required this.label,
    required this.onTap,
    required this.child,
  });
  final String cellKey;
  final double width;
  final String label;
  final VoidCallback onTap;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return SizedBox(
      key: Key(cellKey),
      width: width,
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
      width: _projectCellWidth,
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

class _ProjectCell extends StatelessWidget {
  const _ProjectCell({required this.state, required this.project, this.onTap});
  final MainState state;
  final Project project;

  /// Default: show it in the projects tab. 其他 N 个项目 switches to it instead.
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return _Cell(
      cellKey: 'ov-project-${project.id}',
      width: _projectCellWidth,
      label: project.name,
      onTap: onTap ?? () => state.showProject(project.id),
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

class _ResourcesCell extends StatelessWidget {
  const _ResourcesCell({required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final clips = clipSummary(state.resources.clips);
    final transfers = transferSummary(state.resources.running);
    return _Cell(
      cellKey: 'ov-resources',
      width: _resourcesWidth,
      label: '$clips，$transfers',
      onTap: () => state.showPanel(PanelTab.resources),
      child: Column(mainAxisAlignment: MainAxisAlignment.center, crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(clips, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: t.text)),
        const SizedBox(height: 4),
        Text(transfers, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: t.muted)),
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
