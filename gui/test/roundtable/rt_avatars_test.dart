// The Hosts' avatars on the round table (round-table spec U4, §5.3; rt-avatar): drawn by the app, the Host's own picture
// or its maze, sent to the page once under a key that changes only with the picture; the small avatars over the table and
// the phone's chat list the same [HostAvatar] as everywhere else.
import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/roundtable/roundtable_controller.dart';
import 'package:rapp/roundtable/roundtable_overlay.dart';
import 'package:rapp/roundtable/roundtable_scene.dart';
import 'package:rapp/roundtable/rt_avatars.dart';
import 'package:rapp/ui/host_avatar.dart';
import 'package:rapp/ui/tokens.dart';

import '../canvas/fake_canvas.dart';
import 'fake_rt.dart';

/// A 1×1 PNG.
const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';

Map<String, dynamic> profile({String? tag = 't1'}) => {
      'name': '森·太一',
      'ledger': false,
      'at': 1,
      'today': <String, dynamic>{},
      'avatar': tag == null ? null : {'tag': tag, 'mime': 'image/png', 'data': png},
    };

/// A PNG's width and height, from its IHDR.
(int, int) pngSize(Uint8List b) {
  final d = ByteData.sublistView(b);
  return (d.getUint32(16), d.getUint32(20));
}

Map seatOf(Map<String, Object?>? scene, String key) =>
    ((((scene!['nodes'] as List).singleWhere((n) => ((n as Map)['rapp'] as Map?)?['key'] == key) as Map)['rapp']) as Map)['seat'] as Map;

Uint8List bytesOf(Map<String, Object?> answer) => base64Decode(answer['data'] as String);

final w = lookupChatL10n(const Locale('zh'));
final t = tokensFor(RappTheme.matrix);

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('picture types by their first bytes', () {
    expect(rtPictureType(base64Decode(png)), 'image/png');
    expect(rtPictureType(Uint8List.fromList([0xff, 0xd8, 0xff, 0xe0, 0, 0])), 'image/jpeg');
    expect(rtPictureType(Uint8List.fromList(utf8.encode('RIFF\x00\x00\x00\x00WEBPVP8 '))), 'image/webp');
    expect(rtPictureType(Uint8List.fromList(utf8.encode('<svg></svg>'))), isNull);
  });

  test('no picture: the maze, the same one for the same id, a PNG of 76 px at 2×', () async {
    final a = await rtDrawAvatar(t, '森', 'mac2', null);
    expect(a.photo, isFalse);
    expect(a.answer['type'], 'image/png');
    expect(pngSize(bytesOf(a.answer)), (152, 152));
    final again = await rtDrawAvatar(t, '别的名字', 'mac2', null);
    expect(again.answer['data'], a.answer['data'], reason: 'the maze is drawn from the id, as HostAvatar\'s');
    final other = await rtDrawAvatar(t, '森', 'win1', null);
    expect(other.answer['data'], isNot(a.answer['data']));
    // Small: a few KB, sent once.
    expect(bytesOf(a.answer).length, lessThan(40 * 1024));
  });

  test('the Host\'s own picture: as it is when small, made smaller when big, the maze when it is no picture', () async {
    final small = await rtDrawAvatar(t, '森', 'mac2', base64Decode(png));
    expect(small.photo, isTrue);
    expect(small.answer, {'type': 'image/png', 'data': png});
    // Past rtAvatarRawMax (bytes after IEND are left alone by the decoder).
    final big = Uint8List.fromList([...base64Decode(png), ...List.filled(rtAvatarRawMax, 0)]);
    final made = await rtDrawAvatar(t, '森', 'mac2', big);
    expect(made.photo, isTrue);
    expect(pngSize(bytesOf(made.answer)), (152, 152));
    expect(bytesOf(made.answer).length, lessThan(rtAvatarRawMax));
    final junk = await rtDrawAvatar(t, '森', 'mac2', Uint8List.fromList(List.filled(rtAvatarRawMax + 1, 7)));
    expect(junk.photo, isFalse);
  });

  test('RtAvatars: drawn once for what it is drawn from; again for a new picture or a new theme', () async {
    var tag = 't1';
    final profiles = HostProfiles((id, _) async => id == 'mac2' ? profile(tag: tag) : profile(tag: null));
    final drawn = <String>[];
    final avatars = RtAvatars(
      profiles: profiles,
      tokens: t,
      themeSig: 'matrix',
      draw: (t, name, id, bytes) async {
        drawn.add('$id ${bytes == null ? 'maze' : 'pic'}');
        return (answer: <String, Object?>{'type': 'image/png', 'data': id}, photo: bytes != null);
      },
    );
    var notified = 0;
    avatars.addListener(() => notified++);
    expect(avatars.of('win1', '小红B'), isNull, reason: 'none before the first is drawn');
    await pumpEventQueue();
    final maze = avatars.of('win1', '小红B')!;
    expect(maze.key, startsWith('avatar:win1:m-'));
    expect(maze.photo, isFalse);
    expect(avatars.of('win1', '小红B')!.key, maze.key);
    expect(drawn, ['win1 maze']);
    expect(notified, 1);
    // Another theme: the maze again, in it.
    avatars.theme(t, 'paper');
    await pumpEventQueue();
    expect(avatars.of('win1', '小红B')!.key, maze.key, reason: 'the old one until the new one is drawn');
    await pumpEventQueue();
    expect(avatars.of('win1', '小红B')!.key, isNot(maze.key));
    // A Host with a picture: the maze until its profile came (it asks), then drawn by its tag.
    expect(avatars.of('mac2', '森·太一'), isNull);
    await pumpEventQueue();
    expect(avatars.of('mac2', '森·太一')!.key, startsWith('avatar:mac2:m-'));
    await pumpEventQueue();
    final pic = avatars.of('mac2', '森·太一')!;
    expect(pic.key, 'avatar:mac2:p-t1');
    expect(pic.photo, isTrue);
    // A new picture (a new tag): a new key.
    tag = 't2';
    await profiles.load('mac2');
    avatars.of('mac2', '森·太一');
    await pumpEventQueue();
    expect(avatars.of('mac2', '森·太一')!.key, 'avatar:mac2:p-t2');
    expect(drawn.where((d) => d.startsWith('mac2')), ['mac2 maze', 'mac2 pic', 'mac2 pic']);
    avatars.dispose();
    profiles.dispose();
  });

  test('RtAvatars: a picture that could not be drawn is not tried again every round', () async {
    final profiles = HostProfiles((id, _) async => profile(tag: null));
    var tries = 0;
    final avatars = RtAvatars(profiles: profiles, tokens: t, themeSig: 'matrix', draw: (t, name, id, bytes) async {
      tries++;
      throw StateError('no gpu');
    });
    avatars.of('a', 'A');
    await pumpEventQueue();
    avatars.of('a', 'A');
    await pumpEventQueue();
    expect(tries, 1);
    expect(avatars.of('a', 'A'), isNull);
    // Another theme: tried again.
    avatars.theme(t, 'paper');
    avatars.of('a', 'A');
    await pumpEventQueue();
    expect(tries, 2);
    avatars.dispose();
    profiles.dispose();
  });

  test('the seat names the avatar; the owner\'s seat keeps its initial', () {
    final b = ChatBoard.fromJson({
      'hosts': [hostJson('a', 0, name: '阿树'), hostJson('b', 1, name: '阿远')],
    });
    final scene = {
      'nodes': [
        for (final k in ['seat:a', 'seat:b', 'me']) {'id': 'rt/k/$k', 'type': 'text', 'rapp': {'v': 1, 'role': 'card', 'key': k}},
      ],
    };
    final out = rtWithSeats(scene,
        w: w,
        board: b,
        metrics: const MetricBoard(),
        call: '东家',
        now: DateTime.fromMillisecondsSinceEpoch(1000 * 1000),
        avatarOf: (h) => h.device == 'a' ? (key: 'avatar:a:p-t', answer: const {}, photo: true) : null);
    Map seat(String k) => (((out['nodes'] as List).singleWhere((n) => (n as Map)['rapp']['key'] == k) as Map)['rapp'] as Map)['seat'] as Map;
    expect(seat('seat:a')['avatar'], 'avatar:a:p-t');
    expect(seat('seat:a')['photo'], isTrue);
    expect(seat('seat:b').containsKey('avatar'), isFalse, reason: 'not drawn yet: the ring and the mark');
    expect(seat('seat:b').containsKey('photo'), isFalse);
    expect(seat('me').containsKey('avatar'), isFalse);
    expect(seat('me')['initial'], '东');
  });

  test('the controller gives the page each avatar once: before the set, then in the patch that names a new one', () async {
    final chat = FakeChat([hostJson('a', 0, name: '阿树'), hostJson('b', 1, name: '阿远')]);
    final pane = FakePane(() => Duration.zero);
    final pics = <String, RtPicture>{'a': (key: 'avatar:a:m-1', answer: const {'type': 'image/png', 'data': 'QQ=='}, photo: false)};
    final c = RoundtableController(
      source: chat,
      metrics: () async => const MetricBoard(),
      link: FakeRtLink(),
      pane: pane,
      me: 'mac1',
      theme: () => const {'bg': '#000'},
      avatarOf: (d, _) => pics[d],
      words: () => w,
      clock: () => DateTime.fromMillisecondsSinceEpoch(1000 * 1000),
    );
    await c.round();
    pane.emit(const CanvasReady());
    await Future<void>.delayed(Duration.zero);
    expect(pane.calls, ['patch', 'set']);
    expect(pane.patches.single.patch['images'], {'avatar:a:m-1': {'type': 'image/png', 'data': 'QQ=='}});
    expect(pane.patches.single.patch.containsKey('upsert'), isFalse);
    expect(seatOf(pane.sets.single.scene, 'seat:a')['avatar'], 'avatar:a:m-1');
    // The same pictures: nothing again.
    await c.round();
    expect(pane.calls, ['patch', 'set']);
    // b's is drawn now, a's changed: one patch with the seats and only the new pictures.
    pics['b'] = (key: 'avatar:b:p-t', answer: const {'type': 'image/jpeg', 'data': 'Qg=='}, photo: true);
    pics['a'] = (key: 'avatar:a:m-2', answer: const {'type': 'image/png', 'data': 'Qw=='}, photo: false);
    c.refresh();
    await Future<void>.delayed(Duration.zero);
    await Future<void>.delayed(Duration.zero);
    expect(pane.calls, ['patch', 'set', 'patch']);
    final p = pane.patches.last.patch;
    expect((p['images'] as Map).keys, unorderedEquals(['avatar:a:m-2', 'avatar:b:p-t']));
    expect(p['upsert'], isNotNull);
    // A page loaded anew has none: all of them again, before the set.
    pane.emit(const CanvasReady());
    await Future<void>.delayed(Duration.zero);
    expect(pane.calls, ['patch', 'set', 'patch', 'patch', 'set']);
    expect((pane.patches.last.patch['images'] as Map).keys, unorderedEquals(['avatar:a:m-2', 'avatar:b:p-t']));
    c.dispose();
  });

  Future<void> showAvatars(WidgetTester tester, HostProfiles profiles, List<ChatHost> hosts) async {
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      builder: (_, child) => HostProfilesScope(profiles: profiles, child: child!),
      home: Scaffold(body: RtNarrowList(hosts: hosts, onOpen: (_) {})),
    ));
    await tester.pump();
    await tester.pump();
  }

  testWidgets('the small avatars: the Host\'s picture, else its maze; as big whatever the state', (tester) async {
    final profiles = HostProfiles((id, _) async => profile(tag: id == 'a' ? 't1' : null));
    final b = ChatBoard.fromJson({
      'hosts': [hostJson('a', 0, name: '阿树', status: 'needs_you'), hostJson('b', 1, name: '阿远')],
    });
    await showAvatars(tester, profiles, b.hosts);
    HostAvatar of(String d) => tester.widget<HostAvatar>(find.descendant(of: find.byKey(Key('rt-avatar-$d')), matching: find.byType(HostAvatar)));
    expect(of('a').bytes, isNotNull);
    expect(of('a').id, 'a');
    expect(find.descendant(of: find.byKey(const Key('rt-avatar-a')), matching: find.byType(Image)), findsOneWidget);
    expect(of('b').bytes, isNull, reason: 'no picture: the maze');
    expect(find.descendant(of: find.byKey(const Key('rt-avatar-b')), matching: find.byType(Image)), findsNothing);
    // No first letter any more.
    expect(find.text('阿'), findsNothing);
    expect(of('a').size, of('b').size);
    expect(tester.getSize(find.byKey(const Key('rt-avatar-a'))), tester.getSize(find.byKey(const Key('rt-avatar-b'))));
    profiles.dispose();
  });
}
