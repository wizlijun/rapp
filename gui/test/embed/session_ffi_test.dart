import 'dart:async';
import 'dart:typed_data';

import 'package:fake_async/fake_async.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_ffi.dart';

class FakeNative implements SessionNative {
  final opened = <String>[];
  final sent = <(int, String)>[];
  final acks = <int>[];
  final closed = <int>[];
  var released = 0;
  var openResult = 7;
  var sendResult = 0;
  /// Packets delivered from inside open, before it returns.
  List<(int, Uint8List?)> early = const [];
  SessionSink? sink;

  @override
  int open(String start, SessionSink sink) {
    opened.add(start);
    this.sink = sink;
    for (final (k, p) in early) {
      sink(k, p);
    }
    return openResult;
  }

  @override
  int send(int id, String line) {
    sent.add((id, line));
    return sendResult;
  }

  @override
  void ack(int id) => acks.add(id);

  Object? closeError;

  @override
  Future<void> close(int id) async {
    closed.add(id);
    if (closeError != null) throw closeError!;
  }

  @override
  void release(SessionSink sink) {
    expect(sink, same(this.sink), reason: 'the sink given to open');
    released++;
  }
}

Uint8List event(String json) => Uint8List.fromList([0, ...json.codeUnits]);

void main() {
  late FakeNative native;
  late FfiSessionLink link;
  setUp(() {
    native = FakeNative();
    link = FfiSessionLink(native);
  });

  test('the first send opens with that line, later ones go to send', () {
    expect(link.id, 0);
    link.send('{"start":1}');
    link.send('{"cmd":"x"}');
    expect(native.opened, ['{"start":1}']);
    expect(native.sent, [(7, '{"cmd":"x"}')]);
    expect(link.id, 7);
  });

  test('a packet before open returns is kept', () async {
    native.early = [(0, event('{"event":"ready"}'))];
    final got = <Uint8List>[];
    link.packets.listen(got.add);
    link.send('{"start":1}');
    await pumpEventQueue();
    expect(got.single, event('{"event":"ready"}'));
  });

  test('kind 2 ends the link once and only then releases the callable', () async {
    link.send('{"start":1}');
    native.sink!(0, event('{}'));
    expect(native.released, 0);
    native.sink!(2, null);
    expect(await link.exitCode, 0);
    await link.inputDone;
    expect(await link.packets.toList(), hasLength(1));
    expect(native.released, 1);
  });

  test('ack reaches the library once per call', () {
    link.send('{"start":1}');
    link.ack();
    link.ack();
    expect(native.acks, [7, 7]);
  });

  test('ack before open does nothing', () {
    link.ack();
    expect(native.acks, isEmpty);
  });

  test('ack after kind 2 still goes to the library and is harmless', () async {
    link.send('{"start":1}');
    native.sink!(2, null);
    expect(await link.exitCode, 0);
    link.ack();
    expect(native.acks, [7]);
    expect(native.released, 1);
  });

  test('close before the first send ends at once with -1 and closes packets', () async {
    final drained = link.packets.drain<void>();
    await link.close();
    await drained;
    expect(await link.exitCode, -1);
    await link.inputDone;
    link.kill();
    link.send('{"start":1}');
    expect(native.opened, isEmpty);
    expect(native.closed, isEmpty);
    expect(native.released, 0);
  });

  test('open that fails ends with -1 and releases the callable at once', () async {
    native.openResult = 0;
    final drained = link.packets.drain<void>();
    link.send('{"start":1}');
    await drained;
    expect(await link.exitCode, -1);
    await link.inputDone;
    expect(native.released, 1);
  });

  test('send that answers -3 ends input with an error', () async {
    link.send('{"start":1}');
    native.sendResult = -3;
    link.send('{"cmd":"x"}');
    await expectLater(link.inputDone, throwsA(isA<StateError>()));
  });

  test('send that answers -1 does nothing', () async {
    link.send('{"start":1}');
    native.sendResult = -1;
    link.send('{"cmd":"x"}');
    var done = false;
    unawaited(link.inputDone.then((_) => done = true, onError: (_) => done = true));
    await pumpEventQueue();
    expect(done, isFalse, reason: 'kind 2 is what ends it');
  });

  test('kill whose close throws still ends with -1 and leaks no error', () {
    fakeAsync((t) {
      native.closeError = StateError('gone');
      int? code;
      link.send('{"start":1}');
      link.exitCode.then((c) => code = c);
      link.kill();
      t.elapse(const Duration(seconds: 3));
      t.flushMicrotasks();
      expect(code, -1);
      expect(native.closed, [7]);
    });
  });

  test('kill that never sees kind 2 keeps the callable open', () {
    fakeAsync((t) {
      int? code;
      link.send('{"start":1}');
      link.exitCode.then((c) => code = c);
      link.kill();
      t.elapse(const Duration(milliseconds: 2900));
      expect(code, isNull);
      t.elapse(const Duration(milliseconds: 100));
      expect(code, -1);
      expect(native.closed, [7]);
      expect(native.released, 0);
    });
  });

  test('kind 2 after the kill timeout still releases the callable once', () {
    fakeAsync((t) {
      int? code;
      link.send('{"start":1}');
      link.exitCode.then((c) => code = c);
      link.kill();
      t.elapse(const Duration(seconds: 3));
      native.sink!(2, null);
      t.flushMicrotasks();
      expect(code, -1, reason: 'the first answer stays');
      expect(native.released, 1);
    });
  });

  test('close then kill closes in the library twice; kind 2 still ends it with 0', () {
    fakeAsync((t) {
      int? code;
      link.send('{"start":1}');
      link.exitCode.then((c) => code = c);
      link.close();
      t.elapse(const Duration(seconds: 2));
      link.kill();
      t.flushMicrotasks();
      expect(native.closed, [7, 7]);
      native.sink!(2, null);
      t.elapse(const Duration(seconds: 5));
      expect(code, 0, reason: 'kind 2 came before the kill timeout');
      expect(native.released, 1);
    });
  });

  test('check names a missing library', () async {
    await expectLater(
      FfiSessionLinks('librapp_nope.so').check(),
      throwsA(isA<StateError>().having((e) => e.message, 'message', contains('librapp_nope.so'))),
    );
  });
}
