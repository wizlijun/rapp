// The automatic reconnect's wait (main_state.dart reconnectWait): 1, 2, 4, 8, then 15 s, however long it goes on.
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/main_state.dart' show reconnectWait;

void main() {
  test('the first tries wait 1, 2, 4, 8 s, then 15 s', () {
    expect([for (var a = 0; a < 6; a++) reconnectWait(a).inSeconds], [1, 2, 4, 8, 15, 15]);
  });

  test('a long outage keeps waiting 15 s: no shift past 63 bits makes it 0 or less', () {
    for (final a in [30, 62, 63, 64, 65, 100, 1000, 1 << 20]) {
      expect(reconnectWait(a), const Duration(seconds: 15), reason: 'attempt $a');
    }
  });
}
