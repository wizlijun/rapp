import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_copy.dart';

void main() {
  test('the signature tells contents apart, and is the same for the same', () {
    String of(SessionCopy? c) => clipboardSignature(c);
    const a = SessionCopy('text', text: '甲');
    expect(of(a), of(const SessionCopy('text', text: '甲')));
    expect(of(a), isNot(of(const SessionCopy('text', text: '乙'))));
    expect(of(SessionCopy('image', bytes: Uint8List.fromList([1, 2]))),
        isNot(of(SessionCopy('image', bytes: Uint8List.fromList([2, 1])))));
    expect(of(const SessionCopy('files', files: ['/a'])), isNot(of(const SessionCopy('files', files: ['/b']))));
    expect(of(null), isNot(of(a)));
  });
}
