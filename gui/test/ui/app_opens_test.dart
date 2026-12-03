import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/app_opens.dart';

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('app_opens_test'));
  tearDown(() => tmp.deleteSync(recursive: true));

  DateTime at(int s) => DateTime.fromMillisecondsSinceEpoch(s * 1000);

  test('counts and the last time per device; most opened first, then the latest', () {
    final o = AppOpens(dir: () => tmp.path);
    o.note('m1', 'com.x.Mail', 'Mail', at(1));
    o.note('m1', 'com.x.Notes', 'Notes', at(2));
    o.note('m1', 'com.x.Mail', 'Mail', at(3));
    o.note('m1', 'com.x.Pages', 'Pages', at(4));
    o.note('m2', 'com.x.Other', 'Other', at(5));
    expect([for (final a in o.of('m1')) a.app], ['com.x.Mail', 'com.x.Pages', 'com.x.Notes']);
    expect(o.of('m1').first.count, 2);
    expect(o.of('m1').first.last, at(3).millisecondsSinceEpoch);
    expect([for (final a in o.of('m2')) a.app], ['com.x.Other']);
    expect(o.of('m3'), isEmpty);
  });

  test('saved to app-opens.json and read back by a new store', () {
    final o = AppOpens(dir: () => tmp.path);
    o.note('m1', 'com.x.Mail', 'Mail', at(1));
    o.note('m1', 'com.x.Mail', 'Mail', at(2));
    expect(File('${tmp.path}/app-opens.json').existsSync(), isTrue);
    final back = AppOpens(dir: () => tmp.path).of('m1').single;
    expect((back.app, back.name, back.count, back.last), ('com.x.Mail', 'Mail', 2, at(2).millisecondsSinceEpoch));
  });

  test('an id given as the name never replaces a real name', () {
    final o = AppOpens(dir: () => tmp.path);
    o.note('m1', 'com.x.Mail', 'Mail', at(1));
    o.note('m1', 'com.x.Mail', 'com.x.Mail', at(2));
    expect(o.find('m1', 'com.x.Mail')!.name, 'Mail');
    o.note('m1', 'com.x.Mail', 'Mail 2', at(3));
    expect(o.find('m1', 'com.x.Mail')!.name, 'Mail 2');
  });

  test('keeps at most appOpensMax per device, dropping the longest unused', () {
    final o = AppOpens(dir: () => tmp.path);
    for (var i = 0; i <= appOpensMax; i++) {
      o.note('m1', 'a$i', 'A$i', at(i));
    }
    final apps = {for (final a in o.of('m1')) a.app};
    expect(apps, hasLength(appOpensMax));
    expect(apps.contains('a0'), isFalse);
    expect(apps.contains('a$appOpensMax'), isTrue);
  });

  test('forget drops a device; no dir keeps it in memory; a bad file reads as empty', () {
    var dir = null as String?;
    final o = AppOpens(dir: () => dir);
    o.note('m1', 'com.x.Mail', 'Mail', at(1));
    expect(o.of('m1'), hasLength(1));
    expect(tmp.listSync(), isEmpty);
    dir = tmp.path;
    o.note('m1', 'com.x.Mail', 'Mail', at(2));
    expect(jsonDecode(File('${tmp.path}/app-opens.json').readAsStringSync())['m1']['com.x.Mail']['count'], 2);
    o.forget('m1');
    expect(o.of('m1'), isEmpty);
    expect(AppOpens(dir: () => tmp.path).of('m1'), isEmpty);
    File('${tmp.path}/app-opens.json').writeAsStringSync('not json');
    expect(AppOpens(dir: () => tmp.path).of('m1'), isEmpty);
  });
}
