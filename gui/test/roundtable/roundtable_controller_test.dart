import 'dart:convert';
import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_link.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/chat/chat_source.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/roundtable/roundtable_controller.dart';
import 'package:rapp/roundtable/roundtable_scene.dart';

import '../canvas/fake_canvas.dart';
import 'fake_rt.dart';

RoundtableController rig(FakeChat chat, FakeRtLink link, FakePane pane, {String? Function(String)? callOf}) => RoundtableController(
      source: chat,
      metrics: () async => const MetricBoard(),
      link: link,
      pane: pane,
      me: 'mac1',
      theme: () => const {'bg': '#000'},
      callOf: callOf ?? (_) => null,
      words: () => lookupChatL10n(const Locale('zh')),
      clock: () => DateTime.fromMillisecondsSinceEpoch(1000 * 1000),
    );

Map seatOf(Map<String, Object?>? scene, String key) =>
    ((((scene!['nodes'] as List).singleWhere((n) => ((n as Map)['rapp'] as Map?)?['key'] == key) as Map)['rapp']) as Map)['seat'] as Map;

void main() {
  test('the_round_table_files_on_this_computer_win_over_the_built_in_source', () async {
    final chat = FakeChat([hostJson('a', 0, name: '阿树')]);
    final link = FakeRtLink();
    var now = DateTime.fromMillisecondsSinceEpoch(1000 * 1000);
    final c = RoundtableController(
      source: chat,
      metrics: () async => const MetricBoard(),
      link: link,
      pane: FakePane(() => Duration.zero),
      me: 'mac1',
      theme: () => const {'bg': '#000'},
      words: () => lookupChatL10n(const Locale('zh')),
      clock: () => now,
    );
    // No ~roundtable here: the built-in source.
    await c.round();
    expect((link.bundles.last['source'] as Map)['text'], rtSourceText);
    // The person changed it: drawn from theirs once it is looked at again, with no new Hosts.
    final mine = {
      'source': {'path': rtLocalFile, 'text': '{"nodes":[],"edges":[]}'},
      'templates': <String, Object?>{},
      'files': <String, Object?>{},
    };
    link.filesReply = FilesReply('d1', mine);
    await c.round();
    expect(link.bundles, hasLength(1), reason: 'looked at again only every 15 s');
    now = now.add(RoundtableController.filesEvery);
    await c.round();
    expect(link.bundles.last, mine);
    // Unchanged: asked with its digest, nothing derived again.
    link.filesReply = const FilesReply('d1', null);
    now = now.add(RoundtableController.filesEvery);
    await c.round();
    expect(link.filesAsked.last, 'd1');
    expect(link.bundles, hasLength(2));
    c.dispose();
  });

  test('a round derives the records once and puts rapp.seat on', () async {
    final chat = FakeChat([hostJson('a', 0, name: '阿树'), hostJson('b', 1, name: '阿远', status: 'news')]);
    final link = FakeRtLink();
    final pane = FakePane(() => Duration.zero);
    final c = rig(chat, link, pane, callOf: (d) => d == 'a' ? '峻哥' : null);
    await c.round();
    expect(link.derives, hasLength(1));
    final recs = link.derives.single;
    expect([for (final r in recs) r['id']], ['seat:a', 'seat:b', 'me', 'summary']);
    expect(recs.singleWhere((r) => r['id'] == 'me')['title'], '峻哥');
    expect(recs.singleWhere((r) => r['id'] == 'summary')['title'], '1 位有话说');
    expect(seatOf(c.shown, 'seat:b')['strong'], isTrue);
    // Nothing goes to the page before it is ready; then the whole scene.
    expect(pane.sets, isEmpty);
    pane.emit(const CanvasReady());
    await Future<void>.delayed(Duration.zero);
    expect(pane.sets, hasLength(1));
    expect(pane.sets.single.opts.drag, isFalse);
    // The same Hosts: no derive again, and no patch.
    await c.round();
    expect(link.derives, hasLength(1));
    expect(pane.patches, isEmpty);
    // Holding one dims the others: a patch, no derive.
    c.holding = 'a';
    await Future<void>.delayed(Duration.zero);
    await Future<void>.delayed(Duration.zero);
    expect(link.derives, hasLength(1));
    expect(pane.patches, hasLength(1));
    expect(seatOf(c.shown, 'seat:b')['dim'], isTrue);
    expect(seatOf(c.shown, 'seat:a').containsKey('dim'), isFalse);
    c.dispose();
  });

  test('a round that fails keeps what the last one drew', () async {
    final chat = FakeChat([hostJson('a', 0, name: '阿树')]);
    final link = FakeRtLink();
    final c = rig(chat, link, FakePane(() => Duration.zero));
    await c.round();
    final shown = c.shown;
    chat.fail = ChatException('offline');
    await c.round();
    expect(c.board?.hosts.single.name, '阿树');
    expect(jsonEncode(c.shown), jsonEncode(shown));
    expect(c.error, isNull, reason: 'something came before');
    chat.fail = null;
    chat.hosts = [hostJson('a', 0, name: '阿树'), hostJson('b', 1)];
    link.failDerive = true;
    await c.round();
    expect(jsonEncode(c.shown!['nodes']), jsonEncode(shown!['nodes']), reason: 'a derive that fails keeps the last scene');
    link.failDerive = false;
    await c.round();
    expect(link.derives.last.where((r) => r['kind'] == 'seat'), hasLength(3));
    c.dispose();
  });

  test('taps and holds come back as keys', () async {
    final c = rig(FakeChat([hostJson('a', 0)]), FakeRtLink(), FakePane(() => Duration.zero));
    await c.round();
    final pane = c.pane as FakePane;
    final opened = <String>[];
    final held = <String>[];
    final ended = <CanvasHoldEnded>[];
    c.onOpen = opened.add;
    c.onHold = (k, r) => held.add('$k ${r.x},${r.y}');
    c.onHoldEnd = ended.add;
    pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fk%2Fseat%3Aa'));
    pane.emit(const CanvasDoUrl('rapp-do:open?node=rt%2Fk%2Fsummary'));
    pane.emit(const CanvasDoUrl('rapp-do:hold?node=rt%2Fk%2Fseat%3Aa&x=10&y=20&width=220&height=216'));
    pane.emit(const CanvasHoldEnded(x: 30, y: 40));
    await Future<void>.delayed(Duration.zero);
    expect(opened, ['seat:a', 'summary']);
    expect(held, ['seat:a 10,20']);
    expect(ended, [const CanvasHoldEnded(x: 30, y: 40)]);
    expect(rtSeatDevice(opened.first), 'a');
    c.dispose();
  });
}
