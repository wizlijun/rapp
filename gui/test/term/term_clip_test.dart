// SF-261212-04 #10 #11: a text terminal's clipboard. A selection copied on the screen is this device's own copy (no
// code of ours runs for it); what a program in the terminal copies (OSC 52) comes here only while that terminal is the
// one in use.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/term/term_session_port.dart';

String line(Object? m) => '${jsonEncode(m)}\n';

Future<void> pumpUntil(bool Function() ok) async {
  for (var i = 0; i < 300 && !ok(); i++) {
    await Future<void>.delayed(const Duration(milliseconds: 10));
  }
  expect(ok(), isTrue, reason: 'timed out');
}

void main() {
  late ServerSocket srv;
  late Socket sock;
  late TermSessionPort port;
  late List<String> written;

  setUp(() async {
    written = [];
    final connected = Completer<Socket>();
    srv = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
    srv.listen((s) {
      s.listen((_) {}, onError: (_) {});
      s.write(line({'t': 'hello', 'v': 1, 'backend': 'tmux'}));
      connected.complete(s);
    });
    port = TermSessionPort(writeClipboard: (t) async => written.add(t));
    await port.start(StartArgs(1, srv.port, 'tk', 'x', 0, 'x'));
    sock = await connected.future;
  });

  tearDown(() async {
    port.dispose();
    sock.destroy();
    await srv.close();
  });

  Future<void> programCopies(List<(String, bool)> pieces) async {
    for (final (data, more) in pieces) {
      sock.write(line({'t': 'clip', 'pane': '%0', 'data': data, 'more': more}));
    }
    await sock.flush();
    await Future<void>.delayed(const Duration(milliseconds: 100));
  }

  test('#11 in use: what a program copies is written here, all of it once its pieces are in', () async {
    port.clipboardActive(1);
    await programCopies([('ab', true), ('cd', false)]);
    await pumpUntil(() => written.isNotEmpty);
    expect(written, ['abcd']);
  });

  test('#11 not in use: dropped, and not written later when it comes into use', () async {
    await programCopies([('ab', false)]);
    port.clipboardActive(1);
    await programCopies([]);
    port.clipboardActive(2);
    await programCopies([('cd', false)]);
    expect(written, isEmpty);
  });

  test('#11 over 1 MB: dropped; the next one still comes', () async {
    port.clipboardActive(1);
    final big = 'x' * 600000;
    await programCopies([(big, true), (big, false), ('ok', false)]);
    await pumpUntil(() => written.isNotEmpty);
    expect(written, ['ok']);
  });
}
