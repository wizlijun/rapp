// 组件 (components spec 2026-12-01 §8.3): one page per device, 「<设备名> 的组件」, a row per component with its
// switch, status line and 「设置 ›」; and the 全局设置 page that lists every device. A device column's menu (「组件…」)
// and 「需要你」 open a device's page straight away. Nothing else on screen ever asks to turn a component on (§8.3
// 不打扰).
import 'package:flutter/material.dart';

import '../components_model.dart';
import '../hub_client.dart';
import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../l10n/words.dart';
import 'command_fold.dart';
import 'ai_usage_settings.dart' show aiUsageSettingsBuilder;
import 'components_source.dart';
import 'controls.dart';
import 'docs_settings.dart' show docsSettingsBuilder;
import 'host_settings_page.dart' show hostSettingsBuilder;
import 'main_state.dart';
import 'tokens.dart';

export 'components_source.dart';

/// Words made outside a widget, in the app's language.
UiAL10n get _words => lookupUiAL10n(currentLanguage.locale);

/// A device whose rApp predates components: only 系统资源, running as before (§8.2).
String get componentsTooOldText => _words.componentsTooOld;
String get componentsOfflineText => _words.componentsOffline;

/// A component's own settings page, opened full screen from its 「设置 ›」.
typedef ComponentSettingsBuilder = Widget Function(BuildContext context, ComponentsSource source, ComponentItem item);

/// Each component's settings page, by component id. A component with settings (`config_version` > 0) whose id has
/// no page here shows no 「设置 ›」.
const Map<String, ComponentSettingsBuilder> componentSettingsPages = {
  // AI 用量 (device-tokens spec §6.3).
  'ai_usage': aiUsageSettingsBuilder,
  // Host (Host settings spec §2): opens also while the component is off.
  'host': hostSettingsBuilder,
  // 实时文档 (live documents step 2 spec §4.1).
  'docs': docsSettingsBuilder,
};

/// The title of a device's page: 「本机的组件」 for this machine while its service gives no name ([unnamed]; Chinese puts
/// no space after 本机), else 「<名> 的组件」. A caller that has only the name leaves [unnamed] out: then a name that is
/// [unnamedHereWord] counts as unnamed.
String componentsTitle(String deviceName, {bool? unnamed, UiAL10n? words}) {
  final w = words ?? _words;
  return (unnamed ?? deviceName == unnamedHereWord) ? w.componentsTitleHere : w.componentsTitle(deviceName);
}

/// A refusal as the row says it.
String componentRefusalWord(Object e, [UiAL10n? words]) {
  final w = words ?? _words;
  final s = '$e';
  // The service's own English reasons.
  if (s.contains('not supported')) return w.componentsRefusalNotSupported;
  if (s.contains('service not running')) return w.componentsRefusalNoService;
  return w.componentsRefusalOther(s);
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
    final w = context.uiAWords;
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
              title: Text(componentsTitle(s.deviceName, unnamed: s is LocalComponents && s.unnamed, words: w),
                  style: TextStyle(color: t.text))),
          body: ListView(key: const Key('components-page'), padding: const EdgeInsets.all(16), children: [
            if (s.old)
              Text(componentsTooOldText, key: const Key('components-old'), style: muted)
            else if (items == null)
              Text(s.offline ? w.componentsLoadingOffline : w.componentsLoading, key: const Key('components-loading'), style: muted)
            else ...[
              if (s.offline)
                Padding(
                  padding: const EdgeInsets.only(bottom: 8),
                  child: Text(componentsOfflineText, key: const Key('components-offline'), style: muted),
                ),
              for (final (i, c) in items.indexed) ...[
                if (i > 0) Divider(color: t.line, height: t.stroke),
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
    final w = context.uiAWords;
    setState(() {
      _want = on;
      _note = null;
    });
    String? note;
    try {
      final r = await widget.onSet(on);
      if (r.stale) note = w.componentsStale;
    } catch (e) {
      note = componentRefusalWord(e, w);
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
    final w = context.uiAWords;
    final small = Theme.of(context).textTheme.bodySmall;
    final want = _want;
    final trouble = c.status == 'degraded' || c.status == 'error';
    final status = want == true
        ? w.componentsTurningOn
        : want == false
            ? w.componentsTurningOff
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
              if (want == null && trouble && c.fix != null)
                CommandFold(key: Key('component-fix-${c.id}'), label: w.componentsHowToFix, command: c.fix!, fontSize: small?.fontSize),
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
                RappButton.secondary(key: Key('component-retry-${c.id}'), label: w.componentsRetry, onPressed: () => _set(true)),
              if (settings != null)
                RappButton.quiet(key: Key('component-settings-${c.id}'), label: w.componentsSettings, onPressed: settings),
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
String componentsSummary(ComponentsSource s, [UiAL10n? words]) {
  final w = words ?? _words;
  if (s.old) return w.componentsSummaryOld;
  final items = s.items;
  if (s.offline) return w.componentsSummaryOffline;
  if (items == null) return '';
  final on = items.where((c) => c.on).length;
  return on == 0 ? w.componentsSummaryAllOff : w.componentsSummaryOn(on);
}

/// 全局设置 → 组件: 本机 first (where it has a service), then every added device; a tap opens its page.
class ComponentsDevicesPage extends StatelessWidget {
  const ComponentsDevicesPage({super.key, required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.uiAWords;
    return ListenableBuilder(
      listenable: Listenable.merge([state, ?state.hub, ?state.monitor]),
      builder: (context, _) {
        final rows = <(String, String, ComponentsSource)>[
          if (componentsSourceOf(state, null) case final s?) ('local', w.componentsDevicesHere, s),
          for (final h in state.hub?.hosts ?? const <HubHost>[])
            if (componentsSourceOf(state, h.id) case final s?) (h.id, state.deviceName(h.id), s),
        ];
        return Scaffold(
          backgroundColor: t.bg,
          appBar: AppBar(backgroundColor: t.bg, foregroundColor: t.text, title: Text(w.componentsDevicesTitle, style: TextStyle(color: t.text))),
          body: ListView(padding: const EdgeInsets.all(16), children: [
            if (rows.isEmpty) Text(w.componentsNoDevices, style: TextStyle(color: t.muted)),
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
                      Text(componentsSummary(s, w), style: TextStyle(color: t.muted)),
                      Icon(Icons.chevron_right, color: t.muted, size: 18),
                    ]),
                  ),
                ),
              ),
            const SizedBox(height: 16),
            Text(w.componentsDevicesFooter, style: TextStyle(color: t.muted)),
          ]),
        );
      },
    );
  }
}
