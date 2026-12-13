// Overview (全景) model: counts, device columns, window word and resource sentences. Pure Dart.
import '../ai_usage_model.dart';
import '../hub_client.dart';
import '../load_model.dart';
import 'device_os.dart';
import 'lamp.dart';
import 'main_state.dart';
import 'resources_state.dart';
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
String wallFilterWord(WallFilter f) => switch (f) {
      WallFilter.waiting => '等你和已断开',
      WallFilter.busy => '在忙',
      WallFilter.streaming => '在传画面',
    };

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

/// The 今日算力 block over several devices' AI 用量: busy time as the value (「6.2h」), tasks and cost under it
/// (「7 个任务 · ≈$41.3」), in the first device's currency. 「统计中…」 while any is still backfilling; 「—」 with none.
({String value, String sub}) computeToday(List<AiUsage> all) {
  if (all.isEmpty) return (value: '—', sub: '');
  if (all.any((u) => u.backfilling)) return (value: '—', sub: '统计中…');
  var tasks = 0, busy = 0;
  double? real, equiv;
  var unpriced = false;
  for (final u in all) {
    final d = u.today ?? const AiPeriod();
    tasks += d.tasks;
    busy += d.busyMin;
    if (d.cost.real != null) real = (real ?? 0) + d.cost.real!;
    if (d.cost.equiv != null) equiv = (equiv ?? 0) + d.cost.equiv!;
    unpriced = unpriced || d.cost.unpriced;
  }
  final first = all.first;
  final cost = aiCostWord(AiCost(real: real, equiv: equiv, unpriced: unpriced),
      currency: first.currency, perUsd: first.perUsd);
  return (value: aiHours(busy), sub: ['$tasks 个任务', ?cost].join(' · '));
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

  bool get offline => lamp == Lamp.offline;
}

/// What the lamp of a device folded on 全景 says: it is left alone, so there is no link to tell of.
const foldedLampWord = '没连接';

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
  final cols = <DeviceColumn>[
    DeviceColumn(
        id: null,
        name: named.isEmpty ? '本机' : named,
        lamp: Lamp.active,
        word: named.isEmpty ? '在线' : '本机 · 在线',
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
      lamp: folded.contains(h.id) ? Lamp.notOpened : p?.lamp ?? Lamp.connecting,
      word: folded.contains(h.id) ? foldedLampWord : p?.word ?? '连接中',
      path: pathOf(es),
      entries: es,
      version: p?.apps?.version,
      // A fresh app list first; a downgraded host that no longer says keeps what the hub saved.
      os: parseOs(p?.apps?.os ?? h.os),
      prelogin: p?.apps?.prelogin == true,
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
      word: folded.contains(e.id) ? foldedLampWord : p?.word ?? '离线',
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
String? windowsWord(int n) => n >= 2 ? '$n 个窗口' : null;

/// Count only; never titles or contents (C8).
String clipSummary(List<ClipEntry> clips) {
  if (clips.isEmpty) return '还没有剪贴板条目';
  final pinned = clips.where((c) => c.pinned).length;
  return pinned == 0 ? '剪贴板 ${clips.length} 条' : '剪贴板 ${clips.length} 条，固定 $pinned 条';
}

String transferSummary(List<TransferRow> running) {
  if (running.isEmpty) return '没有进行中的传输';
  if (running.length > 1) return '${running.length} 个传输';
  final t = running.single;
  final pct = t.total > 0 ? t.done * 100 ~/ t.total : 0;
  return '${t.down ? '下载' : '上传'} ${t.name} $pct%';
}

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
