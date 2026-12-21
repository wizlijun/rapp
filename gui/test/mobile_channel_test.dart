import 'dart:convert';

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

  test('readerPicked: what is selected, looked at once more', () {
    Object? picked(Object? json) => (PageEvent.of('readerPicked', {'id': 'r1', 'act': 'note', 'picked': json}) as ReaderPicked).picked;
    final one = {
      'quote': 'a',
      'heading': '',
      'before': '',
      'after': 'b',
      'para': {'old': 'ab', 'before': '', 'after': ''},
    };
    expect(picked(jsonEncode(one)), one);
    expect((PageEvent.of('readerPicked', {'id': 'r1', 'act': 'edit', 'picked': 'null'}) as ReaderPicked).act, 'edit');
    // Nothing selected, or not what the page is to say: nothing.
    for (final bad in [null, 'null', '[]', '{', 7, jsonEncode({...one, 'quote': 1}), jsonEncode({...one}..remove('para'))]) {
      expect(picked(bad), isEmpty, reason: '$bad');
    }
    expect(picked(jsonEncode({...one, 'quote': '字' * 17000})), isEmpty, reason: 'over 48 KB');
    expect(PageEvent.of('readerPicked', {'id': 'r1', 'picked': 'null'}), isNull);
  });
}
