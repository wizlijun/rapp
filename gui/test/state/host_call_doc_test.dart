import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/state/host_call_doc.dart';

void main() {
  late Directory tmp;
  var now = DateTime(2026, 12, 11, 10);
  setUp(() {
    tmp = Directory.systemTemp.createTempSync('host_call');
    now = DateTime(2026, 12, 11, 10);
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  HostCallDoc doc([String name = 'a']) => HostCallDoc(deviceDir: () => '${tmp.path}/$name', clock: () => now);

  test('the call set last survives a restart; the same one again is no change', () {
    final d = doc();
    expect((d.call, d.at), (null, 0));
    var changes = 0;
    d.onChange = () => changes++;
    d.set(' 峻哥 ');
    expect(d.call, '峻哥');
    expect(d.at, now.millisecondsSinceEpoch);
    d.set('峻哥');
    expect(changes, 1);
    final again = doc();
    expect((again.call, again.at), ('峻哥', now.millisecondsSinceEpoch));
    // Emptied is a call too: the Host says 东家.
    now = now.add(const Duration(minutes: 1));
    again.set('');
    expect(doc().call, '');
  });

  test('a merge keeps the one set later; adopt takes it whole', () {
    final a = doc('a')..set('峻哥');
    now = now.add(const Duration(minutes: 1));
    final b = doc('b')..set('老板');
    expect(a.merge(a.data, b.data, first: true), b.data);
    expect(a.merge(b.data, a.data, first: false), b.data);
    a.adopt(b.at, b.data);
    expect((a.call, a.at), ('老板', b.at));
    expect(doc('a').call, '老板');
  });

  test('what reads as a call', () {
    final d = doc();
    expect(d.readable({'call': '峻哥', 'set': 1}), isTrue);
    expect(d.readable({'call': null, 'set': 0}), isTrue);
    expect(d.readable({'call': 3}), isFalse);
    expect(d.readable('峻哥'), isFalse);
    Directory('${tmp.path}/b').createSync(recursive: true);
    File('${tmp.path}/b/$hostCallFile').writeAsStringSync('{nope');
    expect(doc('b').call, isNull);
  });
}
