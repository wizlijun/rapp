// A device's load as its service says (device-load spec §5-§7): the snapshot, its warnings and the last hour.
// The rules live in the service; this only reads what it concluded (spec §6), it never recomputes a level.
import 'l10n/root/root_now.dart';
import 'l10n/service/service_args.dart';
import 'l10n/service/service_words.dart';

/// Asks a device for its load once; [top] asks for the process list too.
typedef LoadNow = Future<Map<String, dynamic>> Function({bool top});

/// A warning's level; [normal] when a device has none.
enum LoadLevel { normal, warn, danger }

/// The level a warning or a disk row says (`warn`, `danger`); anything else is [LoadLevel.normal].
LoadLevel loadLevelOf(Object? v) => switch (v) {
      'warn' => LoadLevel.warn,
      'danger' => LoadLevel.danger,
      _ => LoadLevel.normal,
    };

int? _int(Object? v) => v is num ? v.toInt() : null;
double? _num(Object? v) => v is num ? v.toDouble() : null;

class LoadWarning {
  const LoadWarning(this.item, this.level, this._text, {this.etaMin, this.textCode, this.textArgs});

  /// `cpu`, `gpu`, `mem`, `heat`, `battery`, `disk:<mount>` or `inode:<mount>`.
  final String item;
  final LoadLevel level;

  /// What the device says, in the app's language when it came with its code.
  String get text => serviceWordNow(textCode, argsOf(textArgs)) ?? _text;
  final String _text;

  /// [text]'s `text_code` and `text_args` (i18n spec §2.3); null from an older service.
  final String? textCode;
  final Object? textArgs;
  final int? etaMin;

  static LoadWarning? fromJson(Object? v) {
    if (v is! Map || v['item'] is! String) return null;
    return LoadWarning(v['item'] as String, loadLevelOf(v['level']), '${v['text'] ?? ''}',
        etaMin: _int(v['eta_min']), textCode: v['text_code'] is String ? v['text_code'] as String : null, textArgs: v['text_args']);
  }
}

/// One sample of the hour's history: CPU / GPU busy %, the memory and the tightest disk's free share (0-1), and the
/// heat level (0 normal .. 3 critical). An item that could not be read is null.
class LoadPoint {
  const LoadPoint(this.at, {this.cpu, this.gpu, this.mem, this.disk, this.heat});
  final int at;
  final double? cpu, gpu, mem, disk;
  final int? heat;

  static LoadPoint? fromJson(Object? v) {
    if (v is! Map) return null;
    final at = _int(v['at']);
    if (at == null) return null;
    return LoadPoint(at, cpu: _num(v['cpu']), gpu: _num(v['gpu']), mem: _num(v['mem']), disk: _num(v['disk']), heat: _int(v['heat']));
  }
}

/// The points kept: one hour at one per 5 s, as the service keeps.
const loadKeep = 720;

class DeviceLoad {
  const DeviceLoad({
    required this.at,
    this.headroom,
    this.tightest,
    required this.term,
    this.noLock,
    this.noLockHeld = false,
    this.items = const {},
    this.disks = const [],
    this.warnings = const [],
    this.history = const [],
    this.canTop = false,
  });

  /// Unix seconds of the sample.
  final int at;

  /// 0-100; null when no item could be read, [tightest] too.
  final int? headroom;
  final String? tightest;

  /// The device can open text terminals now.
  final bool term;

  /// 「不锁屏」 is on; null when the device does not carry the key (it cannot do it).
  final bool? noLock;

  /// The stay-awake hold is in place now.
  final bool noLockHeld;

  /// `cpu`, `gpu`, `mem`, `heat`, `battery`, as the service sent them; an item it could not read is absent.
  final Map<String, dynamic> items;

  /// `{mount, total, avail, level, inode_free_pct?, eta_min?, paths}`, or `{mount, unreadable: true, paths}`.
  final List<Map<String, dynamic>> disks;
  final List<LoadWarning> warnings;

  /// Oldest first, at most [loadKeep].
  final List<LoadPoint> history;

  /// The device can list its busiest processes (「看占用最多的进程」): a line of its carried a `top` key. No service
  /// does yet (no sampler has a process list), so the action is offered nowhere until one says so.
  final bool canTop;

  /// The highest warning level; [LoadLevel.normal] when there is none.
  LoadLevel get level =>
      warnings.fold(LoadLevel.normal, (a, w) => w.level.index > a.index ? w.level : a);

  /// The highest level of the warnings on [item] (`disk` covers every `disk:` and `inode:` one).
  LoadLevel levelOf(String item) => warnings
      .where((w) => item == 'disk' ? w.item.startsWith('disk:') || w.item.startsWith('inode:') : w.item == item)
      .fold(LoadLevel.normal, (a, w) => w.level.index > a.index ? w.level : a);

  /// A watch's first line (with `history`), a later line (its `point` is the history), or a one-shot reply.
  static DeviceLoad fromJson(Map m) {
    final h = m['history'];
    final history = h is List ? [for (final p in h) ?LoadPoint.fromJson(p)] : [?LoadPoint.fromJson(m['point'])];
    return _fromJson(m, history, false);
  }

  static DeviceLoad _fromJson(Map m, List<LoadPoint> history, bool canTop) {
    final items = m['items'];
    final headroom = _int(m['headroom']);
    return DeviceLoad(
      at: _int(m['at']) ?? 0,
      headroom: headroom,
      tightest: headroom != null && m['tightest'] is String ? m['tightest'] as String : null,
      term: m['term'] == true,
      noLock: m['no_lock'] is bool ? m['no_lock'] as bool : null,
      noLockHeld: m['no_lock_held'] == true,
      items: items is Map ? Map<String, dynamic>.from(items) : const {},
      disks: [
        for (final d in (m['disks'] is List ? m['disks'] as List : const []))
          if (d is Map && d['mount'] is String) Map<String, dynamic>.from(d),
      ],
      warnings: [
        for (final w in (m['warnings'] is List ? m['warnings'] as List : const [])) ?LoadWarning.fromJson(w),
      ],
      history: history.length > loadKeep ? history.sublist(history.length - loadKeep) : history,
      canTop: canTop || (m['top'] != null && m['top'] != false),
    );
  }

  /// The watch's next line: its snapshot replaces this one, its `point` joins the history; [canTop] stays.
  DeviceLoad next(Map line) {
    final p = LoadPoint.fromJson(line['point']);
    return _fromJson(line, [...history, ?p], canTop);
  }
}

String _pct(double f) => '${(f * 100).clamp(0, 100).round()}%';

/// The share of [avail] in [total], when both are numbers and [total] is not 0.
double? loadShare(Object? avail, Object? total) {
  final a = _num(avail), t = _num(total);
  return a == null || t == null || t <= 0 ? null : a / t;
}

/// The tightest readable disk's free share.
double? tightestDiskFree(DeviceLoad l) {
  double? out;
  for (final d in l.disks) {
    if (d['unreadable'] == true) continue;
    final f = loadShare(d['avail'], d['total']);
    if (f != null && (out == null || f < out)) out = f;
  }
  return out;
}

/// 「正常」「偏热」「严重」「危急」 for a `heat.level`.
String? heatWord(Object? level) => switch (level) {
      'normal' => rootNow.loadHeatNormal,
      'hot' => rootNow.loadHeatHot,
      'serious' => rootNow.loadHeatSerious,
      'critical' => rootNow.loadHeatCritical,
      _ => null,
    };

/// The tightest item and its value: 「磁盘 剩 6%」「CPU 42%」「内存 剩 25%」「热度 偏热」; 「—」 when none.
String tightestWord(DeviceLoad l) {
  final items = l.items;
  Map? item(String k) => items[k] is Map ? items[k] as Map : null;
  final w = rootNow;
  final (String label, String? value) = switch (l.tightest) {
    'cpu' => ('CPU', _num(item('cpu')?['pct']).let((p) => '${p.round()}%')),
    'gpu' => ('GPU', _num(item('gpu')?['pct']).let((p) => '${p.round()}%')),
    'mem' => (w.loadMemory, loadShare(item('mem')?['avail'], item('mem')?['total']).let((f) => w.loadFree(_pct(f)))),
    'disk' => (w.loadDisk, tightestDiskFree(l).let((f) => w.loadFree(_pct(f)))),
    'heat' => (w.loadHeat, heatWord(item('heat')?['level'])),
    'battery' => (
        w.loadBattery,
        item('battery')?['plugged'] == true ? w.loadPluggedIn : _num(item('battery')?['pct']).let((p) => '${p.round()}%'),
      ),
    _ => ('—', null),
  };
  return value == null ? label : '$label $value';
}

extension _Let<T extends Object> on T? {
  R? let<R>(R Function(T) f) {
    final v = this;
    return v == null ? null : f(v);
  }
}
