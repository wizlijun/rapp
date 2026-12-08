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
  SessionCopy? Function() held = () => const SessionCopy('text', text: 'hi');

  @override
  Future<SessionCopy?> readClipboard() async => held();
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

  group('what a terminal gets of a clipboard with more than one thing on it', () {
    final image = SessionCopy('image', bytes: Uint8List(1), uti: 'public.png');
    const files = SessionCopy('files', files: ['/w/a.md']);
    for (final (name, copy, text, want) in [
      ('files', files, null, 'files'),
      ('files and their names', files, 'a.md', 'files'),
      ('no file after all', const SessionCopy('files'), 'https://a.b/c', 'https://a.b/c'),
      ('an image', image, null, 'image'),
      ('an image and blanks', image, ' \n', 'image'),
      ('cells', image, '1\t2\n3\t4\n', '1\t2\n3\t4\n'),
      ('one cell', image, '合计: 5', '合计: 5'),
      ('a cell with a colon', image, 'total:5', 'total:5'),
      ('a picture in a browser', image, 'https://a.b/c.png?x=1', 'image'),
      ('and a line break', image, 'https://a.b/图.png\n', 'image'),
      ('an inline picture', image, 'data:image/png;base64,AA==', 'image'),
      ('two URLs', image, 'https://a.b/c\nhttps://a.b/d', 'https://a.b/c\nhttps://a.b/d'),
      ('a URL in a sentence', image, '看 https://a.b/c', '看 https://a.b/c'),
      ('something else with text', const SessionCopy('data'), 'x', 'x'),
      ('text', const SessionCopy('text', text: 'x'), 'x', 'x'),
      ('nothing', null, null, null),
    ]) {
      test(name, () {
        final got = terminalCopy(copy, text);
        expect(got?.kind == 'text' ? got!.text : got?.kind, want);
      });
    }

    test('on the Mac: the text comes with the image', () async {
      Object? held = {'kind': 'image', 'bytes': Uint8List(1), 'text': '1\t2'};
      answer('rapp/attach', (call) async => held);
      expect((await const MacAttachSource().clipboard())!.text, '1\t2');
      held = {'kind': 'image', 'text': '1\t2'}; // an image that could not be read
      expect((await const MacAttachSource().clipboard())!.text, '1\t2');
      held = {'kind': 'image', 'bytes': Uint8List(1), 'text': 'https://a.b/c.png'};
      expect((await const MacAttachSource().clipboard())!.kind, 'image');
    });

    test('on Linux and Windows: the text is asked for when it is an image, or that could not be read', () async {
      String? text = '1\t2';
      var asked = 0;
      messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
        if (call.method != 'Clipboard.getData') return null;
        asked++;
        return text == null ? null : {'text': text};
      });
      addTearDown(() => messenger.setMockMethodCallHandler(SystemChannels.platform, null));
      final host = _Host();
      final source = HostAttachSource(host);
      expect(((await source.clipboard())!.text, asked), ('hi', 0));
      host.held = () => image;
      expect((await source.clipboard())!.text, '1\t2');
      host.held = () => throw CopyTooBig();
      expect((await source.clipboard())!.text, '1\t2');
      text = null;
      await expectLater(source.clipboard(), throwsA(isA<CopyTooBig>()));
      host.held = () => image;
      expect((await source.clipboard())!.kind, 'image');
    });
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
