// Direct typing's send side (direct keyboard, Task 3): strokes go out as keys to an app, through the stage to a terminal.
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/direct_input.dart';
import 'package:rapp/embed/direct_send.dart';
import 'package:rapp/embed/modifier_latch.dart';
import 'package:rapp/embed/remote_session.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';

void main() {
  late FakeTransport t;
  late FakeSessionPort port;
  late FakeTermSessionPort term;
  late MainState s;
  late Directory tmp;
  late RemoteSession app, tsess;

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('direct_send_test');
    Directory('${tmp.path}/local').createSync();
    File('${tmp.path}/local/service.json').writeAsStringSync('{"id":"123456789"}');
    t = FakeTransport();
    port = FakeSessionPort();
    term = FakeTermSessionPort();
    s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), port: port, termPort: term);
    term.seed(2);
    app = RemoteSession(1, 'Safari');
    tsess = RemoteSession(2, 'term');
  });

  tearDown(() {
    app.dispose();
    tsess.dispose();
    s.dispose();
    term.dispose();
    tmp.deleteSync(recursive: true);
  });

  Map<String, Object?> last() => port.calls.last.$2;

  test('letter goes as its key', () {
    sendDirect(s, app, port, const DirectChar('a'));
    expect(port.calls.last.$1, 'key');
    expect(last(), {'sid': 1, 'keyCode': 0, 'modifiers': 0});
  });

  test('capital adds shift', () {
    sendDirect(s, app, port, const DirectChar('A'));
    expect(last(), {'sid': 1, 'keyCode': 0, 'modifiers': latchShift});
  });

  test('back and enter', () {
    sendDirect(s, app, port, const DirectBack());
    expect(last()['keyCode'], 51);
    sendDirect(s, app, port, const DirectEnter());
    expect(last()['keyCode'], 36);
  });

  test('non-ASCII goes as text, and leaves the latch alone', () {
    s.appLatch.tap(latchCtrl);
    sendDirect(s, app, port, const DirectText('你好'));
    expect(port.calls.last.$1, 'composer_send');
    expect(last(), {
      'sid': 1,
      'pieces': [
        {'text': '你好'},
      ],
    });
    expect(s.appLatch.flags, latchCtrl);
  });

  test('an empty char is text, not a key', () {
    sendDirect(s, app, port, const DirectChar(''));
    expect(port.calls.last.$1, 'composer_send');
  });

  test('latched ctrl rides the next key and is used up', () {
    s.appLatch.tap(latchCtrl);
    sendDirect(s, app, port, const DirectChar('1'));
    expect(port.calls.last.$1, 'key');
    expect(last()['modifiers'], latchCtrl);
    expect(s.appLatch.flags, 0);
  });

  test('frozen sends nothing', () {
    t.onSend = (m) {
      if (m['cmd'] == 'open') {
        t.emit({
          'event': 'opened', 'sid': 1, 'id': m['id'], 'app': m['app'], 'path': 'lan',
          'port': 5001, 'token': 'tk', 'req': m['req'],
        });
      }
    };
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    return Future<void>.delayed(Duration.zero).then((_) async {
      s.openOrSwitch('111', 'Safari', 'Safari');
      for (var i = 0; i < 4; i++) {
        await Future<void>.delayed(Duration.zero);
      }
      port.emit(const ReadyEvent(1, 'Safari'));
      port.emit(const DisconnectedEvent(1, 'connection closed'));
      expect(s.sendBlocked(1), isTrue);
      port.calls.clear();
      sendDirect(s, s.currentRemote!, port, const DirectChar('a'));
      sendDirect(s, s.currentRemote!, port, const DirectText('你'));
      expect(port.calls, isEmpty);
      s.stopReconnectCurrent();
    });
  });

  test('terminal goes through termDirect', () {
    final log = <DirectStroke>[];
    tsess.termDirect = log.add;
    port.calls.clear();
    sendDirect(s, tsess, port, const DirectChar('x'));
    expect(log, [const DirectChar('x')]);
    expect(port.calls, isEmpty);
  });
}
