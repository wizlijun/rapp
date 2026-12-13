// PosReporter（spec 2026-12-14-rapp-pos-report-design §5–§9）：什么时候取、变了才交、排队补交、换中心服务、报错只弹一次。
// 假的原生（PosSource）、假的中心服务（StateLink.call）、假时钟、临时目录。
import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/pos/pos_channel.dart';
import 'package:rapp/pos/pos_core.dart';
import 'package:rapp/pos/pos_reporter.dart';
import 'package:rapp/state/state_link.dart';

/// Answers queued replies in order; the last one repeats. [hold] makes every fetch wait until released.
class FakeSource implements PosSource {
  FakeSource([List<Map<String, Object?>>? replies]) : replies = replies ?? [ok(30.5, 114.4, '光谷软件园')];
  final List<Map<String, Object?>> replies;
  int calls = 0, settings = 0;
  Completer<void>? hold;

  static Map<String, Object?> ok(double lat, double lon, [String? poi]) => {
        'ok': true,
        'lat': lat,
        'lon': lon,
        'acc': 65.4,
        if (poi != null) 'place': {'country': '中国', 'province': '湖北省', 'city': '武汉市', 'poi': poi},
      };
  static Map<String, Object?> fail(String code) => {'ok': false, 'code': code};

  @override
  Future<Map<String, Object?>> fetch() async {
    final i = calls++;
    final h = hold;
    if (h != null) await h.future;
    return replies[i < replies.length ? i : replies.length - 1];
  }

  @override
  Future<void> openSettings() async => settings++;
}

/// The center's `pos` builtin in memory: dedupes by id; an add answers [failWith] when set.
class FakeLink extends StateLink {
  FakeLink({this.store = 's1', bool has = true}) : super(Uri.parse('http://fake')) {
    pos = has;
  }
  String store;
  int? failWith;
  final records = <Map>[];
  final calls = <String>[];

  @override
  Future<(int, Object?)> call(String method, String path, {Map<String, String>? query, Object? body}) async {
    calls.add('$method $path');
    if (failWith != null && method == 'POST') return (failWith!, {'error': 'x'});
    if (method == 'GET' && path == '/pos/v1/since') return (200, {'store': store, 'seq': records.length, 'more': false, 'records': []});
    if (method == 'POST' && path == '/pos/v1/add') {
      final recs = (body as Map)['records'] as List;
      var added = 0;
      for (final r in recs) {
        if (records.any((e) => e['id'] == (r as Map)['id'])) continue;
        records.add(r as Map);
        added++;
      }
      return (200, {'seq': records.length, 'added': added});
    }
    return (404, {'error': 'not found'});
  }
}

void main() {
  late Directory tmp;
  late DateTime now;
  setUp(() {
    tmp = Directory.systemTemp.createTempSync('pos_reporter_test');
    now = DateTime(2026, 12, 14, 14, 30);
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  PosReporter make(PosSource src, {bool Function()? canFetch, List<String>? errors, String os = 'ios'}) => PosReporter(
        localDir: '${tmp.path}/local',
        device: () => '537063009',
        os: os,
        source: src,
        canFetch: canFetch ?? () => true,
        clock: () => now,
        onError: errors?.add,
      );

  void later(int minutes) => now = now.add(Duration(minutes: minutes));

  test('off_by_default_and_no_fetch', () async {
    final src = FakeSource();
    final r = make(src);
    expect(r.enabled, isFalse);
    r.onCardAction();
    await r.settled();
    expect(src.calls, 0);
    expect(r.status, isA<PosIdle>());
    expect(posStatusText(r.status), '点一下卡片就会记下位置');
  });

  test('enable_fetches_at_once_even_within_30_min', () async {
    final src = FakeSource();
    final r = make(src);
    await r.setEnabled(true);
    expect(src.calls, 1);
    later(1);
    r.onCardAction();
    await r.settled();
    expect(src.calls, 1, reason: 'within 30 min');
    await r.setEnabled(false);
    expect(src.calls, 1);
    later(1);
    await r.setEnabled(true);
    expect(src.calls, 2, reason: 'turning on fetches whatever the time');
  });

  test('card_action_respects_30_min_after_ok', () async {
    final src = FakeSource();
    final r = make(src);
    await r.setEnabled(true);
    later(29);
    r.onCardAction();
    await r.settled();
    expect(src.calls, 1);
    later(2);
    r.onCardAction();
    await r.settled();
    expect(src.calls, 2);
  });

  test('card_action_respects_5_min_after_fail', () async {
    final src = FakeSource([FakeSource.fail('timeout')]);
    final r = make(src);
    await r.setEnabled(true);
    expect(src.calls, 1);
    later(4);
    r.onCardAction();
    await r.settled();
    expect(src.calls, 1);
    later(2);
    r.onCardAction();
    await r.settled();
    expect(src.calls, 2);
  });

  test('can_fetch_false_blocks', () async {
    final src = FakeSource();
    var can = false;
    final r = make(src, canFetch: () => can);
    await r.setEnabled(true);
    expect(r.enabled, isTrue);
    r.onCardAction();
    await r.settled();
    expect(src.calls, 0);
    can = true;
    r.onCardAction();
    await r.settled();
    expect(src.calls, 1);
  });

  test('in_flight_blocks_second_fetch', () async {
    final src = FakeSource()..hold = Completer<void>();
    var can = false;
    final r = make(src, canFetch: () => can);
    await r.setEnabled(true);
    can = true;
    for (var i = 0; i < 12; i++) {
      r.onCardAction(); // returns at once: the card opens without waiting
    }
    expect(src.calls, 1);
    src.hold!.complete();
    await r.settled();
    expect(src.calls, 1);
    expect(r.status, isA<PosQueued>());
  });

  test('unchanged_is_not_queued_and_status_same', () async {
    final src = FakeSource([FakeSource.ok(30.5, 114.4, '光谷软件园'), FakeSource.ok(30.6, 114.4, '光谷软件园')]);
    final link = FakeLink();
    final r = make(src);
    await r.attach(link);
    await r.setEnabled(true);
    await r.settled();
    expect(link.records.length, 1);
    expect(r.status, isA<PosSent>());
    expect(posStatusText(r.status), '14:30 记下：中国-湖北省-武汉市 光谷软件园');
    later(31);
    r.onCardAction();
    await r.settled();
    expect(src.calls, 2);
    expect(link.records.length, 1, reason: 'same place name: not sent again');
    expect(r.status, isA<PosSame>());
    expect(posStatusText(r.status), '15:01 看过，还在：中国-湖北省-武汉市 光谷软件园');
  });

  test('changed_is_queued_then_sent', () async {
    final src = FakeSource([FakeSource.ok(30.5076213, 114.4195627)]);
    final r = make(src);
    await r.setEnabled(true);
    expect(r.status, isA<PosQueued>());
    expect(posStatusText(r.status), '14:30 记下了，还没交给中心服务（攒了 1 条）');
    final link = FakeLink();
    await r.attach(link);
    expect(link.records.single['lat'], 30.50762);
    expect(link.records.single.containsKey('addr'), isFalse);
    expect(r.status, isA<PosSent>());
    expect(posStatusText(r.status), '14:30 记下：30.50762, 114.41956（查不出地名）');
    expect(r.items, isEmpty);
  });

  test('queue_flushes_in_order_and_keeps_on_failure', () async {
    final src = FakeSource([FakeSource.ok(30.5, 114.4, 'A'), FakeSource.ok(30.5, 114.4, 'B'), FakeSource.ok(30.5, 114.4, 'C')]);
    final r = make(src);
    await r.setEnabled(true);
    for (var i = 0; i < 2; i++) {
      later(31);
      r.onCardAction();
      await r.settled();
    }
    expect(src.calls, 3);
    final link = FakeLink()..failWith = 500;
    await r.attach(link);
    expect(link.records, isEmpty);
    expect(posStatusText(r.status), '15:32 记下了，还没交给中心服务（攒了 3 条）');
    link.failWith = null;
    await r.attach(link);
    expect([for (final e in link.records) (e['place'] as Map)['poi']], ['A', 'B', 'C']);
    expect(link.calls.where((c) => c == 'POST /pos/v1/add').length, 2, reason: 'one failed try, then one batch');
    expect(r.status, isA<PosSent>());
    // Nothing left: another attach sends nothing.
    await r.attach(link);
    expect(link.calls.where((c) => c == 'POST /pos/v1/add').length, 2);
  });

  test('queue_caps_at_500_dropping_oldest', () async {
    final src = FakeSource([for (var i = 0; i < 501; i++) FakeSource.ok(30.5, 114.4, 'p$i')]);
    final r = make(src);
    await r.setEnabled(true);
    for (var i = 0; i < 500; i++) {
      later(31);
      r.onCardAction();
      await r.settled();
    }
    expect(src.calls, 501);
    expect((r.status as PosQueued).count, 500);
    final link = FakeLink();
    await r.attach(link);
    expect(link.records.length, 500);
    expect((link.records.first['place'] as Map)['poi'], 'p1', reason: 'the oldest went');
    expect((link.records.last['place'] as Map)['poi'], 'p500');
  });

  test('old_center_keeps_queue_and_status_old', () async {
    final src = FakeSource();
    final link = FakeLink(has: false);
    final r = make(src);
    await r.attach(link);
    await r.setEnabled(true);
    await r.settled();
    expect(link.calls, isEmpty);
    expect(r.status, isA<PosOldCenter>());
    expect(posStatusText(r.status), '中心服务还不认位置，先升级中心服务');
    expect(posStatusIsError(r.status), isFalse);
    final now2 = FakeLink();
    await r.attach(now2);
    expect(now2.records.length, 1, reason: 'kept, and sent once the center knows pos');
  });

  test('new_store_forgets_last', () async {
    final src = FakeSource();
    final link = FakeLink();
    final r = make(src);
    await r.attach(link);
    await r.setEnabled(true);
    await r.settled();
    expect(link.records.length, 1);
    link.store = 's2';
    link.records.clear();
    await r.attach(link);
    later(31);
    r.onCardAction();
    await r.settled();
    expect(link.records.length, 1, reason: 'same place, but a new center gets it');
    expect(r.status, isA<PosSent>());
  });

  test('same_reason_errors_only_once', () async {
    final src = FakeSource([
      FakeSource.fail('denied'),
      FakeSource.fail('denied'),
      FakeSource.ok(30.5, 114.4, 'A'),
      FakeSource.fail('denied'),
      FakeSource.fail('off'),
    ]);
    final errors = <String>[];
    final r = make(src, errors: errors);
    Future<void> again() async {
      later(31);
      r.onCardAction();
      await r.settled();
    }

    await r.setEnabled(true);
    expect(r.status, isA<PosFailed>());
    expect(posStatusIsError(r.status), isTrue);
    expect(posStatusText(r.status), '取不到位置：没给 rApp 定位权限');
    expect(errors, ['位置没取到：没给 rApp 定位权限']);
    await again();
    expect(errors.length, 1, reason: 'same reason');
    await again();
    expect(r.status, isA<PosQueued>());
    await again();
    expect(errors.length, 2, reason: 'a success in between');
    await again();
    expect(errors.last, '位置没取到：手机的定位服务关着');
    expect(errors.length, 3);
    expect(src.calls, 5);
  });

  test('unknown_native_reply_is_error', () async {
    final src = FakeSource([
      {'ok': false, 'code': 'zzz'},
      {'ok': true, 'lat': 'x'},
      {},
      {'ok': true, 'lat': 30.5, 'lon': 114.4, 'place': 'nope'},
    ]);
    final r = make(src);
    await r.setEnabled(true);
    expect((r.status as PosFailed).fail, PosFail.error);
    later(6);
    r.onCardAction();
    await r.settled();
    expect((r.status as PosFailed).fail, PosFail.error);
    later(6);
    r.onCardAction();
    await r.settled();
    expect((r.status as PosFailed).fail, PosFail.error);
    later(6);
    r.onCardAction();
    await r.settled();
    expect(r.status, isA<PosQueued>(), reason: 'a bad place is only no place');
    expect(src.calls, 4);
  });

  test('persists_across_restart', () async {
    final src = FakeSource();
    final r = make(src);
    await r.setEnabled(true);
    r.dispose();
    final f = File('${tmp.path}/local/pos.json');
    expect(f.existsSync(), isTrue);
    if (!Platform.isWindows) expect(f.statSync().modeString(), 'rw-------');
    final src2 = FakeSource();
    final r2 = make(src2);
    expect(r2.enabled, isTrue);
    expect((r2.status as PosQueued).count, 1);
    later(10);
    r2.onCardAction();
    await r2.settled();
    expect(src2.calls, 0, reason: 'the 30 minutes hold across a restart');
    final link = FakeLink();
    await r2.attach(link);
    expect(link.records.length, 1);
  });

  test('status text for each failure, and the Mac says Mac', () {
    expect(posStatusText(const PosFailed(PosFail.off)), '取不到位置：手机的定位服务关着');
    expect(posStatusText(const PosFailed(PosFail.off), mac: true), '取不到位置：这台 Mac 的定位服务关着');
    expect(posStatusText(const PosFailed(PosFail.timeout)), '取不到位置：15 秒没定到，换个地方再试');
    expect(posStatusText(const PosFailed(PosFail.error)), '取不到位置：定位出了错，过一会儿再试');
  });

  test('openSettings goes to the source', () async {
    final src = FakeSource();
    await make(src).openSettings();
    expect(src.settings, 1);
  });

  group('PosChannel', () {
    TestWidgetsFlutterBinding.ensureInitialized();
    const ch = MethodChannel('rapp/pos');
    final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    tearDown(() => messenger.setMockMethodCallHandler(ch, null));

    test('passes the reply through', () async {
      messenger.setMockMethodCallHandler(ch, (c) async => c.method == 'fetch' ? {'ok': true, 'lat': 1.0, 'lon': 2.0, 'acc': 3} : null);
      expect(await PosChannel().fetch(), {'ok': true, 'lat': 1.0, 'lon': 2.0, 'acc': 3});
    });

    test('no plugin, a platform error, or no reply is error', () async {
      expect((await PosChannel().fetch())['code'], 'error');
      messenger.setMockMethodCallHandler(ch, (c) async => throw PlatformException(code: 'x'));
      expect((await PosChannel().fetch())['code'], 'error');
      messenger.setMockMethodCallHandler(ch, (c) async => null);
      expect((await PosChannel().fetch())['code'], 'error');
    });

    test('too slow is timeout', () async {
      messenger.setMockMethodCallHandler(ch, (c) => Completer<Object?>().future);
      expect((await PosChannel(limit: const Duration(milliseconds: 50)).fetch())['code'], 'timeout');
    });
  });
}
