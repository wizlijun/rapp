import 'dart:ffi';
import 'dart:isolate';

import 'package:ffi/ffi.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_ffi.dart';

void main() {
  test('toHubLine drops one trailing newline', () {
    expect(toHubLine('a\n'), 'a');
    expect(toHubLine('a'), 'a');
    expect(toHubLine('a\n\n'), 'a\n');
    expect(toHubLine(''), '');
  });

  test('start names a missing library in its error', () {
    expect(() => FfiHubTransport.start(home: '/x', logDir: '/x', name: 'n', library: 'librapp_nope.so'),
        throwsA(predicate((e) => '$e'.contains('librapp_nope.so'))));
  });

  test('-4 from start or send reads as an internal error', () {
    expect(hubStartError(-4), 'hub 内部出错（-4）');
    expect(hubStartError(-5), '上一次清除没做完');
    expect(hubSendError(-4), 'hub 内部出错（-4）');
    expect(hubStartError(-1), 'hub 已经在运行');
    expect(hubSendError(-1), 'hub 已退出');
    expect(hubSendError(-9), 'hub 不收这一行（-9）');
  });

  // The hub's lines are posted to a port (rapp_hub_start_port) instead of calling a NativeCallable: when
  // the isolate is gone and the hub lives on, a call into a deleted callable aborts the process, a post to
  // its closed port only answers false. This is what Rust does with Dart_PostCObject.
  test('a post to a closed port answers false and delivers nothing', () async {
    final post = NativeApi.postCObject
        .cast<NativeFunction<Bool Function(Int64, Pointer<Void>)>>()
        .asFunction<bool Function(int, Pointer<Void>)>();
    final got = <Object?>[];
    final port = ReceivePort()..listen(got.add);
    final msg = calloc<Uint8>(48);
    final text = 'line'.toNativeUtf8();
    msg.cast<Int32>().value = 5; // Dart_CObject_kString
    (msg + 8).cast<Pointer<Utf8>>().value = text;
    try {
      expect(post(port.sendPort.nativePort, msg.cast()), isTrue);
      await Future<void>.delayed(Duration.zero);
      expect(got, ['line']);
      port.close();
      expect(post(port.sendPort.nativePort, msg.cast()), isFalse);
    } finally {
      calloc.free(text);
      calloc.free(msg);
    }
  });

  test('a port message is a line, null the end, anything else ignored', () {
    final lines = <String>[];
    expect(hubPortMessage('{"event":"hosts"}', lines.add), isTrue);
    expect(hubPortMessage(0, lines.add), isTrue, reason: 'the hub probes whether the port is open');
    expect(lines, ['{"event":"hosts"}']);
    expect(hubPortMessage(null, lines.add), isFalse);
    expect(lines, hasLength(1));
  });
}
