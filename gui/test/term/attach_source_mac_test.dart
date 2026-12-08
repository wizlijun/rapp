// The Mac's clipboard and open panel for attachments, and which source each computer's terminals get.
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_copy.dart';
import 'package:rapp/main.dart' show buildSessionPorts;
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/term/attach_source.dart';
import 'package:rapp/term/attach_source_mac.dart';

import '../embed/fake_session_link.dart';

class _Host extends FakeHost {
  @override
  Future<SessionCopy?> readClipboard() async => const SessionCopy('text', text: 'hi');
  @override
  Future<List<String>> chooseFiles() async => ['/w/a.md'];
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;

  void answer(String channel, Future<Object?> Function(MethodCall call) handler) {
    messenger.setMockMethodCallHandler(MethodChannel(channel), handler);
    addTearDown(() => messenger.setMockMethodCallHandler(MethodChannel(channel), null));
  }

  test('what the clipboard holds comes as a SessionCopy', () async {
    Object? held;
    answer('rapp/attach', (call) async => call.method == 'clipboard' ? held : fail(call.method));
    Future<SessionCopy?> read() => const MacAttachSource().clipboard();

    held = {'kind': 'text', 'text': '你好'};
    expect((await read())!.text, '你好');
    held = {'kind': 'image', 'bytes': Uint8List.fromList([1, 2])};
    final image = (await read())!;
    expect((image.kind, image.uti), ('image', 'public.png'));
    expect(image.bytes, [1, 2]);
    held = {
      'kind': 'files',
      'files': ['/w/a b.md', '/w/图.png'],
    };
    final files = (await read())!;
    expect(files.kind, 'files');
    expect(files.files, ['/w/a b.md', '/w/图.png']);
    held = null;
    expect(await read(), isNull);
  });

  test('the open panel gives paths, none when it was cancelled', () async {
    List<String>? picked = ['/w/a.md', '/w/b.md'];
    answer('rapp/attach', (call) async => call.method == 'pick' ? picked : fail(call.method));
    const source = MacAttachSource();
    expect(source.kinds, [AttachKind.files]);
    expect(await source.pick(AttachKind.files), ['/w/a.md', '/w/b.md']);
    picked = null;
    expect(await source.pick(AttachKind.files), isEmpty);
  });

  test('Linux and Windows take the clipboard and the picker that app sessions have', () async {
    final source = HostAttachSource(_Host());
    expect(source.kinds, [AttachKind.files]);
    expect((await source.clipboard())!.text, 'hi');
    expect(await source.pick(AttachKind.files), ['/w/a.md']);
  });

  for (final (os, channel, method) in [
    ('macos', 'rapp/attach', 'clipboard'),
    ('linux', 'rapp/linux', 'clipboard_read'),
    ('windows', 'rapp/windows', 'clipboard_read'),
  ]) {
    test('the terminals of $os read $channel', () async {
      answer(channel, (call) async => call.method == method ? {'kind': 'text', 'text': 'hi'} : fail(call.method));
      final built = buildSessionPorts(
          platformCaps: PlatformCaps.forOs(os), bin: '/b', os: os, data: () => DataDir('/d', os: os));
      addTearDown(built.termPort!.dispose);
      expect((await built.termPort!.composerPaste(1)).text, 'hi');
    });
  }
}
