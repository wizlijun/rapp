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
    expect(hubSendError(-4), 'hub 内部出错（-4）');
    expect(hubStartError(-1), 'hub 已经在运行');
    expect(hubSendError(-1), 'hub 已退出');
    expect(hubSendError(-9), 'hub 不收这一行（-9）');
  });
}
