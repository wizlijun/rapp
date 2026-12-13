// 汇报位置的纯函数：地名拼法（同 pos-log 的用例）、距离、变化判定、一条记录的样子（spec §7.1、§8）。
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/pos/pos_core.dart';

void main() {
  group('formatAddr', () {
    test('same cases as pos-log', () {
      expect(formatAddr(const PosPlace(country: '中国', province: '湖北', city: '武汉', poi: '光谷软件园')), '中国-湖北-武汉 光谷软件园');
      expect(formatAddr(const PosPlace(country: '中国', province: '', city: '武汉', poi: '光谷软件园')), '中国-武汉 光谷软件园');
      expect(formatAddr(const PosPlace(country: '中国', province: '湖北', city: '武汉', poi: '')), '中国-湖北-武汉');
      expect(formatAddr(const PosPlace(country: '', province: '', city: '', poi: '光谷软件园')), '光谷软件园');
      expect(formatAddr(const PosPlace(country: '', province: '', city: '', poi: '')), '');
    });

    test('place json round trip; missing keys are empty', () {
      const p = PosPlace(country: '中国', province: '湖北省', city: '武汉市', poi: '光谷软件园');
      expect(p.toJson(), {'country': '中国', 'province': '湖北省', 'city': '武汉市', 'poi': '光谷软件园'});
      expect(PosPlace.fromJson(p.toJson()).toJson(), p.toJson());
      expect(PosPlace.fromJson({'city': '武汉市', 'poi': 3}).toJson(), {'country': '', 'province': '', 'city': '武汉市', 'poi': ''});
    });
  });

  group('distanceMeters', () {
    test('same point is 0', () {
      expect(distanceMeters(30.5, 114.4, 30.5, 114.4), 0);
    });
    test('0.0018 degrees of latitude is about 200 m', () {
      expect(distanceMeters(30.5, 114.4, 30.5018, 114.4), closeTo(200, 2));
    });
  });

  group('posChanged', () {
    Map<String, Object?> at(double lat, double lon, [String? addr]) => {'lat': lat, 'lon': lon, 'addr': ?addr};
    // 1 m of latitude in degrees.
    const m = 0.0018 / 200.15;

    test('nothing before: changed', () {
      expect(posChanged(null, at(30.5, 114.4)), isTrue);
    });
    test('both have addr: compare addr only', () {
      expect(posChanged(at(30.5, 114.4, '中国-湖北-武汉 光谷'), at(30.6, 114.4, '中国-湖北-武汉 光谷')), isFalse);
      expect(posChanged(at(30.5, 114.4, '中国-湖北-武汉 光谷'), at(30.5, 114.4, '中国-湖北-武汉 光谷软件园')), isTrue);
    });
    test('one has no addr: 200 m or more', () {
      expect(posChanged(at(30.5, 114.4, '中国'), at(30.5 + 199 * m, 114.4)), isFalse);
      expect(posChanged(at(30.5, 114.4), at(30.5 + 201 * m, 114.4, '中国')), isTrue);
      expect(posChanged(at(30.5, 114.4), at(30.5 + 199 * m, 114.4)), isFalse);
    });
    test('bad last (no coordinates): changed', () {
      expect(posChanged({'x': 1}, at(30.5, 114.4)), isTrue);
    });
  });

  group('posRecord', () {
    final now = DateTime(2026, 12, 14, 9, 30, 12, 345);

    test('whole record with a place', () {
      final r = posRecord(
        fix: const PosFix(lat: 30.5076213, lon: 114.4195627, acc: 65, place: PosPlace(country: '中国', province: '湖北省', city: '武汉市', poi: '光谷软件园')),
        device: '537063009',
        now: now,
        os: 'ios',
      );
      expect(r['id'], '537063009-${now.millisecondsSinceEpoch}');
      expect(r['at'], now.millisecondsSinceEpoch);
      expect(r['device'], '537063009');
      expect(r['os'], 'ios');
      expect(r['lat'], 30.50762);
      expect(r['lon'], 114.41956);
      expect(r['acc'], 65);
      expect(r['addr'], '中国-湖北省-武汉市 光谷软件园');
      expect(r['place'], {'country': '中国', 'province': '湖北省', 'city': '武汉市', 'poi': '光谷软件园'});
      expect(r['ts'], matches(RegExp(r'^2026-12-14T09:30:12[+-]\d{2}:\d{2}$')));
    });

    test('ts carries the local offset', () {
      final off = now.timeZoneOffset;
      final sign = off.isNegative ? '-' : '+';
      final h = off.inHours.abs().toString().padLeft(2, '0');
      final mm = (off.inMinutes.abs() % 60).toString().padLeft(2, '0');
      expect(posTs(now), '2026-12-14T09:30:12$sign$h:$mm');
    });

    test('no place, or an empty one: neither place nor addr', () {
      for (final place in [null, const PosPlace(country: '', province: '', city: '', poi: '')]) {
        final r = posRecord(fix: PosFix(lat: 30.5, lon: 114.4, acc: 10, place: place), device: '537063009', now: now, os: 'android');
        expect(r.containsKey('place'), isFalse);
        expect(r.containsKey('addr'), isFalse);
      }
    });
  });

  test('parsePosFail', () {
    expect(parsePosFail('denied'), PosFail.denied);
    expect(parsePosFail('off'), PosFail.off);
    expect(parsePosFail('timeout'), PosFail.timeout);
    expect(parsePosFail('error'), PosFail.error);
    expect(parsePosFail('zzz'), PosFail.error);
    expect(parsePosFail(null), PosFail.error);
  });

  test('constants', () {
    expect(posEvery, const Duration(minutes: 30));
    expect(posRetry, const Duration(minutes: 5));
    expect(posMoveMeters, 200.0);
    expect(posQueueMax, 500);
  });
}
