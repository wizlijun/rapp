import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/mobile_channel.dart';

void main() {
  test('PageEvent.of parses every event the shells send', () {
    final url = PageEvent.of('pageUrl', {'id': 'w1', 'url': 'https://e.test/a'});
    expect(url, isA<PageUrl>());
    expect((url as PageUrl).url, 'https://e.test/a');
    final st = PageEvent.of('webState', {'id': 'w1', 'url': 'https://e.test/', 'canBack': true, 'canForward': false});
    expect(st, isA<WebState>());
    st as WebState;
    expect((st.id, st.url, st.canBack, st.canForward), ('w1', 'https://e.test/', true, false));
    expect((PageEvent.of('webTell', {'id': 'w1', 'text': 'x'}) as WebTell).text, 'x');
    expect(PageEvent.of('pageFailed', {'id': 'w1'}), isA<PageFailed>());
    expect(PageEvent.of('readerOpen', {'id': 'w1', 'rel': 'a.md'}), isA<ReaderOpen>());
    expect(PageEvent.of('readerFailed', {'id': 'w1'}), isA<ReaderFailed>());
  });

  test('PageEvent.of: missing fields and other methods are nothing', () {
    expect(PageEvent.of('pageUrl', {'id': 'w1'}), isNull);
    expect(PageEvent.of('webState', {'url': 'x'}), isNull);
    expect(PageEvent.of('other', {'id': 'w1'}), isNull);
    final st = PageEvent.of('webState', {'id': 'w1', 'url': 'u'}) as WebState;
    expect(st.canBack, isFalse);
    expect(st.canForward, isFalse);
  });
}
