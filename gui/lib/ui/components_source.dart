// Where a device's components come from and how one is switched (components spec 2026-12-01 §8.3): this machine's
// service or, through the hub, another device. Kept apart from the page, so the app's state can switch a component
// without reaching into a page.
import 'package:flutter/foundation.dart';

import '../components_model.dart';
import '../hub_client.dart';
import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../platform_caps.dart';
import '../service_client.dart';
import 'main_state.dart';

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

/// What [LocalComponents.deviceName] says while the service gives no name ([LocalComponents.unnamed]). The page's
/// title goes by that flag, not by this word (i18n spec §1.4 D7): Chinese writes 「本机的组件」 without a space.
String get unnamedHereWord => lookupUiAL10n(currentLanguage.locale).componentsSourceUnnamedHere;

/// This machine, through its service: the list its `watch_components` keeps, and its switches.
class LocalComponents extends _Source {
  LocalComponents(this.monitor) : super(monitor);
  final ServiceMonitor monitor;

  @override
  String get deviceName => switch (monitor.status?.name) { final n? when n.isNotEmpty => n, _ => unnamedHereWord };

  /// The service gives no name (yet): [deviceName] is [unnamedHereWord].
  bool get unnamed => switch (monitor.status?.name) { final n? when n.isNotEmpty => false, _ => true };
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
