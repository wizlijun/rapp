import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';

import '../fakes.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  setUp(() {
    t = FakeTransport();
    hub = HubClient(t);
  });

  test('push_reg goes to the device and waits for its answer', () async {
    final f = hub.pushReg('123', {'on': true, 'ticket': 't', 'key': 'k', 'tz': 480, 'muted': <String>[]});
    final cmd = t.sent.last;
    expect(cmd, {'cmd': 'push_reg', 'id': '123', 'on': true, 'ticket': 't', 'key': 'k', 'tz': 480, 'muted': [], 'req': anything});
    t.emit({'event': 'push_reg', 'id': '123', 'on': true, 'req': cmd['req']});
    await f;
  });

  test('push_reg refused: the error', () async {
    final f = hub.pushReg('123', {'on': false});
    t.emit({'event': 'error', 'error': 'offline', 'req': t.sent.last['req']});
    await expectLater(f, throwsA(isA<HubException>()));
  });

  test('push_open gives the device and the session', () async {
    final f = hub.pushOpen('k', 'r');
    expect(t.sent.last, {'cmd': 'push_open', 'key': 'k', 'r': 'r', 'req': anything});
    t.emit({'event': 'push_open', 'ok': true, 'device': '123', 'term': 't-1', 'seq': 2, 'req': t.sent.last['req']});
    expect(await f, containsPair('term', 't-1'));
  });

  test('alerts, and push_due as it comes', () async {
    final due = <Map<String, dynamic>>[];
    hub.pushDue.listen(due.add);
    final f = hub.alerts({'on': true, 'fg': false});
    expect(t.sent.last, {'cmd': 'alerts', 'on': true, 'fg': false, 'req': anything});
    t.emit({'event': 'alerts', 'on': true, 'req': t.sent.last['req']});
    await f;
    t.emit({'event': 'push_due', 'id': '123', 'n': 2, 'term': 't-1', 'seq': 3});
    await Future<void>.delayed(Duration.zero);
    expect(due, [
      {'event': 'push_due', 'id': '123', 'n': 2, 'term': 't-1', 'seq': 3},
    ]);
  });

  test('sec_due (the security check\'s 高 count) comes the same way', () async {
    final due = <Map<String, dynamic>>[];
    hub.pushDue.listen(due.add);
    t.emit({'event': 'sec_due', 'n': 2});
    await Future<void>.delayed(Duration.zero);
    expect(due, [
      {'event': 'sec_due', 'n': 2},
    ]);
  });
}
