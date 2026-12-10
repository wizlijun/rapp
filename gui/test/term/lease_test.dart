import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/service_client.dart' show ServiceException;
import 'package:rapp/term/lease.dart';

/// Records what it is asked and answers [local], or throws [error].
class _FakeLeases implements LeaseApi {
  _FakeLeases({this.local = 28005, this.temp = true, this.error});
  final int local;
  final bool temp;
  final Object? error;
  final calls = <List<Object?>>[];

  @override
  Future<({int local, bool temp})> lease(String device, int port, String proto, {String? term}) async {
    calls.add([device, port, proto, term]);
    if (error case final e?) throw e;
    return (local: local, temp: temp);
  }
}

void main() {
  group('loopbackOf', () {
    test('a link to the device itself', () {
      for (final (url, port, proto) in [
        ('http://localhost:53428/?key=abc', 53428, 'http'),
        ('http://127.1.2.3:9', 9, 'http'),
        ('http://[::1]:8080', 8080, 'http'),
        ('http://0.0.0.0:8080', 8080, 'http'),
        ('https://app.LOCALHOST:3000', 3000, 'https'),
        ('http://localhost', 80, 'http'),
        ('https://localhost', 443, 'https'),
      ]) {
        final l = loopbackOf(url);
        expect((l?.port, l?.proto), (port, proto), reason: url);
      }
    });

    test('not one', () {
      for (final url in [
        'http://192.168.1.5:3000',
        'http://localhost.example.com',
        'ws://localhost:1',
        'file:///x',
        'not a url',
      ]) {
        expect(loopbackOf(url), isNull, reason: url);
      }
    });
  });

  group('rewritten', () {
    String at(String url, int local) => rewritten(loopbackOf(url)!, local);

    test('another number', () {
      expect(at('http://localhost:53428/a?key=abc#x', 28005), 'http://localhost:28005/a?key=abc#x');
      expect(at('http://[::1]:8080/', 28001), 'http://[::1]:28001/');
    });

    test('the same number', () {
      expect(at('http://localhost:53428/a?key=abc#x', 53428), 'http://localhost:53428/a?key=abc#x');
    });

    test('every address is reached as localhost', () {
      expect(at('http://0.0.0.0:8080/', 8080), 'http://localhost:8080/');
    });
  });

  group('leaseLink', () {
    const url = 'http://localhost:53428/?key=abc';

    test('another number: the link is rewritten and says so', () async {
      final api = _FakeLeases(local: 28005);
      final r = await leaseLink(api, url: url, device: '111', deviceName: 'mini');
      expect((r.url, r.notice), ('http://localhost:28005/?key=abc', '已临时分享 53428 → 28005'));
      expect(api.calls, [
        ['111', 53428, 'http', null],
      ]);
    });

    test('a share there already: rewritten, and not called temporary', () async {
      final r = await leaseLink(_FakeLeases(local: 28005, temp: false), url: url, device: '111', deviceName: 'mini');
      expect((r.url, r.notice), ('http://localhost:28005/?key=abc', '已分享 53428 → 28005'));
    });

    test('the same number: the link as it was, nothing said', () async {
      final r = await leaseLink(_FakeLeases(local: 53428), url: url, device: '111', deviceName: 'mini');
      expect((r.url, r.notice), (url, null));
    });

    test('an older device', () async {
      final r = await leaseLink(_FakeLeases(error: ServiceException('old version')),
          url: url, device: '111', deviceName: 'mini');
      expect((r.url, r.notice), (null, '对方版本太旧'));
    });

    test('a device that does not let this one share', () async {
      final r = await leaseLink(_FakeLeases(error: ServiceException('not supported')),
          url: url, device: '111', deviceName: 'mini');
      expect((r.url, r.notice), (null, 'mini 没允许这台设备分享端口'));
    });

    test('a link elsewhere is not leased', () async {
      final api = _FakeLeases();
      final r = await leaseLink(api, url: 'https://example.com/?key=abc', device: '111', deviceName: 'mini');
      expect((r.url, r.notice), ('https://example.com/?key=abc', null));
      expect(api.calls, isEmpty);
    });

    test('the lease api never sees the url', () async {
      final api = _FakeLeases();
      await leaseLink(api, url: url, device: '111', deviceName: 'mini', term: 'term:pty:k1');
      expect(api.calls, [
        ['111', 53428, 'http', 'term:pty:k1'],
      ]);
      for (final a in api.calls.single) {
        expect('$a', isNot(anyOf(contains('key='), contains('abc'))));
      }
    });
  });

  test('leaseWords', () {
    for (final (why, words) in [
      ('old version', '对方版本太旧'),
      ('unknown op', '对方版本太旧'),
      ('unknown cmd', '对方版本太旧'),
      ('not supported', 'mini 没允许这台设备分享端口'),
      ('policy', 'mini 没允许这台设备分享端口'),
      ('not allowed', '这个端口已经分享了，但没给这台设备'),
      ('offline', '连不上对方'),
      ('limit', '对方分享的端口已经满了'),
      ('no answer', '对方没有回应'),
      ('no local port', '没有借到端口'),
    ]) {
      expect(leaseWords(why, 'mini'), words, reason: why);
    }
  });

  test('leaseWords without a device name says 对方', () {
    expect(leaseWords('not supported', ''), '对方没允许这台设备分享端口');
  });
}
