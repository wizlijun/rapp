import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/state/needs_quiet.dart';

void main() {
  late Directory tmp;
  var now = DateTime(2026, 12, 3, 10);
  setUp(() {
    tmp = Directory.systemTemp.createTempSync('needs_quiet');
    now = DateTime(2026, 12, 3, 10);
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  NeedsQuietDoc doc([String name = 'a']) => NeedsQuietDoc(deviceDir: () => '${tmp.path}/$name', clock: () => now);

  test('ignore and mute survive a restart; a session ignore does not', () {
    final d = doc();
    var changes = 0;
    d.onChange = () => changes++;
    d.ignore('load\nm1\ndisk:/', 1);
    d.mute('dev\nm2');
    d.ignore('sess\nm1/com.x', 0);
    expect(changes, 2);
    expect(d.ignoredRank('sess\nm1/com.x'), 0);
    final again = doc();
    expect(again.ignoredRank('load\nm1\ndisk:/'), 1);
    expect(again.muted('dev\nm2'), isTrue);
    expect(again.ignoredRank('sess\nm1/com.x'), isNull);
    expect(jsonEncode(again.data), isNot(contains('sess')));
  });

  test('restore and clear leave delete marks that win a merge over the older item', () {
    final a = doc('a'), b = doc('b');
    a.ignore('dev\nm1', 0);
    a.mute('dev\nm1');
    b.adopt(a.at, a.data);
    expect(b.muted('dev\nm1'), isTrue);
    now = now.add(const Duration(minutes: 1));
    b.restore('dev\nm1', 'dev\nm1');
    expect((b.ignoredRank('dev\nm1'), b.muted('dev\nm1')), (null, false));
    final merged = NeedsQuietDoc(deviceDir: () => null).merge(a.data, b.data, first: false);
    a.adopt(now.millisecondsSinceEpoch, merged);
    expect((a.ignoredRank('dev\nm1'), a.muted('dev\nm1')), (null, false));
    // Both changed different things: both kept.
    final c = doc('c')..ignore('term\nm1\nt\n3', 0);
    final both = NeedsQuietDoc(deviceDir: () => null).merge(c.data, (doc('d')..mute('ai\nacct')).data, first: false);
    a.adopt(now.millisecondsSinceEpoch, both);
    expect((a.ignoredRank('term\nm1\nt\n3'), a.muted('ai\nacct')), (0, true));
    expect(a.clear('term\nm1\nt\n3'), isTrue);
    expect(a.clear('term\nm1\nt\n3'), isFalse);
  });

  test('gc drops old ignores not present and old delete marks', () {
    final d = doc();
    d.ignore('term\nm1\nt\n3', 0);
    d.ignore('dev\nm9', 0);
    d.clear('dev\nm9');
    expect(d.book.gone.keys, ['i:dev\nm9']);
    now = now.add(const Duration(days: 31));
    d.ignore('load\nm1\ncpu', 1);
    d.gc({'load\nm1\ncpu'});
    expect(d.ignoredSits, ['load\nm1\ncpu']);
    expect(d.book.gone.keys, ['i:term\nm1\nt\n3']);
  });

  test('a bad file reads as empty', () {
    Directory('${tmp.path}/a').createSync(recursive: true);
    File('${tmp.path}/a/$needsQuietFile').writeAsStringSync('{nope');
    expect(doc().ignoredSits, isEmpty);
    expect(NeedsQuietDoc(deviceDir: () => null).readable({'items': {}}), isTrue);
    expect(NeedsQuietDoc(deviceDir: () => null).readable('x'), isFalse);
  });
}
