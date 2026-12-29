// The phone's start does not wait for the network (phone-offline spec): it looks, says, and looks again.
import 'dart:async';

import 'package:fake_async/fake_async.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/mobile_channel.dart' show MobileNet;
import 'package:rapp/phone/net_watch.dart';

void main() {
  const out = MobileNet(ok: false, error: 'Code=-1009');
  const fine = MobileNet(ok: true, status: 200);

  test('no network: said at once, looked at again every 15 s and on a change of network, cleared when one gets out', () {
    fakeAsync((fa) {
      var answer = out;
      var asks = 0;
      final said = <bool>[];
      final changes = StreamController<String>.broadcast();
      final w = NetWatch(net: () async {
        asks++;
        return answer;
      }, events: changes.stream, onChange: said.add)
        ..start();
      fa.flushMicrotasks();
      expect(said, [true]);
      expect(asks, 1);
      fa.elapse(const Duration(seconds: 15));
      expect(asks, 2);
      expect(said, [true], reason: 'the same answer says nothing new');
      answer = fine;
      changes.add('pathChanged');
      fa.flushMicrotasks();
      expect(asks, 3);
      expect(said, [true, false]);
      fa.elapse(const Duration(minutes: 2));
      expect(asks, 3, reason: 'with the network back it does not keep asking');
      w.dispose();
      changes.close();
    });
  });

  test('a timeout or an HTTP error is not "no network": the hub tries for itself', () {
    fakeAsync((fa) {
      final said = <bool>[];
      NetWatch(net: () async => const MobileNet(ok: false, status: 503), events: const Stream.empty(), onChange: said.add)
          .start();
      fa.flushMicrotasks();
      expect(said, [false]);
    });
  });

  test('no answer from the runner: taken as fine', () {
    fakeAsync((fa) {
      final said = <bool>[];
      NetWatch(net: () async => throw StateError('no runner'), events: const Stream.empty(), onChange: said.add).start();
      fa.flushMicrotasks();
      expect(said, [false]);
    });
  });
}
