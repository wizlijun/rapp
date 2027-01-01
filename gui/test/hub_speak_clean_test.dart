// speak-clean through the hub: what a phone's round table reads out is asked of the hub (rust/hub/src/speak.rs, whose tests
// hold the rules with rust/net/src/spoken.rs): the command sent and what is made of the answer.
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

  test('speakClean sends the words and gives what is read, empty when nothing is', () async {
    var said = '提交好了';
    t.onSend = (cmd) => t.emit({'event': 'speak_clean', 'req': cmd['req'], 'text': said});
    expect(await hub.speakClean('提交 223bedb16 好了'), '提交好了');
    expect(t.sent.single, {'cmd': 'speak_clean', 'text': '提交 223bedb16 好了', 'req': t.sent.single['req']});
    said = '';
    expect(await hub.speakClean('（全在括号里）'), '');
  });

  test('an answer without words is an error, never the words as shown', () async {
    t.onSend = (cmd) => t.emit({'event': 'speak_clean', 'req': cmd['req']});
    await expectLater(hub.speakClean('提交 223bedb16'), throwsA(isA<HubException>()));
  });
}
