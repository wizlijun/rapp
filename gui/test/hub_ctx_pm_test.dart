// 项目经理 through the hub (ctx-project-pm): the two commands the app sends and what it makes of the answers.
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';

import 'fakes.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  setUp(() {
    t = FakeTransport();
    hub = HubClient(t);
  });

  test('ctxPmRead sends the document and reads project → device', () async {
    t.onSend = (cmd) => t.emit({
      'event': 'ctx_pm_read',
      'req': cmd['req'],
      'pms': {'p1': '250068177', 'bad': 5},
    });
    final pms = await hub.ctxPmRead({'v': 1});
    expect(t.sent.single['cmd'], 'ctx_pm_read');
    expect(t.sent.single['data'], {'v': 1});
    expect(pms, {'p1': '250068177'});
  });

  test('ctxPmChange sends the project, the device and the key, and gives the document or the refusal', () async {
    var answer = <String, dynamic>{
      'data': {
        'v': 1,
        'projects': {
          'p1': {'pm': '537063009'},
        },
      },
    };
    t.onSend = (cmd) => t.emit({'event': 'ctx_pm_change', 'req': cmd['req'], ...answer});
    final r = await hub.ctxPmChange(
      {'v': 1},
      project: 'p1',
      device: '537063009',
      own: '250068177',
      known: {'537063009'},
    );
    expect(t.sent.last, containsPair('cmd', 'ctx_pm_change'));
    expect(t.sent.last['project'], 'p1');
    expect(t.sent.last['device'], '537063009');
    expect(t.sent.last['own'], '250068177');
    expect(t.sent.last['known'], ['537063009']);
    expect(r.refused, isNull);
    expect(r.data, answer['data']);
    // A phone has no id of its own, and a clear sends null.
    answer = {'refused': 'not_same_key'};
    final no = await hub.ctxPmChange(null, project: 'p1', device: null, known: const []);
    expect(t.sent.last.containsKey('own'), isFalse);
    expect(t.sent.last.containsKey('device'), isTrue);
    expect(t.sent.last['device'], isNull);
    expect(no.refused, 'not_same_key');
  });
}
