// 你的头像 as a synced document (owner-face spec 2026-12-29): kept on this device as {"at", "doc"} where the service reads it,
// the one set later wins a merge; the picture made a square PNG of 256 px, smaller until it is 64 KB or less.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/state/owner_face_doc.dart';

/// A [w]×[h] PNG: one colour, or (noisy) every pixel another, which a PNG cannot make small.
Future<Uint8List> picture(int w, int h, {bool noisy = false}) async {
  final px = Uint8List(w * h * 4);
  final r = math.Random(7);
  for (var i = 0; i < px.length; i += 4) {
    px[i] = noisy ? r.nextInt(256) : 200;
    px[i + 1] = noisy ? r.nextInt(256) : 120;
    px[i + 2] = noisy ? r.nextInt(256) : 60;
    px[i + 3] = 255;
  }
  final done = Completer<ui.Image>();
  ui.decodeImageFromPixels(px, w, h, ui.PixelFormat.rgba8888, done.complete);
  final img = await done.future;
  final data = await img.toByteData(format: ui.ImageByteFormat.png);
  img.dispose();
  return data!.buffer.asUint8List();
}

Future<(int, int)> sizeOf(Uint8List png) async {
  final codec = await ui.instantiateImageCodec(png);
  final f = await codec.getNextFrame();
  final s = (f.image.width, f.image.height);
  f.image.dispose();
  codec.dispose();
  return s;
}

void main() {
  late Directory tmp;
  var now = DateTime(2026, 12, 29, 10);
  setUp(() {
    tmp = Directory.systemTemp.createTempSync('owner_face');
    now = DateTime(2026, 12, 29, 10);
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  OwnerFaceDoc doc([String name = 'a']) => OwnerFaceDoc(deviceDir: () => '${tmp.path}/$name', clock: () => now);
  final png = Uint8List.fromList([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3]);

  test('a picture set survives a restart, in the file the service reads; cleared is a change too', () {
    final d = doc();
    expect((d.bytes, d.tag, d.at), (null, null, 0));
    var changes = 0, told = 0;
    d.onChange = () => changes++;
    d.addListener(() => told++);
    d.set(png);
    expect(d.bytes, png);
    expect(d.tag, isNotNull);
    expect(d.at, now.millisecondsSinceEpoch);
    d.set(Uint8List.fromList(png));
    expect((changes, told), (1, 1), reason: 'the same picture again is no change');
    final file = jsonDecode(File('${tmp.path}/a/owner-face.json').readAsStringSync()) as Map;
    expect(file['at'], now.millisecondsSinceEpoch);
    expect(file['doc'], {'mime': 'image/png', 'data': base64.encode(png), 'set': now.millisecondsSinceEpoch});
    final again = doc();
    expect(again.bytes, png);
    expect(again.tag, d.tag);
    now = now.add(const Duration(minutes: 1));
    again.set(null);
    expect(again.bytes, isNull);
    expect(doc().bytes, isNull);
    expect((jsonDecode(File('${tmp.path}/a/owner-face.json').readAsStringSync()) as Map)['doc'],
        {'mime': null, 'data': null, 'set': now.millisecondsSinceEpoch});
  });

  test('over 64 KB is refused, and one read over it is no picture', () {
    final d = doc();
    expect(() => d.set(Uint8List(ownerFaceMax + 1)), throwsArgumentError);
    expect(d.bytes, isNull);
    Directory('${tmp.path}/b').createSync();
    File('${tmp.path}/b/owner-face.json').writeAsStringSync(jsonEncode({'at': 5, 'doc': {'data': base64.encode(Uint8List(ownerFaceMax + 1)), 'set': 5}}));
    expect(doc('b').bytes, isNull);
    File('${tmp.path}/b/owner-face.json').writeAsStringSync(jsonEncode({'at': 5, 'doc': {'data': 'not base64!', 'set': 5}}));
    expect(doc('b').bytes, isNull);
  });

  test('a merge keeps the one set later; adopt takes it whole and tells the page', () {
    final a = doc('a')..set(png);
    final b = doc('b')..set(png);
    now = now.add(const Duration(minutes: 1));
    b.set(null);
    expect(a.merge(a.data, b.data, first: true), b.data);
    expect(a.merge(b.data, a.data, first: false), b.data);
    expect(a.merge(a.data, 'junk', first: false), a.data);
    expect(a.merge('junk', a.data, first: false), a.data);
    var told = 0;
    a.addListener(() => told++);
    a.adopt(99, b.data);
    expect((a.bytes, a.at, told), (null, 99, 1));
    expect(doc('a').bytes, isNull, reason: 'written');
    expect(a.readable({'data': null}), isTrue);
    expect(a.readable({'data': 3}), isFalse);
    expect(a.readable(null), isFalse);
  });

  test('a picture is cut to its middle square and made 256 px', () async {
    final out = await ownerFacePng(await picture(600, 400));
    expect(await sizeOf(out), (ownerFaceSide, ownerFaceSide));
    expect(out.length, lessThanOrEqualTo(ownerFaceMax));
    // Never made bigger than it is.
    expect(await sizeOf(await ownerFacePng(await picture(90, 120))), (90, 90));
  });

  test('one too busy for 64 KB at 256 px is made smaller until it fits', () async {
    final out = await ownerFacePng(await picture(512, 512, noisy: true));
    final (w, h) = await sizeOf(out);
    expect(w, h);
    expect(w, lessThan(ownerFaceSide));
    expect(ownerFaceSides, contains(w));
    expect(out.length, lessThanOrEqualTo(ownerFaceMax));
  });

  test('what is no picture says so', () async {
    await expectLater(ownerFacePng(Uint8List.fromList(utf8.encode('hello'))), throwsFormatException);
  });

  test('a file is read as it is; HEIC is turned into a PNG on macOS only', () async {
    final f = File('${tmp.path}/x.jpg')..writeAsBytesSync([1, 2, 3]);
    expect(await ownerFaceRead(f.path), [1, 2, 3]);
    final h = File('${tmp.path}/x.HEIC')..writeAsBytesSync([4, 5]);
    expect(await ownerFaceRead(h.path, mac: false), [4, 5]);
    // sips cannot read it: what was read is given, the decoder then says it is no picture.
    if (Platform.isMacOS) expect(await ownerFaceRead(h.path, mac: true), [4, 5]);
  });
}
