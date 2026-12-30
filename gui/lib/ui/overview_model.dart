// Overview (全景) model: counts, device columns, window word and resource sentences. Pure Dart.
import '../hub_client.dart';
import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/ui_m/ui_m_words.dart';
import '../load_model.dart';
import 'device_os.dart';
import 'lamp.dart';
import 'main_state.dart';
import 'session_model.dart';
import 'terms_entry.dart';
import 'workspace_store.dart';

typedef OverviewCounts = ({int active, int idle, int connecting, int disconnected, int waiting, int online, int devices});

/// Sessions counted by lamp (K1); offline and not-opened rows do not count.
OverviewCounts overviewCounts(List<SessionEntry> entries, {required int online, required int devices}) {
  int n(Lamp l) => entries.where((e) => e.lamp == l).length;
  return (
    active: n(Lamp.active),
    idle: n(Lamp.idle),
    connecting: n(Lamp.connecting),
    disconnected: n(Lamp.disconnected),
    waiting: n(Lamp.waiting),
    online: online,
    devices: devices,
  );
}

/// What the wall shows only, picked on the counts row: 等你 (and 已断开), 在忙, or what streams now (流量).
enum WallFilter { waiting, busy, streaming }

/// [e] stays on the wall under [f].
bool wallKeeps(WallFilter f, SessionEntry e) => switch (f) {
      WallFilter.waiting => e.lamp == Lamp.waiting || e.lamp == Lamp.disconnected,
      WallFilter.busy => e.lamp == Lamp.active,
      WallFilter.streaming => (e.bytesPerSecond ?? 0) > 0,
    };

/// The filter's words: 「只看在忙」, 「现在没有在忙的会话」.
String wallFilterWord(WallFilter f, [UiML10n? words]) {
  final w = words ?? uiMNow;
  return switch (f) {
    WallFilter.waiting => w.ovModelFilterWaiting,
    WallFilter.busy => w.ovModelFilterBusy,
    WallFilter.streaming => w.ovModelFilterStreaming,
  };
}

/// The 设备 block's 在忙: devices with a session at work (lamp 活动) among [entries].
int busyDevices(Iterable<SessionEntry> entries) => {for (final e in entries) if (e.lamp == Lamp.active) e.id}.length;

/// The tightest of [loads] (the lowest 余力), for the 设备 block; null when none says its 余力.
DeviceLoad? tightestLoad(Iterable<DeviceLoad> loads) {
  DeviceLoad? out;
  for (final l in loads) {
    final h = l.headroom;
    if (h != null && (out == null || h < out.headroom!)) out = l;
  }
  return out;
}

class DeviceColumn {
  const DeviceColumn({
    required this.id,
    required this.name,
    required this.lamp,
    required this.word,
    required this.path,
    required this.entries,
    required this.os,
    this.version,
    this.prelogin = false,
    this.relayCut = false,
  });

  /// null = this Mac.
  final String? id;
  final String name;
  final Lamp lamp;
  final String word;

  /// Path word of the first session that has one, or ''.
  final String path;
  final List<SessionEntry> entries;

  /// The device's rApp version, shown under the column; null when unknown.
  final String? version;

  /// What system the device is, marked beside its lamp.
  final DeviceOs os;

  /// True when a Windows system-service host is at the pre-login screen (desktop only).
  final bool prelogin;

  /// The relay keeps it away (spec 2026-12-18-rapp-service-down-banner §3.5): its lamp is the triangle and its word
  /// 「中继连不上」, and it is as unreachable as an offline one.
  final bool relayCut;

  bool get offline => lamp == Lamp.offline || relayCut;
}

/// What the lamp of a device the relay keeps away says (spec 2026-12-18-rapp-service-down-banner §3.5).
String get relayCutWord => uiMNow.ovModelRelayCut;

/// What a device the relay revoked says beside its name (security patrol P4 plan design 3).
String get revokedWord => uiMNow.ovModelRevoked;

/// What the lamp of a device folded on 全景 says: it is left alone, so there is no link to tell of.
String get foldedLampWord => uiMNow.ovModelFolded;

/// This Mac, then [hosts] in order, then devices that only sessions know about (C3).
List<DeviceColumn> deviceColumns({
  required List<HubHost> hosts,
  required Map<String, DeviceProbe> probes,
  required List<SessionEntry> entries,
  required String Function(String id) name,
  String? localVersion,
  DeviceOs localOs = DeviceOs.unknown,
  String? localName,
  /// The devices the user folded on 全景 (SF-261212-11): not connected, so their lamp says only that.
  Set<String> folded = const {},
  /// Devices the relay keeps away (spec 2026-12-18-rapp-service-down-banner §3.5): 「中继连不上」, not 「离线」.
  Set<String> relayCut = const {},
}) {
  String pathOf(List<SessionEntry> es) {
    for (final e in es) {
      final p = pathLabels[e.path];
      if (p != null) return p;
    }
    return '';
  }

  List<SessionEntry> of(String id) => [for (final e in entries) if (e.id == id) e];

  // 本机 goes by the name this computer's service gives it, as other devices list it; 本机 then moves beside the lamp.
  // No service (iOS, Android) or no status yet: just 本机.
  final named = localName?.trim() ?? '';
  final w = uiMNow;
  final cols = <DeviceColumn>[
    DeviceColumn(
        id: null,
        name: named.isEmpty ? w.ovModelThisDevice : named,
        lamp: Lamp.active,
        word: named.isEmpty ? w.ovModelOnline : w.ovModelThisDeviceOnline,
        path: '',
        entries: const [],
        version: localVersion,
        os: localOs),
  ];
  final known = <String>{};
  for (final h in hosts) {
    if (!known.add(h.id)) continue;
    final p = probes[h.id];
    final es = of(h.id);
    cols.add(DeviceColumn(
      id: h.id,
      // The center service's name first (it follows a rename at once), as everywhere else.
      name: name(h.id),
      lamp: folded.contains(h.id)
          ? Lamp.notOpened
          : relayCut.contains(h.id)
              ? Lamp.disconnected
              : p?.lamp ?? Lamp.connecting,
      word: folded.contains(h.id)
          ? foldedLampWord
          : relayCut.contains(h.id)
              ? relayCutWord
              : p?.word ?? w.ovModelConnecting,
      path: pathOf(es),
      entries: es,
      version: p?.apps?.version,
      // A fresh app list first; a downgraded host that no longer says keeps what the hub saved.
      os: parseOs(p?.apps?.os ?? h.os),
      prelogin: p?.apps?.prelogin == true,
      relayCut: !folded.contains(h.id) && relayCut.contains(h.id),
    ));
  }
  for (final e in entries) {
    if (!known.add(e.id)) continue;
    final p = probes[e.id];
    final es = of(e.id);
    cols.add(DeviceColumn(
      id: e.id,
      name: name(e.id),
      lamp: folded.contains(e.id) ? Lamp.notOpened : p?.lamp ?? Lamp.offline,
      word: folded.contains(e.id) ? foldedLampWord : p?.word ?? w.ovModelOffline,
      path: pathOf(es),
      entries: es,
      os: DeviceOs.unknown,
    ));
  }
  return cols;
}

/// A folded device's badge name: two CJK or kana characters when the name has them (「书房 Mac」 → 「书房」); else the
/// initials of its words, camel-case parts and numbers, up to four (「MacBook Pro」 → 「MBP」, 「gpu-box-2」 → 「GB2」);
/// a single word gives its first two letters (「mini」 → 「MI」).
String badgeName(String name) {
  final s = name.trim();
  if (s.isEmpty) return '?';
  final cjk = RegExp(r'[\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff]');
  final wide = [for (final m in cjk.allMatches(s)) m[0]!];
  if (wide.isNotEmpty) return wide.take(2).join();
  // 「Bruce's MacBook」: the possessive is not a word.
  final plain = s.replaceAll(RegExp(r"['’]s\b"), '');
  final parts = [
    for (final m in RegExp(r'[0-9]+|[A-Z]+(?![a-z])|[A-Z]?[a-z]+|[A-Z]').allMatches(plain)) m[0]!,
  ];
  final digits = RegExp(r'^[0-9]+$');
  if (parts.isEmpty) return String.fromCharCodes(s.runes.take(2)).toUpperCase();
  if (parts.length == 1) {
    final w = parts.single;
    return (digits.hasMatch(w) ? w : w.substring(0, w.length < 2 ? w.length : 2)).toUpperCase();
  }
  final out = [for (final p in parts) digits.hasMatch(p) ? p : p[0].toUpperCase()].join();
  return out.length > 4 ? out.substring(0, 4) : out;
}

/// K2: only from two windows on.
String? windowsWord(int n) => n >= 2 ? uiMNow.ovModelWindows(n) : null;

/// The two cards every remote device column starts with (user, 2026-11-30): 终端, then 桌面. [term] is the 终端
/// entry when the device lists terminals; [desk] the open desktop session, else [deskRef] the card that opens it when
/// the device has a desktop.
typedef DeviceDefaults = ({AppRef? term, SessionEntry? desk, AppRef? deskRef});

DeviceDefaults deviceDefaults(String id, {required List<SessionEntry> entries, TermList? terms, AppList? apps}) {
  final desk = entries.where((e) => isDesktopApp(e.app)).firstOrNull;
  final app = apps?.apps.where((a) => a.app == 'desktop:').firstOrNull;
  final caps = apps?.capabilities;
  final noTerminal = caps != null && caps['terminal'] == false;
  return (
    // Before the list comes, there unless the device said it has no terminals; the tap waits for the list.
    term: (terms == null ? !noTerminal : showsTermsEntry(terms))
        ? AppRef(id, termsEntry, termsEntryName)
        : null,
    desk: desk,
    deskRef: desk == null && app != null ? AppRef(id, app.app, app.name) : null,
  );
}

/// [items] in the order the user dragged the devices to on 全景 ([order], keys as [keyOf] gives them, `local` for
/// 本机): those it names by their place there, then the rest in the order they came (a device seen for the first time
/// stands last). An empty [order] leaves them as they are.
List<T> inDeviceOrder<T>(List<T> items, List<String> order, String Function(T) keyOf) {
  if (order.isEmpty) return items;
  final at = {for (final (i, k) in order.indexed) k: i};
  final indexed = [for (final (i, x) in items.indexed) (i, x)];
  indexed.sort((a, b) {
    final pa = at[keyOf(a.$2)], pb = at[keyOf(b.$2)];
    if (pa != null && pb != null) return pa.compareTo(pb);
    if (pa != null) return -1;
    if (pb != null) return 1;
    return a.$1.compareTo(b.$1);
  });
  return [for (final (_, x) in indexed) x];
}

/// [order] after device [key] was dropped on device [target]: it takes [target]'s place, which moves one back (after
/// it when [key] stood before it, else before it). [shown] are the keys on the wall in their order; those [order] does
/// not have yet join it at its end first, so the devices not on the wall now (another project) keep their places.
List<String> movedDeviceOrder(List<String> order, List<String> shown, String key, String target) {
  final all = [...order, for (final k in shown) if (!order.contains(k)) k];
  final from = all.indexOf(key), to = all.indexOf(target);
  if (from < 0 || to < 0 || from == to) return all;
  all.removeAt(from);
  all.insert(to, key);
  return all;
}
