
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/android_session_host.dart';
import 'package:rapp/embed/session_copy.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('AndroidSessionHost keeps text on the Flutter clipboard and has no files yet', () async {
    String? board;
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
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
    addTearDown(() => m.setMockMethodCallHandler(SystemChannels.platform, null));

    final h = AndroidSessionHost('/r');
    await h.init((_) async => null);
    expect(h.downloads(), '/r/files/transfers');
    expect(await h.readClipboard(), isNull, reason: 'nothing on the clipboard yet');
    expect(await h.writeClipboard(const SessionCopy('text', text: 'hi')), isTrue);
    final copy = await h.readClipboard();
    expect([copy?.kind, copy?.text, copy?.uti], ['text', 'hi', 'public.utf8-plain-text']);
    expect(await h.writeClipboard(SessionCopy('image', bytes: Uint8List(1), uti: 'public.png')), isFalse);
    expect(board, 'hi', reason: 'the image did not replace the text');
    expect(await h.reveal('/r/files/transfers/a.txt'), isFalse);
    expect(await h.chooseFiles(), isEmpty);
    expect([h.traceDir, h.detachChannel, h.supportsDetach, h.supportsInlineNativeComposer], [null, null, false, false]);
  });
}
