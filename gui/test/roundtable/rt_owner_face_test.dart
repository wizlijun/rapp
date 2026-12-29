// The owner's picture in their seat at the round table (owner-face spec 2026-12-29 §4): the seat names it, the page is
// given it once with the Hosts' avatars; none, the seat has the initial only.
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/widgets.dart' show Locale;
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/roundtable/roundtable_controller.dart';
import 'package:rapp/roundtable/roundtable_scene.dart';
import 'package:rapp/roundtable/rt_avatars.dart';
import 'package:rapp/state/owner_face_doc.dart';

import '../canvas/fake_canvas.dart';
import 'fake_rt.dart';

final w = lookupChatL10n(const Locale('zh'));
final png = Uint8List.fromList([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3]);

Map<String, Object?> table() => {
      'nodes': [
        {'id': 'rt/k/seat:a', 'type': 'text', 'x': 0, 'y': 0, 'width': 220, 'height': 216, 'rapp': {'v': 1, 'role': 'card', 'key': 'seat:a'}},
        {'id': 'rt/k/me', 'type': 'text', 'x': 640, 'y': 900, 'width': 220, 'height': 216, 'rapp': {'v': 1, 'role': 'card', 'key': 'me'}},
      ],
    };

Map seatIn(Map<String, Object?>? scene, String key) =>
    (((scene!['nodes'] as List).singleWhere((n) => (n as Map)['rapp']['key'] == key) as Map)['rapp'] as Map)['seat'] as Map;

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('rt_owner_face'));
  tearDown(() => tmp.deleteSync(recursive: true));

  test("the owner's seat names the picture and keeps the initial under it; none, the initial only", () {
    final b = ChatBoard.fromJson({'hosts': [hostJson('a', 0)]});
    final now = DateTime(2026, 12, 29);
    final none = rtWithSeats(table(), w: w, board: b, metrics: const MetricBoard(), call: '峻哥', now: now);
    expect(seatIn(none, 'me').containsKey('avatar'), isFalse);
    expect(seatIn(none, 'me')['initial'], '峻');
    final pic = (key: 'avatar:me:1', answer: const <String, Object?>{'type': 'image/png', 'data': 'QQ=='}, photo: true);
    final some = rtWithSeats(table(), w: w, board: b, metrics: const MetricBoard(), call: '峻哥', now: now, owner: pic);
    expect(seatIn(some, 'me')['avatar'], 'avatar:me:1');
    expect(seatIn(some, 'me')['initial'], '峻', reason: 'the page draws it while the picture has not come, or cannot be drawn');
    expect(seatIn(some, 'me').containsKey('photo'), isFalse, reason: 'no mark on the owner\'s seat: no well under one');
    expect(seatIn(some, 'seat:a').containsKey('avatar'), isFalse, reason: 'a Host\'s seat is not given the owner\'s');
  });

  test('the picture for the page: made once per picture, a new key when it changes, none once cleared', () {
    final d = OwnerFaceDoc(deviceDir: () => tmp.path);
    expect(rtOwnerPicture(d), isNull);
    d.set(png);
    final p = rtOwnerPicture(d)!;
    expect(p.key, 'avatar:me:${d.tag}');
    expect(p.answer, {'type': 'image/png', 'data': base64.encode(png)});
    expect(p.photo, isTrue);
    expect(identical(rtOwnerPicture(d), p), isTrue);
    d.set(Uint8List.fromList([...png, 4]));
    expect(rtOwnerPicture(d)!.key, isNot(p.key));
    d.set(null);
    expect(rtOwnerPicture(d), isNull);
  });

  test('the controller gives the page the picture with the avatars, before the set; cleared, the seat names none', () async {
    final chat = FakeChat([hostJson('a', 0, name: '阿树')]);
    final pane = FakePane(() => Duration.zero);
    final d = OwnerFaceDoc(deviceDir: () => tmp.path)..set(png);
    final c = RoundtableController(
      source: chat,
      metrics: () async => const MetricBoard(),
      link: FakeRtLink(),
      pane: pane,
      me: 'mac1',
      theme: () => const {'bg': '#000'},
      ownerFace: () => rtOwnerPicture(d),
      words: () => w,
      clock: () => DateTime.fromMillisecondsSinceEpoch(1000 * 1000),
    );
    await c.round();
    pane.emit(const CanvasReady());
    await Future<void>.delayed(Duration.zero);
    expect(pane.calls, ['patch', 'set']);
    final key = 'avatar:me:${d.tag}';
    expect(pane.patches.single.patch['images'], {key: {'type': 'image/png', 'data': base64.encode(png)}});
    expect(seatIn(pane.sets.single.scene, 'me')['avatar'], key);
    d.set(null);
    c.refresh();
    await Future<void>.delayed(Duration.zero);
    await Future<void>.delayed(Duration.zero);
    expect(pane.calls, ['patch', 'set', 'patch']);
    expect(pane.patches.last.patch.containsKey('images'), isFalse);
    expect(seatIn(c.shown!, 'me').containsKey('avatar'), isFalse);
    c.dispose();
  });
}
