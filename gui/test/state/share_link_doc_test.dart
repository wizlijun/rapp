import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/state/share_link_doc.dart';

void main() {
  late Directory tmp;
  var now = DateTime(2026, 12, 11, 10);
  setUp(() {
    tmp = Directory.systemTemp.createTempSync('share_link');
    now = DateTime(2026, 12, 11, 10);
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  ShareLinkDoc doc([String name = 'a']) => ShareLinkDoc(localDir: () => '${tmp.path}/$name', clock: () => now);

  test('is not ready without an address and a key, and is 30 天 by default', () {
    final d = doc();
    expect((d.ready, d.expiry), (false, ShareExpiry.d30));
    d.set(base: ' https://s.example/ ', key: 'k', expiry: ShareExpiry.never);
    expect((d.ready, d.base), (true, 'https://s.example'));
    expect(d.payload, {'base': 'https://s.example', 'key': 'k', 'days': 0});
    expect(d.at, now.millisecondsSinceEpoch);
    expect(doc().expiry, ShareExpiry.never, reason: 'read back from local/share-link.json');
    expect(doc().ready, isTrue);
    if (!Platform.isWindows) {
      expect(File('${tmp.path}/a/$shareLinkFile').statSync().modeString(), 'rw-------', reason: 'it holds the key');
    }
    d.set(base: 'https://s.example', key: '', expiry: ShareExpiry.d7);
    expect(d.ready, isFalse);
  });

  test('the later one wins a merge, theirs on a tie; what is not one counts as missing', () {
    final a = doc('a')..set(base: 'https://a', key: 'ka', expiry: ShareExpiry.d7);
    now = now.add(const Duration(minutes: 1));
    final b = doc('b')..set(base: 'https://b', key: 'kb', expiry: ShareExpiry.d90);
    expect(a.merge(a.data, b.data, first: true), b.data);
    expect(a.merge(b.data, a.data, first: false), b.data);
    expect(a.merge(a.data, 'junk', first: true), a.data);
    expect(a.merge(null, b.data, first: true), b.data);
    expect(a.readable({'base': 1, 'key': 'k'}), isFalse);
    expect(a.readable({'base': '', 'key': ''}), isTrue);
  });

  test('the center copy is taken and saved, and not sent back', () {
    final a = doc('a')..set(base: 'https://a', key: 'ka', expiry: ShareExpiry.d7);
    final b = doc('b')..set(base: 'https://b', key: 'kb', expiry: ShareExpiry.d90);
    var changes = 0, told = 0;
    a.onChange = () => changes++;
    a.addListener(() => told++);
    a.adopt(b.at + 5, b.data);
    expect((a.base, a.key, a.expiry, a.at), ('https://b', 'kb', ShareExpiry.d90, b.at + 5));
    expect((changes, told), (0, 1));
    expect(doc('a').base, 'https://b');
  });

  test('the four choices of the spec', () {
    expect([for (final e in ShareExpiry.values) e.label], ['永久', '7 天', '30 天', '90 天']);
    expect([for (final e in ShareExpiry.values) e.days], [0, 7, 30, 90]);
    expect(ShareExpiry.of(5), ShareExpiry.d30);
  });
}
