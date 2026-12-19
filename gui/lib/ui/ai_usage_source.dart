// Where one device's AI 用量 comes from (device-tokens spec §11, §15): this machine's service or, through the hub,
// another device. The card, the detail and the settings page read it and ask it the same way for both.
import 'package:flutter/foundation.dart';

import '../ai_usage_model.dart';
import '../hub_client.dart';
import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../platform_caps.dart';
import '../service_client.dart';
import 'components_page.dart';
import 'main_state.dart';

/// One device's AI usage: the snapshot as last heard, and what can be asked of it. It notifies when either changes.
abstract class AiUsageSource implements Listenable {
  String get deviceName;

  /// The snapshot; null while the component is off, before the first one, from an old device.
  AiUsage? get usage;

  /// The device is offline: [usage] is the last one it sent (no quota is shown from it).
  bool get offline;

  /// Reads the device's files again now; the snapshot after it.
  Future<AiUsage> refresh();
  Future<List<AiTask>> tasks({required int since, int? until});
  Future<AiDaily> daily(int days);

  /// Links ([on]) or unlinks [provider]'s quota; whether it is linked now.
  Future<bool> link(String provider, bool on);

  /// Clears the device's statistics; the snapshot after it.
  Future<AiUsage> clear();
}

/// Another device, through the hub.
class HubAiUsage implements AiUsageSource {
  HubAiUsage(this.hub, this.id, {required this.nameOf, required this.isOffline, Listenable? also})
      : _changes = Listenable.merge([hub, ?also]);
  final HubClient hub;
  final String id;
  final String Function() nameOf;
  final bool Function() isOffline;
  final Listenable _changes;

  @override
  void addListener(VoidCallback l) => _changes.addListener(l);
  @override
  void removeListener(VoidCallback l) => _changes.removeListener(l);

  @override
  String get deviceName => nameOf();
  @override
  AiUsage? get usage {
    final off = hub.components[id]?.any((c) => c['id'] == 'ai_usage' && c['on'] == false) ?? false;
    return off ? null : hub.aiUsage[id];
  }

  @override
  bool get offline => !hub.alive || hub.aiUsageGone.contains(id) || isOffline();
  @override
  Future<AiUsage> refresh() => hub.aiUsageRefresh(id);
  @override
  Future<List<AiTask>> tasks({required int since, int? until}) => hub.aiUsageTasks(id, since: since, until: until);
  @override
  Future<AiDaily> daily(int days) => hub.aiUsageDaily(id, days);
  @override
  Future<bool> link(String provider, bool on) => hub.aiUsageLink(id, provider, on);
  @override
  Future<AiUsage> clear() => hub.aiUsageClear(id);
}

/// This machine, through its service.
class LocalAiUsage implements AiUsageSource {
  LocalAiUsage(this.monitor);
  final ServiceMonitor monitor;

  @override
  void addListener(VoidCallback l) => monitor.addListener(l);
  @override
  void removeListener(VoidCallback l) => monitor.removeListener(l);

  @override
  String get deviceName => switch (monitor.status?.name) { final n? when n.isNotEmpty => n, _ => lookupUiAL10n(currentLanguage.locale).aiUsageSourceThisDevice };
  @override
  AiUsage? get usage => monitor.aiUsage;
  @override
  bool get offline => false;
  @override
  Future<AiUsage> refresh() => monitor.aiUsageRefresh();
  @override
  Future<List<AiTask>> tasks({required int since, int? until}) => monitor.aiUsageTasks(since: since, until: until);
  @override
  Future<AiDaily> daily(int days) => monitor.aiUsageDaily(days);
  @override
  Future<bool> link(String provider, bool on) => monitor.aiUsageLink(provider, on);
  @override
  Future<AiUsage> clear() => monitor.aiUsageClear();
}

/// Device [id]'s AI usage (this machine's when null); null where there is nothing to ask (no service on iOS and
/// Android for 本机, no hub).
AiUsageSource? aiUsageSourceOf(MainState state, String? id) {
  if (id == null) {
    final m = state.monitor;
    return m == null || !caps.hasService ? null : LocalAiUsage(m);
  }
  final hub = state.hub;
  return hub == null
      ? null
      : HubAiUsage(hub, id, nameOf: () => state.deviceName(id), isOffline: () => state.deviceOffline(id), also: state);
}

/// The AI usage of the device a components page is for (the settings page is opened from there).
AiUsageSource? aiUsageSourceFor(ComponentsSource s) => switch (s) {
      HubComponents() => HubAiUsage(s.hub, s.id, nameOf: () => s.deviceName, isOffline: s.isOffline, also: s),
      LocalComponents() => LocalAiUsage(s.monitor),
      _ => null,
    };
