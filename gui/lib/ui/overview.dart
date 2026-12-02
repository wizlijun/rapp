// The overview (全景): status counts, the device wall, and (Task 4) the project/resource layer.
// It takes the stage's place; the top bar and overlays stay as they are.
import 'dart:math' as math;

import 'package:flutter/foundation.dart' show defaultTargetPlatform;
import 'package:flutter/material.dart';

import '../embed/traffic_label.dart';
import '../service_client.dart';
import 'access_setup.dart' show openAccessPage;
import 'ai_usage_card.dart' show aiUsageCardOf;
import 'components_page.dart' show ComponentsSource, componentsSourceOf, openComponentsPage;
import 'controls.dart' show RappMenuItem, menuAt, showRappMenu;
import 'inbound.dart';
import 'lan_start.dart';
import 'lamp.dart';
import 'device_os.dart';
import 'device_name_dialog.dart';
import '../pages/rename_device.dart' show renameDevice, renameFailedText, upgradeServiceText;
import '../state/device_names.dart' show DeviceNames;
import 'load_row.dart';
import 'no_lock_toggle.dart';
import 'local_services.dart';
import 'local_terms.dart';
import 'os_mark.dart';
import 'main_state.dart';
import 'open_apps_menu.dart';
import 'overview_model.dart';
import 'other_fold.dart';
import 'prefs.dart' show FirstLayer;
import 'projects.dart' show orderedProjects;
import 'session_block.dart';
import 'term_restore_dialog.dart' show showTermRestore;
import 'workspace_store.dart';
import 'tokens.dart';

const _gap = 12.0;
const _colWidth = 220.0;
const _cellWidth = 150.0;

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
        final counts = overviewCounts(entries, online: state.onlineDevices, devices: state.deviceCount);
        // In a project or the free zone the wall holds only what is in it.
        final inScoped = scoped ? state.splitByScope(state.listed, (e) => e.key).inside : state.listed;
        final cols = deviceColumns(
          hosts: hosts,
          probes: state.probes,
          // The labelled sessions that are not open stand at the end of their device's column (not counted).
          entries: inScoped,
          name: state.deviceName,
          localVersion: state.hub?.version,
          localOs: state.localOs,
          localName: monitor?.status?.name,
        ).where((c) => !scoped || c.entries.isNotEmpty).toList();
        final outProjects = scoped
            ? [for (final p in orderedProjects(state.projects)) if (p.id != scope.projectId) p]
            : const <Project>[];
        final projectsFirst = state.prefs.first == FirstLayer.project;
        return Stack(children: [
          Positioned.fill(child: OverviewArt(projectsFirst: projectsFirst)),
          // The page scrolls up and down; the wall wraps its columns into rows when they do not fit across
          // (iPad spec §7.2). With room to spare the project/resource row still sits at the bottom.
          CustomScrollView(key: const Key('overview'), slivers: [
            SliverToBoxAdapter(
              child: scoped
                  ? _ScopeHead(
                      name: scope.projectId == null ? '自由区' : state.projects.where((p) => p.id == scope.projectId).firstOrNull?.name ?? '',
                      counts: scopeCounts(inScoped))
                  : _CountsRow(state: state, counts: counts),
            ),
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
                      ),
                    ),
                  ),
                ),
              ),
            if (projectsFirst) SliverToBoxAdapter(child: _ThirdLayer(state: state)),
            SliverPadding(
              padding: const EdgeInsets.symmetric(horizontal: _gap),
              sliver: SliverToBoxAdapter(
                child: Wrap(
                  key: const Key('wall'),
                  spacing: _gap,
                  runSpacing: _gap,
                  children: [
                    for (final c in cols)
                      // 本机 folds to a narrow strip while nobody is connected in (always on iPad/Duo).
                      if (c.id == null)
                        _LocalFold(state: state, col: c, monitor: monitor)
                      // Every other device folds when the user folds it, and stays so (fewer to read).
                      else if (state.deviceFolded(c.id!))
                        _FoldedColumn(
                            col: c,
                            noLock: state.columnLoad(c.id, offline: c.offline)?.noLock == true,
                            onOpen: () => state.foldDevice(c.id!, false))
                      else
                        _Column(
                            state: state, col: c, monitor: monitor, scoped: scoped, onFold: () => state.foldDevice(c.id!, true)),
                  ],
                ),
              ),
            ),
            if (outProjects.isNotEmpty)
              SliverToBoxAdapter(
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(_gap, _gap, _gap, 0),
                  // Keyed: it stays open whatever changes around it.
                  child: OtherFold(
                    key: const ValueKey('ov-other-fold-widget'),
                    foldKey: 'ov-other-fold',
                    count: outProjects.length,
                    label: '其他 ${outProjects.length} 个项目',
                    // Only the projects in the fold light it: a wait in 自由区 is not behind it.
                    waiting: outProjects.any((p) => state.projectWaiting(p.id)),
                    resetToken: state.scopeEpoch,
                    children: [
                      Align(
                        alignment: Alignment.centerLeft,
                        child: Padding(
                          padding: const EdgeInsets.symmetric(vertical: _gap),
                          child: Wrap(spacing: _gap, runSpacing: _gap, children: [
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

class _CountsRow extends StatelessWidget {
  const _CountsRow({required this.state, required this.counts});
  final MainState state;
  final OverviewCounts counts;

  @override
  Widget build(BuildContext context) {
    final c = counts;
    Widget cell(String name, Lamp lamp, int n, String label, {bool alert = false, VoidCallback? onTap}) =>
        _CountCell(
          cellKey: 'count-$name',
          lamp: lamp,
          value: '$n',
          muted: n == 0,
          label: label,
          alert: alert && n != 0,
          onTap: onTap,
        );
    // The lamps here are a summary, not a session: they stay still (K7).
    return MediaQuery(
      data: MediaQuery.of(context).copyWith(disableAnimations: true),
      child: SizedBox(
        key: const Key('counts'),
        height: 88 + 2 * _gap,
        child: ListView(
          scrollDirection: Axis.horizontal,
          padding: const EdgeInsets.all(_gap),
          children: [
            cell('active', Lamp.active, c.active, '活动'),
            const SizedBox(width: _gap),
            cell('idle', Lamp.idle, c.idle, '空闲'),
            const SizedBox(width: _gap),
            cell('connecting', Lamp.connecting, c.connecting, '连接中'),
            const SizedBox(width: _gap),
            cell('disconnected', Lamp.disconnected, c.disconnected, '已断开',
                alert: true,
                onTap: c.disconnected != 0 && state.hub != null ? () => state.showCorner(Corner.needs) : null),
            const SizedBox(width: _gap),
            cell('waiting', Lamp.waiting, c.waiting, '等你', alert: true),
            const SizedBox(width: _gap),
            _CountCell(
              cellKey: 'count-online',
              // 本机 is always up and counted; the lamp goes out when every added device is off.
              lamp: c.devices > 1 && c.online <= 1 ? Lamp.offline : Lamp.active,
              value: '${c.online}/${c.devices}',
              muted: c.devices > 1 && c.online <= 1,
              label: '设备在线',
              onTap: () => state.showPanel(PanelTab.devices),
            ),
            const SizedBox(width: _gap),
            _CountCell(
              cellKey: 'count-traffic',
              bars: state.embeds ? state.totalBytesPerSecond : 0,
              value: state.embeds ? formatRate(state.totalBytesPerSecond) : '—',
              muted: false,
              label: '总流量',
              small: true,
            ),
          ],
        ),
      ),
    );
  }
}

class _CountCell extends StatelessWidget {
  const _CountCell({
    required this.cellKey,
    this.lamp,
    this.bars,
    required this.value,
    required this.muted,
    required this.label,
    this.alert = false,
    this.small = false,
    this.onTap,
  });

  final String cellKey;
  final Lamp? lamp;

  /// Set instead of [lamp] for the traffic cell.
  final int? bars;
  final String value;
  final bool muted;
  final String label;

  /// Nonzero 已断开/等你: accent frame and backdrop.
  final bool alert;

  /// A longer value (a rate) that does not fit 30px.
  final bool small;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final radius = BorderRadius.circular(t.r);
    final backdrop = alert && lamp != null ? rowBackdrop(lamp!, t) : null;
    final body = Padding(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
      child: Column(
        mainAxisAlignment: MainAxisAlignment.center,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (bars != null) LevelBars(bars!) else StatusLamp(lamp!, size: 14),
          Text(
            value,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
              fontFamily: t.mono,
              fontFamilyFallback: t.monoFallback,
              fontSize: small ? 18 : 30,
              height: 1.1,
              fontWeight: FontWeight.w600,
              color: muted ? t.muted : t.text,
            ),
          ),
          Text(label, maxLines: 1, style: TextStyle(color: t.muted)),
        ],
      ),
    );
    final frame = Container(
      key: Key('frame-$cellKey'),
      decoration: t.panelBox(border: alert ? t.accent : t.line),
      child: Stack(children: [
        if (backdrop != null) Positioned.fill(child: DecoratedBox(decoration: backdrop)),
        body,
      ]),
    );
    return SizedBox(
      key: Key(cellKey),
      width: _cellWidth,
      height: 88,
      child: onTap == null
          ? Semantics(container: true, label: '$label $value', excludeSemantics: true, child: frame)
          : Semantics(
              button: true,
              label: '$label $value',
              excludeSemantics: true,
              onTap: onTap,
              child: Material(
                type: MaterialType.transparency,
                child: InkWell(onTap: onTap, borderRadius: radius, child: frame),
              ),
            ),
    );
  }
}

/// The 本机 column: a strip while nobody is connected in, open while someone is; once the user opens or folds it,
/// it stays as they chose for the rest of this run ([MainState.localColumnOpen]).
class _LocalFold extends StatelessWidget {
  const _LocalFold({required this.state, required this.col, this.monitor});
  final MainState state;
  final DeviceColumn col;
  final ServiceMonitor? monitor;

  @override
  Widget build(BuildContext context) =>
      state.localColumnOpen(
          inbound: monitor?.status?.sessions.isNotEmpty ?? false,
          terms: MainState.localTermRows(monitor?.localTerms).isNotEmpty)
      ? _Column(state: state, col: col, monitor: monitor, onFold: () => state.openLocalColumn(false))
      : _FoldedColumn(
          col: col,
          noLock: state.columnLoad(null, local: monitor)?.noLock == true,
          onOpen: () => state.openLocalColumn(true));
}

const _foldedWidth = 56.0;

/// A folded column: system mark, lamp and name, stacked in a narrow strip. One tap opens it.
class _FoldedColumn extends StatelessWidget {
  const _FoldedColumn({required this.col, required this.onOpen, this.noLock = false});
  final DeviceColumn col;
  final VoidCallback onOpen;

  /// 「不锁屏」 is on there: the card is out of sight, so the strip carries a mark (no-lock spec §7).
  final bool noLock;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall;
    final key = col.id ?? 'local';
    // 本机's strip says 本机, not its name: in 56 wide that is what tells this computer from the rest.
    final name = col.id == null ? '本机' : col.name;
    return SizedBox(
      key: Key('column-$key'),
      width: _foldedWidth,
      child: Semantics(
        button: true,
        label: noLock ? '展开 $name，不锁屏开着' : '展开 $name',
        excludeSemantics: true,
        onTap: onOpen,
        child: Material(
          type: MaterialType.transparency,
          child: InkWell(
            key: Key('column-$key-folded'),
            onTap: onOpen,
            borderRadius: BorderRadius.circular(t.r),
            child: Container(
              decoration: t.panelBox(border: t.line),
              padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 10),
              child: Column(children: [
                OsMark(col.os, key: Key('os-mark-$key')),
                const SizedBox(height: 6),
                StatusLamp(col.lamp),
                const SizedBox(height: 6),
                Text(
                  name,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  textAlign: TextAlign.center,
                  style: small?.copyWith(fontWeight: FontWeight.w600, color: col.offline ? t.muted : t.text),
                ),
                if (noLock) ...[
                  const SizedBox(height: 6),
                  Tooltip(
                    message: '不锁屏开着',
                    child: Icon(Icons.lock_open, key: Key('column-$key-no-lock'), size: 14, color: t.accent),
                  ),
                ],
              ]),
            ),
          ),
        ),
      ),
    );
  }
}

/// The scope's head: its name, then 活动 · 等你 · 空闲, as words.
class _ScopeHead extends StatelessWidget {
  const _ScopeHead({required this.name, required this.counts});
  final String name;
  final ({int active, int waiting, int idle}) counts;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Padding(
      key: const Key('ov-scope-head'),
      padding: const EdgeInsets.fromLTRB(_gap * 2, _gap * 2, _gap * 2, _gap),
      child: Row(crossAxisAlignment: CrossAxisAlignment.baseline, textBaseline: TextBaseline.alphabetic, children: [
        Flexible(
          child: Text(name,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(color: t.text, fontWeight: FontWeight.w600, fontSize: t.textSize + 3)),
        ),
        const SizedBox(width: 16),
        Text('${counts.active} 活动 · ${counts.waiting} 等你 · ${counts.idle} 空闲', style: TextStyle(color: t.muted)),
      ]),
    );
  }
}

class _Column extends StatelessWidget {
  const _Column({required this.state, required this.col, this.monitor, this.onFold, this.scoped = false});
  final MainState state;

  /// In a project or the free zone: only its sessions, no default cards or favourites.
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
    // 终端 first, 桌面 second on every remote device (user, 2026-11-30); they leave 常用 and the session list.
    final defaults = id == null || scoped
        ? null
        : deviceDefaults(id, entries: col.entries, terms: state.hub?.termLists[id], apps: state.probes[id]?.apps);
    final shown = {defaults?.term?.key, defaults?.deskRef?.key};
    final entries = [for (final e in col.entries) if (!identical(e, defaults?.desk)) e];
    final favorites =
        id == null || scoped ? const <AppRef>[] : [for (final f in state.idleFavorites) if (f.device == id && !shown.contains(f.key)) f];
    // 余力 (device-load §7), read where 需要你 reads it.
    final load = state.columnLoad(id, local: monitor, offline: col.offline);
    final loadNow = columnLoadNow(state.hub, monitor, id);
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
    // The column's menu (「组件…」), where the device's components can be asked: 本机 only with a service.
    final components = componentsSourceOf(state, id);
    final menu = components == null ? null : _ColumnMenu(keyName: id ?? 'local', name: col.name, components: components);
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
          // The text terminals rapp-term runs here, first: the ones other devices can open too.
          if (id == null && monitor?.localTerms != null)
            Padding(
              padding: const EdgeInsets.only(bottom: 14),
              child: LocalTerms(
                rows: MainState.localTermRows(monitor!.localTerms),
                onNew: state.newLocalTermBusy ? null : state.newLocalTerm,
                strain: state.strainOf(state.localLoadId ?? '', load?.headroom),
                now: state.now(),
                onFront: (defaultTargetPlatform == TargetPlatform.macOS || defaultTargetPlatform == TargetPlatform.windows)
                    ? state.frontLocalTerm
                    : null,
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
          if (entries.isEmpty && defaults?.term == null && defaults?.desk == null && defaults?.deskRef == null)
            Text('没有打开的 app', style: TextStyle(color: t.muted)),
          for (final (i, e) in entries.indexed) ...[
            if (i > 0) const SizedBox(height: 8),
            SessionBlock(state: state, entry: e, middle: noLock(e.app)),
          ],
          // Who is in on this machine: not tasks, so they follow the sessions and open nothing.
          if (id == null && monitor != null)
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
        ]),
        // rapp's own services this device uses (中心服务, LLM 网关), only on 本机.
        if (id == null)
          LocalServices(
            sync: state.stateSync,
            llm: state.llm,
            llmApi: state.llmApi,
            hostApi: monitor ?? state.hub,
            localId: monitor?.status?.id,
            nameOf: state.deviceName,
          ),
        // The version, and on a remote column 打开应用 at the right: all its apps in one menu.
        if (col.version != null || id != null)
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

/// The ⋯ beside a column's name: its menu, for now 「组件…」 (components spec §8.3), which opens the device's 组件 page.
class _ColumnMenu extends StatelessWidget {
  const _ColumnMenu({required this.keyName, required this.name, required this.components});
  final String keyName;
  final String name;
  final ComponentsSource components;

  Future<void> _open(BuildContext anchor) async {
    final box = anchor.findRenderObject()! as RenderBox;
    final pick = await showRappMenu<String>(
      anchor,
      position: menuAt(anchor, box.localToGlobal(Offset(0, box.size.height))),
      items: [RappMenuItem(value: 'components', label: '组件…', key: Key('column-menu-components-$keyName'))],
    );
    if (pick == 'components' && anchor.mounted) await openComponentsPage(anchor, components);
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
                  itemCount: projects.length,
                  separatorBuilder: (_, _) => const SizedBox(width: _gap),
                  itemBuilder: (_, i) => _ProjectCell(state: state, project: projects[i]),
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
