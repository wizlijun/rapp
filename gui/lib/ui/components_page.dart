// 组件 (components spec 2026-12-01 §8.3): one page per device, 「<设备名> 的组件」, a row per component with its
// switch, status line and 「设置 ›」; and the 全局设置 page that lists every device. A device column's menu (「组件…」)
// and 「需要你」 open a device's page straight away. Nothing else on screen ever asks to turn a component on (§8.3
// 不打扰).
import 'package:flutter/material.dart';

import '../components_model.dart';
import '../hub_client.dart';
import '../platform_caps.dart';
import '../service_client.dart';
import 'ai_usage_settings.dart' show aiUsageSettingsBuilder;
import 'controls.dart';
import 'host_settings_page.dart' show hostSettingsBuilder;
import 'main_state.dart';
import 'tokens.dart';

/// A device whose rApp predates components: only 系统资源, running as before (§8.2).
const componentsTooOldText = '这台设备的 rApp 版本太旧，只有系统资源';
const componentsOfflineText = '设备离线，开关暂时不能用';

/// Where one device's components come from and where a switch goes: this machine's service or, through the hub,
/// another device. It notifies when the list (or whether the device is online) changes.
abstract class ComponentsSource implements Listenable {
  /// The device's name, for 「<设备名> 的组件」.
  String get deviceName;

  /// The device's id; null while this machine's service has not said it.
  String? get deviceId;

  /// The list as last heard; null before one came (or never will: [old]).
  List<ComponentItem>? get items;

  /// The device is too old for components.
  bool get old;

  /// The device cannot be asked now: its switches are greyed.
  bool get offline;

  /// Asks for the list once; a failure is thrown.
  Future<void> refresh();

  /// `set_component`: a refusal or failure is thrown; a stale [config] comes back with `stale`.
  Future<ComponentSet> set(String component, {bool? on, Map<String, dynamic>? config, int? rev});
}

abstract class _Source implements ComponentsSource {
  _Source(this._changes);
  final Listenable _changes;

  @override
  void addListener(VoidCallback l) => _changes.addListener(l);
  @override
  void removeListener(VoidCallback l) => _changes.removeListener(l);
}

/// Another device, through the hub: the list its watch keeps, and its switches.
class HubComponents extends _Source {
  HubComponents(this.hub, this.id, {required this.nameOf, required this.isOffline, Listenable? also})
      : super(Listenable.merge([hub, ?also]));
  final HubClient hub;
  final String id;

  /// The device's name and whether it is offline, as the screens know them now.
  final String Function() nameOf;
  final bool Function() isOffline;

  @override
  String get deviceName => nameOf();
  @override
  String get deviceId => id;
  @override
  List<ComponentItem>? get items => switch (hub.components[id]) { final l? => ComponentItem.listFrom(l), _ => null };
  @override
  bool get old => hub.componentsOld.contains(id);
  @override
  bool get offline => !hub.alive || isOffline();
  @override
  Future<void> refresh() => hub.askComponents(id);
  @override
  Future<ComponentSet> set(String component, {bool? on, Map<String, dynamic>? config, int? rev}) =>
      hub.setComponent(id, component, on: on, config: config, rev: rev);
}

/// This machine, through its service: the list its `watch_components` keeps, and its switches.
class LocalComponents extends _Source {
  LocalComponents(this.monitor) : super(monitor);
  final ServiceMonitor monitor;

  @override
  String get deviceName => switch (monitor.status?.name) { final n? when n.isNotEmpty => n, _ => '本机' };
  @override
  String? get deviceId => monitor.status?.id;
  @override
  List<ComponentItem>? get items => switch (monitor.components) { final l? => ComponentItem.listFrom(l), _ => null };
  @override
  bool get old => monitor.componentsOld;
  @override
  bool get offline => !monitor.running;
  @override
  Future<void> refresh() async {}
  @override
  Future<ComponentSet> set(String component, {bool? on, Map<String, dynamic>? config, int? rev}) =>
      monitor.setComponent(component, on: on, config: config, rev: rev);
}

/// Device [id]'s components (this machine's when null); null where there is nothing to ask (no service on iOS and
/// Android for 本机, no hub).
ComponentsSource? componentsSourceOf(MainState state, String? id) {
  if (id == null) {
    final m = state.monitor;
    return m == null || !caps.hasService ? null : LocalComponents(m);
  }
  final hub = state.hub;
  return hub == null
      ? null
      : HubComponents(hub, id, nameOf: () => state.deviceName(id), isOffline: () => state.deviceOffline(id), also: state);
}

/// Switches [component] on or off at the `rev` [src] has; when someone saved first, once more at the newest. What
/// comes back is still stale when that happened twice. A refusal or failure is thrown.
Future<ComponentSet> switchComponent(ComponentsSource src, String component, {required bool on}) async {
  final rev = src.items?.where((c) => c.id == component).firstOrNull?.rev;
  final got = await src.set(component, on: on, rev: rev);
  return got.stale ? src.set(component, on: on, rev: got.item.rev) : got;
}

/// A component's own settings page, opened full screen from its 「设置 ›」.
typedef ComponentSettingsBuilder = Widget Function(BuildContext context, ComponentsSource source, ComponentItem item);

/// Each component's settings page, by component id. A component with settings (`config_version` > 0) whose id has
/// no page here shows no 「设置 ›」.
const Map<String, ComponentSettingsBuilder> componentSettingsPages = {
  // AI 用量 (device-tokens spec §6.3).
  'ai_usage': aiUsageSettingsBuilder,
  // Host (Host settings spec §2): opens also while the component is off.
  'host': hostSettingsBuilder,
};

/// The title of a device's page.
String componentsTitle(String deviceName) => deviceName == '本机' ? '本机的组件' : '$deviceName 的组件';

/// A refusal as the row says it.
String componentRefusalWord(Object e) {
  final s = '$e';
  if (s.contains('not supported')) return '这台设备不让从这里改组件';
  if (s.contains('service not running')) return '本机服务没在运行';
  return '没改成：$s';
}

Route<void> componentsRoute(ComponentsSource source, {Map<String, ComponentSettingsBuilder> settings = componentSettingsPages}) =>
    MaterialPageRoute<void>(builder: (_) => ComponentsPage(source: source, settings: settings));

Future<void> openComponentsPage(BuildContext context, ComponentsSource source,
        {Map<String, ComponentSettingsBuilder> settings = componentSettingsPages}) =>
    Navigator.of(context).push(componentsRoute(source, settings: settings));

/// 全局设置 → 组件: every device, each opening its own page.
Future<void> openComponentsDevicesPage(BuildContext context, MainState state) =>
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => ComponentsDevicesPage(state: state)));

class ComponentsPage extends StatefulWidget {
  const ComponentsPage({super.key, required this.source, this.settings = componentSettingsPages});
  final ComponentsSource source;
  final Map<String, ComponentSettingsBuilder> settings;

  @override
  State<ComponentsPage> createState() => _ComponentsPageState();
}

class _ComponentsPageState extends State<ComponentsPage> {
  @override
  void initState() {
    super.initState();
    final s = widget.source;
    // The watch keeps the list; ask once only when none has come yet.
    if (s.items == null && !s.old && !s.offline) s.refresh().catchError((_) {});
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final s = widget.source;
    return ListenableBuilder(
      listenable: s,
      builder: (context, _) {
        final items = s.items;
        final muted = TextStyle(color: t.muted);
        return Scaffold(
          backgroundColor: t.bg,
          appBar: AppBar(
              backgroundColor: t.bg,
              foregroundColor: t.text,
              title: Text(componentsTitle(s.deviceName), style: TextStyle(color: t.text))),
          body: ListView(key: const Key('components-page'), padding: const EdgeInsets.all(16), children: [
            if (s.old)
              Text(componentsTooOldText, key: const Key('components-old'), style: muted)
            else if (items == null)
              Text(s.offline ? '设备离线，读不到组件' : '正在读取…', key: const Key('components-loading'), style: muted)
            else ...[
              if (s.offline)
                Padding(
                  padding: const EdgeInsets.only(bottom: 8),
                  child: Text(componentsOfflineText, key: const Key('components-offline'), style: muted),
                ),
              for (final (i, c) in items.indexed) ...[
                if (i > 0) Divider(color: t.line, height: 1),
                ComponentRow(
                  key: ValueKey('component-row-${c.id}'),
                  item: c,
                  enabled: !s.offline,
                  onSet: (on) => s.set(c.id, on: on),
                  onSettings: switch (widget.settings[c.id]) {
                    final b? when c.hasSettings => () => Navigator.of(context)
                        .push(MaterialPageRoute<void>(builder: (ctx) => b(ctx, s, c))),
                    _ => null,
                  },
                ),
              ],
            ],
          ]),
        );
      },
    );
  }
}

/// One component: name and what it does, its status (and why, when it has trouble), the switch; 「重试」 when it
/// stopped with an error, 「设置 ›」 when it has settings.
class ComponentRow extends StatefulWidget {
  const ComponentRow({super.key, required this.item, required this.enabled, required this.onSet, this.onSettings});
  final ComponentItem item;

  /// The device can be asked (online).
  final bool enabled;
  final Future<ComponentSet> Function(bool on) onSet;
  final VoidCallback? onSettings;

  @override
  State<ComponentRow> createState() => _ComponentRowState();
}

class _ComponentRowState extends State<ComponentRow> {
  /// What was just asked, until the reply: the switch shows it and takes no taps.
  bool? _want;

  /// A refusal, or the word that another device changed it first.
  String? _note;

  Future<void> _set(bool on) async {
    setState(() {
      _want = on;
      _note = null;
    });
    String? note;
    try {
      final r = await widget.onSet(on);
      if (r.stale) note = '别的设备刚改过，已换成最新的';
    } catch (e) {
      note = componentRefusalWord(e);
    }
    if (!mounted) return;
    setState(() {
      _want = null;
      _note = note;
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final c = widget.item;
    final small = Theme.of(context).textTheme.bodySmall;
    final want = _want;
    final trouble = c.status == 'degraded' || c.status == 'error';
    final status = want == true
        ? '正在开启…'
        : want == false
            ? '正在关闭…'
            : (trouble && c.reason != null ? '${componentStatusWord(c)} · ${c.reason}' : componentStatusWord(c));
    final canSwitch = widget.enabled && !c.unsupported && want == null;
    final retry = widget.enabled && want == null && c.status == 'error' && !c.unsupported;
    final settings = widget.onSettings;
    return Padding(
      key: Key('component-${c.id}'),
      padding: const EdgeInsets.symmetric(vertical: 10),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(c.name, style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
              if (c.desc.isNotEmpty) Text(c.desc, style: small?.copyWith(color: t.muted)),
              const SizedBox(height: 2),
              Text(status,
                  key: Key('component-status-${c.id}'),
                  style: small?.copyWith(color: want == null && c.status == 'error' ? t.accent : t.muted)),
            ]),
          ),
          const SizedBox(width: 8),
          Semantics(
            label: c.name,
            child: Switch(
              key: Key('component-switch-${c.id}'),
              value: want ?? c.on,
              onChanged: canSwitch ? _set : null,
            ),
          ),
        ]),
        if (retry || settings != null)
          Padding(
            padding: const EdgeInsets.only(top: 6),
            child: Wrap(spacing: 8, runSpacing: 6, alignment: WrapAlignment.end, children: [
              if (retry)
                RappButton.secondary(key: Key('component-retry-${c.id}'), label: '重试', onPressed: () => _set(true)),
              if (settings != null)
                RappButton.quiet(key: Key('component-settings-${c.id}'), label: '设置 ›', onPressed: settings),
            ]),
          ),
        if (_note != null)
          Padding(
            padding: const EdgeInsets.only(top: 4),
            child: Text(_note!, key: Key('component-note-${c.id}'), style: small?.copyWith(color: t.accent)),
          ),
      ]),
    );
  }
}

/// What a device's line on the 全局设置 page says beside its name.
String componentsSummary(ComponentsSource s) {
  if (s.old) return '版本太旧';
  final items = s.items;
  if (s.offline) return '离线';
  if (items == null) return '';
  final on = items.where((c) => c.on).length;
  return on == 0 ? '都关着' : '$on 个开着';
}

/// 全局设置 → 组件: 本机 first (where it has a service), then every added device; a tap opens its page.
class ComponentsDevicesPage extends StatelessWidget {
  const ComponentsDevicesPage({super.key, required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: Listenable.merge([state, ?state.hub, ?state.monitor]),
      builder: (context, _) {
        final rows = <(String, String, ComponentsSource)>[
          if (componentsSourceOf(state, null) case final s?) ('local', '本机', s),
          for (final h in state.hub?.hosts ?? const <HubHost>[])
            if (componentsSourceOf(state, h.id) case final s?) (h.id, state.deviceName(h.id), s),
        ];
        return Scaffold(
          backgroundColor: t.bg,
          appBar: AppBar(backgroundColor: t.bg, foregroundColor: t.text, title: Text('组件', style: TextStyle(color: t.text))),
          body: ListView(padding: const EdgeInsets.all(16), children: [
            if (rows.isEmpty) Text('还没有设备', style: TextStyle(color: t.muted)),
            for (final (key, name, s) in rows)
              InkWell(
                key: Key('components-device-$key'),
                borderRadius: BorderRadius.circular(t.r),
                onTap: () => openComponentsPage(context, s),
                child: ConstrainedBox(
                  constraints: BoxConstraints(minHeight: controlHeightOf(context)),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 6),
                    child: Row(children: [
                      Expanded(child: Text(name, style: TextStyle(color: t.text))),
                      Text(componentsSummary(s), style: TextStyle(color: t.muted)),
                      Icon(Icons.chevron_right, color: t.muted, size: 18),
                    ]),
                  ),
                ),
              ),
            const SizedBox(height: 16),
            Text('组件在各台设备上跑，每台单独开关。', style: TextStyle(color: t.muted)),
          ]),
        );
      },
    );
  }
}
