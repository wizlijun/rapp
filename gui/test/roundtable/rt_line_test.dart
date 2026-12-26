// rt-line (round-table spec §5.7, 东家 12-26): how faint a line between two Hosts is by now, what the card a tap on it
// opens says, and where it goes.
import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_link.dart' show CanvasRect;
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/everyone_model.dart';
import 'package:rapp/roundtable/rt_line.dart';

import 'fake_rt.dart';

ChatBoard board(List<Map<String, Object?>> hosts) => ChatBoard.fromJson({'hosts': hosts});

Map<String, Object?> says(String from, String to) => {
      'id': 'rt/l/line:$from:$to',
      'fromNode': 'rt/k/seat:$from',
      'toNode': 'rt/k/seat:$to',
      'rapp': {'v': 1, 'role': 'link', 'record': 'line:$from:$to', 'rel': 'says'},
    };

Map<String, Object?> turn(String device, String name, {String? text, String? from, String? answer, int at = 100, int? answerAt}) => {
      'kind': 'turn',
      'at': at,
      'device': device,
      'name': name,
      'who': {'kind': 'term'},
      'text': ?text,
      if (from != null) 'from_host': {'name': from},
      if (answer != null) 'answer': {'text': answer, 'at': answerAt ?? at + 5},
    };

void main() {
  group('fade', () {
    test('as dark as now when just sent, half at 5 minutes, none at 10', () {
      expect(rtLineFade(1000, 1000), 1);
      expect(rtLineFade(1000, 1000 + 5 * 60), closeTo(.5, 1e-9));
      expect(rtLineFade(1000, 1000 + 10 * 60), 0);
      expect(rtLineFade(1000, 1000 + 11 * 60), 0);
      expect(rtLineFade(1000, 1000 + 60), closeTo(.9, 1e-9));
    });

    test('a time a little ahead of this clock is just now', () {
      expect(rtLineFade(1030, 1000), 1);
    });

    test('each line on the scene gets its fade, from when its words were sent', () {
      final b = board([
        hostJson('a', 0, name: '小布'),
        hostJson('b', 1, name: '老布', fromHost: {'device': 'a', 'name': '小布', 'at': 1000}),
        hostJson('c', 2, name: '阿树', fromHost: {'device': 'a', 'name': '小布', 'at': 1000 + 300}),
      ]);
      final scene = <String, Object?>{'nodes': const [], 'edges': [says('a', 'b'), says('a', 'c'), {'id': 'x', 'fromNode': 'p', 'toNode': 'q'}]};
      final out = rtWithLines(scene, board: b, now: 1000 + 300, on: 'line:a:c');
      final edges = (out['edges'] as List).cast<Map>();
      expect((edges[0]['rapp'] as Map)['fade'], .5);
      expect((edges[0]['rapp'] as Map).containsKey('on'), isFalse);
      expect((edges[1]['rapp'] as Map)['fade'], 1, reason: 'a new line: dark again');
      expect((edges[1]['rapp'] as Map)['on'], isTrue, reason: 'its card is open');
      expect(edges[2], {'id': 'x', 'fromNode': 'p', 'toNode': 'q'}, reason: 'not a line between Hosts');
      expect((scene['edges'] as List).first, says('a', 'b'), reason: 'the scene given is not changed');
    });

    test('two decimals: a round 3 s later is a small step, not a new number every time', () {
      final b = board([hostJson('a', 0), hostJson('b', 1, fromHost: {'device': 'a', 'at': 1000})]);
      final s = <String, Object?>{'edges': [says('a', 'b')]};
      double f(int now) => ((rtWithLines(s, board: b, now: now)['edges'] as List).first['rapp'] as Map)['fade'] as double;
      expect(f(1001), 1);
      expect(f(1000 + 597), .01);
    });

    test('a line key holds device ids with colons', () {
      expect(rtLinePair('line:m:1:m:2', ['m:1', 'm:2']), ('m:1', 'm:2'));
      expect(rtLinePair('line:a:b', ['a']), isNull);
      expect(rtLinePair('seat:a', ['a', 'b']), isNull);
    });
  });

  group('short words', () {
    test('the source is taken off', () {
      expect(rtLineShort('帮看一下 relay 的日志（来自 mac2 host #250068177/term:pty:1796734500T00）'), '帮看一下 relay 的日志');
      expect(rtLineShort('核一下（来自 Xiaobu 小布 ‹密钥›）'), '核一下');
      expect(rtLineShort('x（来自本机命令行，不用回话）'), 'x');
      expect(rtLineShort('look (from Mac mini #12/term:pty:3)'), 'look');
    });

    test('task ids, terminals and paths are taken off; a /command and a web address stay', () {
      expect(rtLineShort('task_id: bx3k9q2 跑完了'), '跑完了');
      expect(rtLineShort('看 /Users/bruce/git/rapp/docs/a.md 第三节'), '看第三节', reason: 'no space left between two Chinese words');
      expect(rtLineShort('帮看一下 /Users/bruce/git/rapp 里 relay 的日志'), '帮看一下里 relay 的日志');
      expect(rtLineShort('改了 gui/lib/x.dart，你看看'), '改了，你看看');
      expect(rtLineShort('先 /compact 再说'), '先 /compact 再说');
      expect(rtLineShort('见 https://rapp.example/a/b'), '见 https://rapp.example/a/b');
      expect(rtLineShort('在 term:pty:1796734500T00 里'), '在里');
    });

    test('one line', () {
      expect(rtLineShort('第一行\n\n第二行\t  完'), '第一行第二行完');
      expect(rtLineShort('换掉了。\n今晚再看'), '换掉了。今晚再看');
      expect(rtLineShort('line one\nline two'), 'line one line two');
    });

    test('about 20 Chinese characters or 40 letters, then …', () {
      final zh = '这是一句非常长的中文话用来看看卡片上到底能放下多少个字才会被截断';
      final cut = rtLineShort(zh);
      expect(cut.endsWith('…'), isTrue);
      expect(cut.length, 20, reason: '19 characters and …');
      expect(rtLineShort('二十个字以内的话不截'), '二十个字以内的话不截');
      final en = 'Please check the relay logs from last night and tell me what broke';
      final e = rtLineShort(en);
      expect(e, 'Please check the relay logs from last n…', reason: '39 letters and …');
      expect(e.length, lessThanOrEqualTo(40));
      expect(rtLineShort('x' * 40), 'x' * 40);
    });
  });

  group('rows', () {
    test('one line not answered yet: 「小布 → 老布：…」', () {
      final g = Everyone.fromJson({
        'rows': [turn('b', '老布', text: '帮看一下 relay 的日志（来自 小布 #300000001/term:pty:1）', from: '小布')],
      });
      final rows = rtLineRows(g, ('a', 'b'));
      expect(rows, hasLength(1));
      expect(rows.single.name, '小布');
      expect(rows.single.device, 'a');
      expect(rows.single.to, 'b');
      expect(rows.single.toName, '老布');
      expect(rows.single.text, '帮看一下 relay 的日志');
    });

    test('answered: two rows, the question and the answer', () {
      final g = Everyone.fromJson({
        'rows': [
          turn('b', '老布', text: '旧的那句', from: '小布', at: 10),
          turn('b', '老布', text: '日志看了吗？', from: '小布', answer: '看了，是证书过期，已经换掉了，今晚再看一遍有没有报错', at: 100),
        ],
      });
      final rows = rtLineRows(g, ('a', 'b'), nameOf: (d) => {'a': '小布', 'b': '老布'}[d]);
      expect(rows.map((r) => (r.name, r.text, r.to)), [
        ('小布', '日志看了吗？', null),
        ('老布', '看了，是证书过期，已经换掉了，今晚再看…', null),
      ]);
    });

    test('the latest, whoever said it', () {
      final g = Everyone.fromJson({
        'rows': [
          turn('b', '老布', text: '你好', from: '小布', at: 10, answer: '好', answerAt: 20),
          turn('a', '小布', text: '换我问你', from: '老布', at: 50),
        ],
      });
      final rows = rtLineRows(g, ('a', 'b'));
      expect(rows.single.name, '老布');
      expect(rows.single.toName, '小布');
      expect(rows.single.text, '换我问你');
    });

    test('nothing between them: no rows', () {
      expect(rtLineRows(const Everyone(), ('a', 'b')), isEmpty);
      final g = Everyone.fromJson({'rows': [turn('b', '老布', text: '（来自 小布 #1/term:pty:1）', from: '小布')]});
      expect(rtLineRows(g, ('a', 'b')), isEmpty, reason: 'nothing left once cleaned');
    });
  });

  group('where the card goes', () {
    const size = Size(1000, 700), card = Size(300, 100);
    test('under the point tapped, its middle over it', () {
      final p = rtLineCardSpot(at: const CanvasRect(500, 300, 0, 0), pair: ('a', 'b'), size: size, card: card)!;
      expect(p, const Offset(350, 312));
    });
    test('above it near the bottom, inside the window at the sides', () {
      final p = rtLineCardSpot(at: const CanvasRect(20, 650, 0, 0), pair: ('a', 'b'), size: size, card: card)!;
      expect(p, const Offset(12, 538));
    });
    test('the page did not say where: between the two seats; neither known: none', () {
      expect(rtLineCardSpot(pair: ('a', 'b'), size: size, card: card), isNull);
    });
  });
}
