// 盘点 (session history part 3): tiers, their order, and the words for time and for a record's lines.
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/ui/inventory_model.dart';

void main() {
  test('tierOf', () {
    expect(tierOf('blocked'), Tier.waiting);
    expect(tierOf('error'), Tier.fault);
    expect(tierOf('done'), Tier.done);
    expect(tierOf('working'), Tier.working);
    expect([tierOf('idle'), tierOf(null), tierOf('x')], [Tier.idle, Tier.idle, Tier.idle]);
  });

  test('tierLabel', () {
    expect(Tier.values.map(tierLabel), ['等你', '出错', '做完', '在干活', '空闲']);
  });

  test('byTier keeps the tier order, newest first within one, and leaves empty tiers out', () {
    final items = [
      ('w', 'working', 50),
      ('d1', 'done', 100),
      ('i', null, 10),
      ('d2', 'done', 200),
      ('b', 'blocked', 5),
      ('x', 'idle', 10),
    ];
    final got = byTier(items, stateOf: (x) => x.$2, startedOf: (x) => x.$3);
    expect(got.map((g) => g.tier), [Tier.waiting, Tier.done, Tier.working, Tier.idle]);
    expect([for (final g in got) g.items.map((x) => x.$1).toList()], [
      ['b'],
      ['d2', 'd1'],
      ['w'],
      ['i', 'x'], // the same started: as they came
    ]);
    expect(byTier(<int>[], stateOf: (_) => null, startedOf: (_) => 0), isEmpty);
  });

  test('spanWords', () {
    expect(spanWords(59), '不到 1 分钟');
    expect(spanWords(60), '1 分钟');
    expect(spanWords(3599), '59 分钟');
    expect(spanWords(3600), '1 小时');
    expect(spanWords(86399), '23 小时');
    expect(spanWords(86400), '1 天');
    expect(spanWords(-5), '不到 1 分钟');
  });

  test('openForWords', () {
    expect(openForWords(1000, 400), '开了 10 分钟');
    expect(openForWords(1000, 0), '');
  });

  test('howWord', () {
    expect(['parked', 'ended', 'exited', 'signal', null].map(howWord), ['收起', '结束', '退出', '断开', '断开']);
  });

  test('endedWords', () {
    expect(endedWords(20000, const TermEnded('k', 'n', how: 'parked', at: 20000 - 3 * 3600 - 5)), '3 小时前收起');
    expect(endedWords(100, const TermEnded('k', 'n', at: 50)), '不到 1 分钟前断开');
    // No end time: no time either (not 1970).
    expect(endedWords(1800000000, const TermEnded('k', 'n', how: 'parked')), '收起');
  });

  test('recordLine', () {
    final at = DateTime(2026, 12, 3, 4, 5, 6).millisecondsSinceEpoch ~/ 1000;
    String? head(Map<String, dynamic> l) => recordLine({'at': at, ...l})?.head;
    expect(head({'t': 'open'}), '12-03 04:05:06 打开');
    expect(head({'t': 'resume'}), '12-03 04:05:06 接回');
    expect(head({'t': 'resume', 'convo': 'id'}), '12-03 04:05:06 接回');
    expect(head({'t': 'resume', 'convo': 'latest'}), '12-03 04:05:06 接回（最近一次对话）');
    expect(head({'t': 'in', 'src': 'text', 'text': '修崩溃'}), '12-03 04:05:06 说：修崩溃');
    expect(head({'t': 'in', 'src': 'text', 'text': '修崩溃', 'cut': true}), '12-03 04:05:06 说：修崩溃…');
    expect(head({'t': 'in', 'src': 'cmd', 'text': 'ls -l'}), '12-03 04:05:06 命令：ls -l');
    expect(head({'t': 'in', 'src': 'cmd'}), '12-03 04:05:06 有一条命令没记');
    expect(head({'t': 'in', 'src': 'keys'}), '12-03 04:05:06 有键盘输入');
    expect(head({'t': 'prog', 'prog': 'vim'}), '12-03 04:05:06 程序：vim');
    expect(head({'t': 'end', 'how': 'parked'}), '12-03 04:05:06 收起');
    expect(head({'t': 'end', 'how': 'ended'}), '12-03 04:05:06 结束');
    expect(head({'t': 'end', 'how': 'exited'}), '12-03 04:05:06 退出');
    expect(head({'t': 'end', 'how': 'signal'}), '12-03 04:05:06 断开');
    expect(head({'t': 'lost', 'n': 3}), '12-03 04:05:06 丢了 3 条');
    expect(head({'t': 'full'}), '12-03 04:05:06 记录满了，之后只记接回和结束');
    final stop = recordLine({'t': 'stop', 'at': at, 'state': 'done', 'seq': 7, 'text': 'make\nok'})!;
    expect((stop.head, stop.body), ('12-03 04:05:06 停下：做完', 'make\nok'));
    expect(recordLine({'t': 'stop', 'at': at, 'state': 'blocked', 'kind': 'question'})!.head, '12-03 04:05:06 停下：等你');
    expect(recordLine({'t': 'open', 'at': at})!.body, isNull);
    expect(recordLine({'t': 'nope', 'at': at}), isNull);
    expect(recordLine({'at': at}), isNull);
    // A line without a time: its words alone.
    expect(recordLine({'t': 'open'})!.head, '打开');
    expect(recordLine({'t': 'open', 'at': 0})!.head, '打开');
  });
}
