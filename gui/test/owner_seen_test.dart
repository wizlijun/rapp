import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/quick/quick_prefs.dart';
import 'package:rapp/state/owner_seen.dart';
import 'package:rapp/state/state_link.dart';

/// A center service in memory: one document, PUT with base like the real one.
class _Link extends StateLink {
  _Link() : super(Uri.parse('http://127.0.0.1:1'));
  int at = 0;
  Object? data;
  int puts = 0;

  @override
  Future<(int, Object?)> call(String method, String path, {Map<String, String>? query, Object? body}) async {
    expect((method, path), ('GET', '/prefs/v1/owner-seen'));
    return (200, {'at': at, 'data': data});
  }

  @override
  Future<QuickDoc?> putPref(String name, {required int at, required int base, required Object? data}) async {
    expect(name, 'owner-seen');
    puts++;
    if (base != this.at) return QuickDoc(this.at, this.data);
    this.at = at;
    this.data = data;
    return null;
  }
}

void main() {
  const day = 24 * 3600 * 1000;

  test('merge keeps newest and prunes 30 days', () {
    const now = 100 * day;
    final doc = {
      'v': 1,
      'by': {'250068177': now - 5000, 'app-0123456789ab': now - 31 * day, '537063009': now - 29 * day, 'bad': 'x'},
    };
    expect(mergeSeen(doc, '250068177', now - 9000, now), {
      'v': 1,
      'by': {'250068177': now - 5000, '537063009': now - 29 * day},
    });
    expect((mergeSeen(doc, '250068177', now, now)['by'] as Map)['250068177'], now);
    for (final bad in [null, 'x', {'v': 1, 'by': 3}, [1]]) {
      expect(mergeSeen(bad, 'app-0123456789ab', now, now), {
        'v': 1,
        'by': {'app-0123456789ab': now},
      });
    }
  });

  test('touch twice within 60 s writes once', () async {
    final link = _Link();
    var now = DateTime.fromMillisecondsSinceEpoch(1766000000000);
    final r = OwnerSeenReporter(link: () => link, who: () => 'app-0123456789ab', clock: () => now);
    r.touch();
    await r.settled();
    now = now.add(const Duration(seconds: 59));
    r.touch();
    await r.settled();
    expect(link.puts, 1);
    expect(link.data, {
      'v': 1,
      'by': {'app-0123456789ab': 1766000000000},
    });
    now = now.add(const Duration(seconds: 1));
    r.touch();
    await r.settled();
    expect(link.puts, 2);
    expect((link.data as Map)['by'], {'app-0123456789ab': 1766000060000});
    r.dispose();
  });

  test('no center or no who: nothing written, the next touch tries', () async {
    final link = _Link();
    StateLink? current;
    String? who;
    final r = OwnerSeenReporter(link: () => current, who: () => who, clock: () => DateTime.fromMillisecondsSinceEpoch(1766000000000));
    r.touch();
    await r.settled();
    current = link;
    r.touch();
    await r.settled();
    expect(link.puts, 0, reason: 'no who yet');
    who = '250068177';
    r.touch();
    await r.settled();
    expect(link.puts, 1);
  });

  test('not present: nothing written', () async {
    final link = _Link();
    var here = false;
    final r = OwnerSeenReporter(link: () => link, who: () => '250068177', present: () => here, clock: () => DateTime.fromMillisecondsSinceEpoch(1766000000000));
    r.touch();
    await r.settled();
    expect(link.puts, 0);
    here = true;
    r.touch();
    await r.settled();
    expect(link.puts, 1);
  });

  test('a stale write merges into what the service has', () async {
    final link = _Link()
      ..at = 5
      ..data = {
        'v': 1,
        'by': {'537063009': 1765999990000},
      };
    final stale = _StaleOnce(link);
    final r = OwnerSeenReporter(link: () => stale, who: () => '250068177', clock: () => DateTime.fromMillisecondsSinceEpoch(1766000000000));
    r.touch();
    await r.settled();
    expect((link.data as Map)['by'], {'537063009': 1765999990000, '250068177': 1766000000000, 'x': 1765999999000});
  });
}

/// Someone else writes between our read and our write, once.
class _StaleOnce extends StateLink {
  _StaleOnce(this.inner) : super(Uri.parse('http://127.0.0.1:1'));
  final _Link inner;
  bool done = false;

  @override
  Future<(int, Object?)> call(String method, String path, {Map<String, String>? query, Object? body}) => inner.call(method, path);

  @override
  Future<QuickDoc?> putPref(String name, {required int at, required int base, required Object? data}) async {
    if (!done) {
      done = true;
      inner.at = 7;
      inner.data = {
        'v': 1,
        'by': {'537063009': 1765999990000, 'x': 1765999999000},
      };
    }
    return inner.putPref(name, at: at, base: base, data: data);
  }
}
