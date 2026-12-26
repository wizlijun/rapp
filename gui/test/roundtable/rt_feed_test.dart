// The bubbles on the round table's desk (rt-feed, 东家 12-26): which turns go up, how they are cut short, the last few
// and the last two hours only, one at a time, at once under reduced motion, on the summary's seat, and a tap on one.
import 'package:fake_async/fake_async.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/chat/everyone_model.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/roundtable/roundtable_controller.dart';
import 'package:rapp/roundtable/roundtable_page.dart';
import 'package:rapp/roundtable/roundtable_scene.dart';
import 'package:rapp/roundtable/rt_feed.dart';
import 'package:rapp/ui/tokens.dart';

import '../canvas/fake_canvas.dart';
import 'fake_rt.dart';

final w = lookupChatL10n(const Locale('zh'));

/// Now, Unix seconds.
const now = 1798250000;

Map<String, Object?> turn(String device, String name, int at, Map<String, Object?> who,
        {String? text, String? answer, int? answerAt, Map<String, Object?>? fromHost}) =>
    {
      'kind': 'turn',
      'at': at,
      'device': device,
      'device_name': '$device-机',
      'name': name,
      'who': who,
      'text': text,
      'answer': answer == null ? null : {'text': answer, 'at': answerAt ?? at + 5},
      'from_host': ?fromHost,
    };

const me = {'kind': 'me'};
const keys = {'kind': 'keys'};
Map<String, Object?> by(String device, String name) => {'kind': 'term', 'device': device, 'label': '$device-机 $name', 'num': 'term:pty:$device'};

Everyone log(List<Map<String, Object?>> rows, {String lead = 'm4'}) => Everyone.fromJson({
      'all': true,
      'rows': rows,
      'lead': lead,
      'hosts': [
        {'device': 'm4', 'name': '小布'},
        {'device': 'mac2', 'name': '森·太一'},
        {'device': 'mini', 'name': '老布'},
      ],
    });

List<String> said(List<RtFeedLine> lines) => [for (final l in lines) '${l.owner ? (l.to == null ? '你' : '你→${l.to}') : l.name}:${l.text}'];

void main() {
  group('which turns go up', () {
    test('the owner and the Hosts answering the owner; not Host to Host, crews, patrols, the Host itself, notes', () {
      final (lines, _) = rtFeedPick(
          log([
            turn('m4', '小布', now - 600, me, text: '报到', answer: '一', answerAt: now - 590),
            turn('mac2', '森·太一', now - 580, me, text: '你也报到', answer: '二'),
            turn('mini', '老布', now - 9000, by('mac2', '森·太一'), text: '转话', answer: '旧的', fromHost: {'device': 'mac2', 'name': '森·太一'}),
            turn('mac2', '森·太一', now - 500, {'kind': 'term', 'device': null, 'label': '小弟', 'num': 'term:pty:2'}, text: '做完了', answer: '收到'),
            turn('mac2', '森·太一', now - 400, {'kind': 'auto'}, text: '巡检：小弟 x 做完了', answer: '巡检回话'),
            turn('mac2', '森·太一', now - 300, {'kind': 'own'}, answer: '自己的'),
            {'kind': 'note', 'id': 'm4-1', 'at': now - 200, 'device': 'm4', 'name': '小布', 'text': '一条建议'},
          ]),
          now: now);
      expect(said(lines), ['你:报到', '小布:一', '你→森·太一:你也报到', '森·太一:二']);
      expect([for (final l in lines) l.at], [now - 600, now - 590, now - 580, now - 575], reason: 'an answer at its own time');
    });

    test('a Host answering another Host goes up within 10 minutes of what the owner said last (a roll call, a relay)', () {
      final relay = {'device': 'm4', 'name': '小布'};
      final (lines, owner) = rtFeedPick(
          log([
            turn('m4', '小布', now - 1500, me, text: '点名', answer: '一，传给森·太一', answerAt: now - 1490),
            turn('mac2', '森·太一', now - 1480, by('m4', '小布'), text: '轮到你喊二', answer: '二', answerAt: now - 1470, fromHost: relay),
            turn('mini', '老布', now - 1460, by('mac2', '森·太一'), text: '轮到你喊三', answer: '三', answerAt: now - 1450, fromHost: {'device': 'mac2', 'name': '森·太一'}),
            // Eleven minutes after 点名: Host to Host again, a line only.
            turn('mac2', '森·太一', now - 840, by('m4', '小布'), text: '周报好了吗', answer: '好了', answerAt: now - 840, fromHost: relay),
          ]),
          now: now);
      expect(said(lines), ['你:点名', '小布:一，传给森·太一', '森·太一:二', '老布:三'], reason: 'what was asked between Hosts is not shown');
      expect(owner, now - 1500);
      // What the owner said came in a fetch before: it still starts the chain.
      final (later, _) = rtFeedPick(
          log([turn('mini', '老布', now - 100, by('mac2', '森·太一'), text: 'x', answer: '四', answerAt: now - 60, fromHost: relay)]),
          now: now,
          ownerBefore: now - 500);
      expect(said(later), ['老布:四']);
      final (none, _) = rtFeedPick(
          log([turn('mini', '老布', now - 100, by('mac2', '森·太一'), text: 'x', answer: '四', answerAt: now - 60, fromHost: relay)]),
          now: now);
      expect(none, isEmpty, reason: 'the owner said nothing: only the line between seats');
    });

    test('lines a schedule or the maze put in are no owner\'s: they and their answers stay off, and start no chain', () {
      for (final p in rtFeedNoise) {
        expect(rtFeedNoisy('$p 小睡，最多 15 分钟'), isTrue, reason: p);
      }
      expect(rtFeedNoisy('  迷宫：小睡'), isTrue);
      expect(rtFeedNoisy('报到'), isFalse);
      expect(rtFeedNoisy(null), isFalse);
      final (lines, owner) = rtFeedPick(
          log([
            turn('mini', '老布', now - 300, me, text: '迷宫：小睡，最多 15 分钟', answer: '小睡完了'),
            turn('m4', '小布', now - 290, me, text: '到点任务：确认常驻卡', answer: '确认了'),
            turn('m4', '小布', now - 280, me, text: '上线：东家起床了', answer: '收尾了'),
            turn('mac2', '森·太一', now - 200, by('m4', '小布'), text: 'x', answer: '转来的', fromHost: {'device': 'm4', 'name': '小布'}),
          ]),
          now: now);
      expect(lines, isEmpty);
      expect(owner, isNull);
    });

    test('typed in the terminal itself: no words to show, its answer goes up; @名字 names who it went to', () {
      final (lines, _) = rtFeedPick(
          log([
            turn('mac2', '森·太一', now - 100, keys, answer: '好的'),
            turn('mac2', '森·太一', now - 90, me, text: '@森·太一 看下日志', answer: '看了'),
            turn('m4', '小布', now - 80, me, text: '大家好'),
          ]),
          now: now);
      expect(said(lines), ['森·太一:好的', '你→森·太一:看下日志', '森·太一:看了', '你:大家好'],
          reason: 'what the lead takes up is said to everyone');
    });
  });

  group('cut short', () {
    test('no source, task_id, terminal, path, markdown or line break; one line', () {
      expect(rtFeedShort('东家问周报什么时候好。（来自 m4-机 小布 #4/term:pty:4）'), '东家问周报什么时候好。');
      expect(rtFeedShort('x（来自本机命令行，不用回话）'), 'x');
      expect(rtFeedShort('转达（task_id=wx-1798238521-178952）：按你的来'), '转达：按你的来');
      expect(rtFeedShort('**已完成**，见 `crew/rt-feed-report.md`'), '已完成，见');
      expect(rtFeedShort('改了 /Users/bruce/git/rapp/gui/lib/x.dart 和 ~/rapp/a'), '改了 和');
      expect(rtFeedShort('# 标题\n- 一\n- 二\n> 引'), '标题 一 二 引');
      expect(rtFeedShort('看 [规格](https://x.y/z) 第二节'), '看 规格 第二节');
      expect(rtFeedShort('在 term:pty:1797563932T00 里跑'), '在 里跑');
      expect(rtFeedShort('iOS/Android 都过了'), 'iOS/Android 都过了', reason: 'one slash and no file: not a path');
    });

    test('about 24 Chinese characters, 48 Latin ones, then …', () {
      final zh = '一二三四五六七八九十' * 3;
      expect(rtFeedShort(zh), '${zh.substring(0, 23)}…');
      expect(rtFeedShort(zh.substring(0, 24)), zh.substring(0, 24), reason: '24 fit');
      final en = 'abcdefghij' * 6;
      expect(rtFeedShort(en), '${en.substring(0, 47)}…');
      expect(rtFeedShort(en.substring(0, 48)), en.substring(0, 48));
      expect(rtFeedShort('报到 ok'), '报到 ok');
    });
  });

  group('the last few, the last two hours', () {
    test('nothing older than two hours; none at all: the desk is empty', () {
      final (lines, _) = rtFeedPick(
          log([
            turn('m4', '小布', now - 7300, me, text: '早上好', answer: '早', answerAt: now - 7290),
            turn('m4', '小布', now - 7100, me, text: '在吗'),
          ]),
          now: now);
      expect(said(lines), ['你:在吗']);
      final (old, _) = rtFeedPick(log([turn('m4', '小布', now - 7300, me, text: '早上好')]), now: now);
      expect(old, isEmpty);
      final s = rtWithFeed(scene(), const [], w: w, still: false);
      expect(summarySeat(s).containsKey('feed'), isFalse, reason: 'no 「没有消息」');
    });

    test('the first fetch shows the last ones at once, at most rtFeedKeep', () {
      fakeAsync((fa) {
        final f = RtFeed(load: () async => roll(8), clock: () => DateTime.fromMillisecondsSinceEpoch(now * 1000));
        f.take(roll(8));
        expect(f.shown, hasLength(rtFeedKeep));
        expect(f.shown.last.text, '8');
        f.dispose();
      });
    });

    test('a line that grows two hours old goes at the next fetch', () {
      var at = now;
      final f = RtFeed(load: () async => roll(1), clock: () => DateTime.fromMillisecondsSinceEpoch(at * 1000));
      f.take(roll(1));
      expect(f.shown, hasLength(2));
      at = now + rtFeedFor.inSeconds;
      f.take(roll(1));
      expect(f.shown, isEmpty);
      f.dispose();
    });
  });

  group('one at a time', () {
    test('several new ones come in by when each was said, 0.6 s apart', () {
      fakeAsync((fa) {
        final f = RtFeed(load: () async => roll(0), clock: () => DateTime.fromMillisecondsSinceEpoch(now * 1000));
        var told = 0;
        f.addListener(() => told++);
        f.take(roll(1));
        expect(said(f.shown), ['你:报到', '小布:1']);
        f.take(roll(5));
        expect(said(f.shown).last, '森·太一:2', reason: 'the first new one at once');
        fa.elapse(const Duration(milliseconds: 599));
        expect(said(f.shown).last, '森·太一:2');
        fa.elapse(const Duration(milliseconds: 1));
        expect(said(f.shown).last, '老布:3');
        fa.elapse(rtFeedStep * 2);
        expect(said(f.shown).sublist(1), ['小布:1', '森·太一:2', '老布:3', '小布:4', '森·太一:5']);
        fa.elapse(rtFeedStep * 3);
        expect(f.shown, hasLength(6), reason: 'nothing more came');
        // The same again: nothing moves.
        final before = told;
        f.take(roll(5));
        fa.elapse(rtFeedStep);
        expect(told, before);
        f.dispose();
      });
    });

    test('reduced motion: no sliding, what is new is there at once', () {
      fakeAsync((fa) {
        final f = RtFeed(load: () async => roll(0), clock: () => DateTime.fromMillisecondsSinceEpoch(now * 1000), still: () => true);
        f.take(roll(1));
        f.take(roll(5));
        expect(said(f.shown).last, '森·太一:5');
        expect(f.shown, hasLength(6));
        final s = rtWithFeed(scene(), f.shown, w: w, still: true);
        expect((summarySeat(s)['feed'] as Map)['still'], isTrue);
        f.dispose();
      });
    });

    test('fetch asks once a round and keeps going when one fails', () async {
      var asks = 0;
      Object? fail;
      final f = RtFeed(load: () async {
        asks++;
        if (fail != null) throw fail;
        return roll(2);
      }, clock: () => DateTime.fromMillisecondsSinceEpoch(now * 1000));
      await f.fetch();
      expect((asks, f.shown.length), (1, 3));
      fail = StateError('offline');
      await f.fetch();
      expect((asks, f.shown.length), (2, 3), reason: 'what was there stays');
      f.dispose();
    });
  });

  group('on the desk', () {
    test('the summary\'s seat gets the rows: a Host with its avatar and a way in, the owner with 「你」', () {
      final lines = [
        const RtFeedLine(id: 'm4/1/o', at: 1, device: 'm4', name: '小布', text: '报到', owner: true),
        const RtFeedLine(id: 'mac2/2/o', at: 2, device: 'mac2', name: '森·太一', text: '你呢', owner: true, to: '森·太一'),
        const RtFeedLine(id: 'm4/1/a', at: 3, device: 'm4', name: '小布', text: '一'),
        const RtFeedLine(id: 'x/1/a', at: 4, device: 'x', name: 'Ann', text: 'two'),
      ];
      final s = rtWithFeed(scene(), lines, w: w, still: false);
      final feed = summarySeat(s)['feed'] as Map;
      expect(feed['still'], isFalse);
      expect(feed['rows'], [
        {'id': 'm4/1/o', 'me': true, 'name': '你', 'text': '报到'},
        {'id': 'mac2/2/o', 'me': true, 'name': '你 → 森·太一', 'text': '你呢'},
        {'id': 'm4/1/a', 'name': '小布', 'initial': '小', 'avatar': 'av-m4', 'open': 'feed:m4', 'text': '一'},
        {'id': 'x/1/a', 'name': 'Ann', 'initial': 'A', 'open': 'feed:x', 'text': 'two'},
      ]);
      expect(rtFeedDevice('feed:m4'), 'm4');
      expect(rtFeedDevice('seat:m4'), isNull);
      // Of one turn (rt-handle): the Host's chat at it; a device id may hold a colon.
      final one = rtWithFeed(scene(), [const RtFeedLine(id: 'm4/7/a', at: 9, device: 'm4', name: '小布', text: '一', turn: 7)], w: w, still: false);
      expect(((summarySeat(one)['feed'] as Map)['rows'] as List).single['open'], 'feed@7:m4');
      expect((rtFeedDevice('feed@7:m4'), rtFeedTurn('feed@7:m4')), ('m4', 7));
      expect((rtFeedDevice('feed@7:a:b'), rtFeedTurn('feed@7:a:b')), ('a:b', 7));
      expect(rtFeedTurn('feed:m4'), isNull);
      expect(rtFeedTurn('feed@x:m4'), isNull);
      // English and Japanese say 「你」 their way.
      final en = rtWithFeed(scene(), lines.sublist(1, 2), w: lookupChatL10n(const Locale('en')), still: false);
      expect(((summarySeat(en)['feed'] as Map)['rows'] as List).single['name'], 'You → 森·太一');
      final ja = rtWithFeed(scene(), lines.sublist(0, 1), w: lookupChatL10n(const Locale('ja')), still: false);
      expect(((summarySeat(ja)['feed'] as Map)['rows'] as List).single['name'], 'あなた');
      // The rest of the scene is as it was.
      expect(s['nodes'], hasLength((scene()['nodes'] as List).length));
    });

    test('each bubble knows its turn, so a tap opens the chat there (rt-handle)', () {
      final (lines, _) = rtFeedPick(roll(2), now: now);
      expect([for (final l in lines) (l.id, l.device, l.turn)], [
        ('m4/${now - 100}/o', 'm4', now - 100),
        ('m4/${now - 100}/a', 'm4', now - 100),
        ('mac2/${now - 98}/a', 'mac2', now - 98),
      ]);
    });

    test('the controller draws it on the summary and patches it as it moves', () async {
      final chat = FakeChat([hostJson('m4', 0, name: '小布')]);
      final link = FakeRtLink();
      final pane = FakePane(() => Duration.zero);
      var lines = <RtFeedLine>[];
      var rounds = 0;
      final c = RoundtableController(
        source: chat,
        metrics: () async => const MetricBoard(),
        link: link,
        pane: pane,
        me: 'mac1',
        theme: () => const {},
        words: () => w,
        clock: () => DateTime.fromMillisecondsSinceEpoch(1000 * 1000),
        onRound: () => rounds++,
        decorate: (s, w) => rtWithFeed(s, lines, w: w, still: false),
      );
      await c.round();
      expect(rounds, 1, reason: 'asked with the round, no polling of its own');
      expect(summarySeat(c.shown!).containsKey('feed'), isFalse);
      lines = [const RtFeedLine(id: 'm4/1/a', at: 1, device: 'm4', name: '小布', text: '一')];
      c.refresh();
      await pumpEventQueue();
      expect(((summarySeat(c.shown!)['feed'] as Map)['rows'] as List).single['text'], '一');
      c.dispose();
    });
  });

  testWidgets('a tap on a Host\'s bubble opens its chat', (tester) async {
    final chat = FakeChat([hostJson('m4', 0, name: '小布'), hostJson('mac2', 1, name: '森·太一')]);
    final pane = FakePane(() => Duration.zero);
    final c = RoundtableController(
      source: chat,
      metrics: () async => const MetricBoard(),
      link: FakeRtLink(),
      pane: pane,
      me: 'mac1',
      theme: () => const {},
      words: () => w,
      clock: () => DateTime.fromMillisecondsSinceEpoch(1000 * 1000),
    );
    final opened = <String>[];
    final turns = <int?>[];
    await c.round();
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: RoundtableView(
        controller: c,
        source: chat,
        voice: () => null,
        answer: (h, ask, text) async => false,
        actions: (context, h) => null,
        tell: (_) {},
        chatPage: ({key, required source, required device, host, top, onClose, draft, draftWhy, askCard, answer, onTerminal, metrics, queueFirst, hold, turnAt}) {
          opened.add(device);
          turns.add(turnAt);
          return Material(key: Key('chat-$device'), child: Text('chat of $device'));
        },
      ),
    ));
    await tester.pump();
    pane.emit(CanvasDoUrl('rapp-do:open?node=${Uri.encodeComponent('feed:mac2')}'));
    await tester.pumpAndSettle();
    expect(opened.last, 'mac2');
    expect(turns.last, isNull, reason: 'no turn named: the end');
    expect(find.byKey(const Key('chat-mac2')), findsOneWidget);
    // One of its turns (rt-handle): the chat at that turn.
    pane.emit(CanvasDoUrl('rapp-do:open?node=${Uri.encodeComponent('feed@900:m4')}'));
    await tester.pumpAndSettle();
    expect((opened.last, turns.last), ('m4', 900));
    c.dispose();
  });
}

/// The owner's 报到 to the lead, then Hosts answering in turn: [n] answers, 1 s apart.
Everyone roll(int n) {
  const names = [('m4', '小布'), ('mac2', '森·太一'), ('mini', '老布')];
  final relay = {'device': 'm4', 'name': '小布'};
  return log([
    turn('m4', '小布', now - 100, me, text: '报到', answer: n >= 1 ? '1' : null, answerAt: now - 99),
    for (var i = 2; i <= n; i++)
      turn(names[(i - 1) % 3].$1, names[(i - 1) % 3].$2, now - 100 + i, by('m4', '小布'),
          text: '喊 $i', answer: '$i', answerAt: now - 100 + i, fromHost: relay),
  ]);
}

/// A scene as derived: the container, two seats (m4 with its avatar), the owner and the summary, rapp.seat on.
Map<String, Object?> scene() => {
      'nodes': [
        {'id': 'rt', 'type': 'group', 'x': 0, 'y': 0, 'width': 1480, 'height': 1140, 'rapp': {'v': 1, 'role': 'frame', 'template': 'roundtable'}},
        {'id': 'rt/k/seat:m4', 'type': 'text', 'x': 0, 'y': 0, 'width': 220, 'height': 216, 'rapp': {'v': 1, 'key': 'seat:m4', 'seat': {'kind': 'host', 'name': '小布', 'avatar': 'av-m4'}}},
        {'id': 'rt/k/seat:mac2', 'type': 'text', 'x': 900, 'y': 0, 'width': 220, 'height': 216, 'rapp': {'v': 1, 'key': 'seat:mac2', 'seat': {'kind': 'host', 'name': '森·太一'}}},
        {'id': 'rt/k/me', 'type': 'text', 'x': 600, 'y': 900, 'width': 220, 'height': 216, 'rapp': {'v': 1, 'key': 'me', 'seat': {'kind': 'me'}}},
        {'id': 'rt/k/summary', 'type': 'text', 'x': 540, 'y': 540, 'width': 400, 'height': 60, 'rapp': {'v': 1, 'key': 'summary', 'seat': {'kind': 'summary', 'text': '都没事'}}},
      ],
      'edges': <Object?>[],
    };

Map summarySeat(Map<String, Object?> s) =>
    (((s['nodes'] as List).singleWhere((n) => ((n as Map)['rapp'] as Map?)?['key'] == rtSummaryKey) as Map)['rapp'] as Map)['seat'] as Map;
