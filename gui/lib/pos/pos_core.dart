// 汇报位置的纯函数（spec 2026-12-14-rapp-pos-report-design §7.1、§8）：一条记录怎么拼、怎么算挪了地方。
// 地名拼法和 note.md 的 pos-log `format_address` 同规则。
import 'dart:math' as math;

/// 成功取到后，这么久内点卡片不再取。
const posEvery = Duration(minutes: 30);

/// 取失败后，这么久内点卡片不再试。
const posRetry = Duration(minutes: 5);

/// 没有地名可比时，挪了这么远才算变了。
const posMoveMeters = 200.0;

/// 本机队列最多攒这么多条，满了丢最早的。
const posQueueMax = 500;

/// 反查出的地名，四段，缺的段是空串（键同 pos-log）。
class PosPlace {
  const PosPlace({required this.country, required this.province, required this.city, required this.poi});

  final String country, province, city, poi;

  factory PosPlace.fromJson(Map j) {
    String s(String k) => j[k] is String ? (j[k] as String).trim() : '';
    return PosPlace(country: s('country'), province: s('province'), city: s('city'), poi: s('poi'));
  }

  Map<String, Object?> toJson() => {'country': country, 'province': province, 'city': city, 'poi': poi};
}

/// 原生取到的一次位置。
class PosFix {
  const PosFix({required this.lat, required this.lon, required this.acc, this.place});

  final double lat, lon;

  /// 水平精度，米。
  final int acc;

  /// 反查不出地名时为 null。
  final PosPlace? place;
}

/// `国家-省-市 POI`，空段省略；四段全空是 ''。
String formatAddr(PosPlace p) {
  final geo = [p.country, p.province, p.city].where((s) => s.isNotEmpty).join('-');
  if (geo.isEmpty) return p.poi;
  if (p.poi.isEmpty) return geo;
  return '$geo ${p.poi}';
}

/// 两点间的球面距离（haversine，地球半径 6371 km），米。
double distanceMeters(double lat1, double lon1, double lat2, double lon2) {
  const r = 6371000.0;
  double rad(double d) => d * math.pi / 180;
  final dLat = rad(lat2 - lat1), dLon = rad(lon2 - lon1);
  final a = math.pow(math.sin(dLat / 2), 2) + math.cos(rad(lat1)) * math.cos(rad(lat2)) * math.pow(math.sin(dLon / 2), 2);
  return 2 * r * math.asin(math.min(1.0, math.sqrt(a)));
}

/// 和上一次交出（或排队待交）的那条比，算不算挪了地方（spec §8）。
bool posChanged(Map<String, Object?>? last, Map<String, Object?> now) {
  if (last == null) return true;
  String? addr(Map<String, Object?> r) => r['addr'] is String && (r['addr'] as String).isNotEmpty ? r['addr'] as String : null;
  final a = addr(last), b = addr(now);
  if (a != null && b != null) return a != b;
  final lat1 = last['lat'], lon1 = last['lon'], lat2 = now['lat'], lon2 = now['lon'];
  if (lat1 is! num || lon1 is! num || lat2 is! num || lon2 is! num) return true;
  return distanceMeters(lat1.toDouble(), lon1.toDouble(), lat2.toDouble(), lon2.toDouble()) >= posMoveMeters;
}

double _round5(double v) => (v * 100000).round() / 100000;

/// 本机时间带时区、精确到秒：`2026-12-14T09:30:12+08:00`。
String posTs(DateTime t) {
  final l = t.toLocal();
  String p(int v, [int w = 2]) => v.toString().padLeft(w, '0');
  final off = l.timeZoneOffset;
  final sign = off.isNegative ? '-' : '+';
  final m = off.inMinutes.abs();
  return '${p(l.year, 4)}-${p(l.month)}-${p(l.day)}T${p(l.hour)}:${p(l.minute)}:${p(l.second)}$sign${p(m ~/ 60)}:${p(m % 60)}';
}

/// 交给中心服务的一条（spec §7.1）。没有地名，或四段全空，就不带 `place`、`addr`。
Map<String, Object?> posRecord({required PosFix fix, required String device, required DateTime now, required String os}) {
  final at = now.millisecondsSinceEpoch;
  final place = fix.place;
  final addr = place == null ? '' : formatAddr(place);
  return {
    'id': '$device-$at',
    'ts': posTs(now),
    'at': at,
    'device': device,
    'os': os,
    if (addr.isNotEmpty) 'place': place!.toJson(),
    if (addr.isNotEmpty) 'addr': addr,
    'lat': _round5(fix.lat),
    'lon': _round5(fix.lon),
    'acc': fix.acc,
  };
}

/// 取不到的原因：没给权限、定位服务关着、超时、其他。
enum PosFail { denied, off, timeout, error }

/// 原生回的 `code`；不认识的都算 [PosFail.error]。
PosFail parsePosFail(Object? code) => switch (code) {
      'denied' => PosFail.denied,
      'off' => PosFail.off,
      'timeout' => PosFail.timeout,
      _ => PosFail.error,
    };
