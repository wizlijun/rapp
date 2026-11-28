import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_channel.dart';
import 'package:rapp/embed/android_session_host.dart';
import 'package:rapp/embed/session_copy.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('test/android');
  final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  String? board;
  late List<String> calls;
  Object? Function(MethodCall c)? native; // each test decides what the platform answers
  final png = Uint8List.fromList([137, 80, 78, 71]);

  setUp(() {
    board = null;
    calls = [];
    native = null;
    m.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      switch (call.method) {
        case 'Clipboard.setData':
          board = (call.arguments as Map)['text'] as String?;
          return null;
        case 'Clipboard.getData':
          return board == null ? null : {'text': board};
      }
      return null;
    });
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add(c.method);
      return native?.call(c);
    });
  });
  tearDown(() {
    m.setMockMethodCallHandler(SystemChannels.platform, null);
    m.setMockMethodCallHandler(channel, null);
  });

  AndroidSessionHost host() => AndroidSessionHost('/r', AndroidChannel(channel));

  test('AndroidSessionHost keeps text on the Flutter clipboard', () async {
    final h = host();
    await h.init((_) async => null);
    expect(h.downloads(), '/r/files/transfers');
    expect(await h.readClipboard(), isNull, reason: 'nothing on the clipboard yet');
    expect(await h.writeClipboard(const SessionCopy('text', text: 'hi')), isTrue);
    final copy = await h.readClipboard();
    expect([copy?.kind, copy?.text, copy?.uti], ['text', 'hi', 'public.utf8-plain-text']);
    expect(await h.reveal('/r/files/transfers/a.txt'), isFalse);
    expect([h.traceDir, h.detachChannel, h.supportsDetach, h.supportsInlineNativeComposer], [null, null, false, false]);
  });

  test('an image goes to the channel and comes back from it', () async {
    Uint8List? stored;
    native = (c) {
      if (c.method == 'clipboardWrite') {
        stored = (c.arguments as Map)['bytes'] as Uint8List;
        return true;
      }
      if (c.method == 'clipboardRead') {
        return stored == null ? null : {'kind': 'image', 'uti': 'public.png', 'bytes': stored};
      }
      return null;
    };
    board = 'hi';
    final h = host();
    expect(await h.writeClipboard(SessionCopy('image', bytes: png, uti: 'public.png')), isTrue);
    final c = await h.readClipboard();
    expect([c?.kind, c?.uti, c?.bytes], ['image', 'public.png', png]);
    expect(board, 'hi', reason: 'the text board was not touched');
  });

  test('a clipboardRead error falls back to text', () async {
    native = (c) => c.method == 'clipboardRead' ? throw PlatformException(code: 'read') : null;
    board = 'hi';
    final c = await host().readClipboard();
    expect([c?.kind, c?.text], ['text', 'hi']);
  });

  test('an image the platform cannot read falls back to text', () async {
    native = (c) => null; // undecodable image, file address: the platform answers null
    board = 'hi';
    final c = await host().readClipboard();
    expect([c?.kind, c?.text], ['text', 'hi']);
    board = null;
    expect(await host().readClipboard(), isNull);
    expect(calls, ['clipboardRead', 'clipboardRead']);
  });

  test('files never go to the clipboard', () async {
    expect(await host().writeClipboard(const SessionCopy('files', files: ['/r/a'], uti: 'public.file-url')), isFalse);
    expect(calls, isEmpty);
  });

  test('chooseFiles gives what the picker copied', () async {
    native = (c) => c.method == 'pickFiles' ? ['/c/picked/1/a.txt', '/c/picked/1/b.png'] : null;
    expect(await host().chooseFiles(), ['/c/picked/1/a.txt', '/c/picked/1/b.png']);
    expect(calls, ['pickFiles']);
  });

  test('chooseFiles is empty when the picker is cancelled, fails or is busy', () async {
    native = (c) => <String>[];
    expect(await host().chooseFiles(), isEmpty);
    native = (c) => throw PlatformException(code: 'busy');
    expect(await host().chooseFiles(), isEmpty);
    expect(calls, ['pickFiles', 'pickFiles']);
  });
}
