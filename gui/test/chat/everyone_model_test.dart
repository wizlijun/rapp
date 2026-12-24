import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/everyone_model.dart';

/// 小布 takes unnamed lines; 森·太一 waits for the owner; 森 is a shorter name that 森·太一 begins with.
final _g = Everyone.fromJson({
  'all': true,
  'lead': 'm4',
  'notes': 'ok',
  'hosts': [
    {'device': 'm4', 'name': '小布', 'status': 'idle', 'lead': true},
    {'device': 'mac2', 'name': '森·太一', 'status': 'needs_you', 'ask': {'msg': '发 0.15.240？', 'kind': 'permission', 'seq': 7}},
    {'device': 'mini', 'name': '森', 'status': 'working'},
  ],
  'offline': [{'device': 'air', 'device_name': 'air', 'name': '老布'}],
  'rows': [
    {'kind': 'turn', 'at': 100, 'device': 'm4', 'name': '小布', 'who': {'kind': 'me'}, 'text': '周报什么时候好？', 'answer': {'at': 110, 'text': '我去问小红B。'}},
    {'kind': 'turn', 'at': 120, 'device': 'mini', 'name': '森', 'who': {'kind': 'term', 'label': 'm4 小布'}, 'from_host': {'device': 'm4', 'name': '小布'}, 'text': '东家问周报', 'answer': {'at': 130, 'text': '四点前。'}},
    {'kind': 'note', 'id': 'air-1', 'at': 140, 'device': 'air', 'name': '老布', 'text': '登录那件事也写上'},
    {'kind': 'turn', 'at': 150, 'device': 'mac2', 'name': '森·太一', 'who': {'kind': 'term', 'label': '小弟'}, 'text': '做完了'},
    {'kind': 'weird', 'at': 1},
  ],
});

void main() {
  test('reads_the_group_chat', () {
    expect(_g.lines.length, 4);
    final first = _g.lines[0] as EveryoneTurn;
    expect((first.byOwner, first.inCharge, first.name), (true, true, '小布'));
    final relayed = _g.lines[1] as EveryoneTurn;
    expect((relayed.who, relayed.fromName, relayed.inCharge), (EveryoneWho.host, '小布', false));
    expect(_g.lines[2], isA<EveryoneNote>());
    expect(((_g.lines[3] as EveryoneTurn).who, (_g.lines[3] as EveryoneTurn).fromName), (EveryoneWho.term, '小弟'));
    expect(_g.offline, [('老布', 'air')]);
    expect(_g.waiting.map((h) => h.name), ['森·太一']);
    expect(_g.leadHost?.name, '小布');
    expect(Everyone.fromJson({'notes': 'no_center'}).notes, 'no_center');
    expect(Everyone.fromJson({'pair': ['a', 'b']}).pair, ('a', 'b'));
  });

  test('at_name_routes_to_that_host', () {
    final r = routeOf('@森 看一下 relay 的日志', _g);
    expect((r.host?.device, r.text, r.named), ('mini', '看一下 relay 的日志', true));
    // Said as typed: the Host sees it was named in the group.
    expect(r.sayCmd, {'cmd': 'chat_say', 'device': 'mini', 'text': '@森 看一下 relay 的日志'});
    // The longest name that fits, so 森·太一 is not taken for 森.
    final long = routeOf('＠森·太一：发版前要先跑门禁吗', _g);
    expect((long.host?.device, long.text), ('mac2', '发版前要先跑门禁吗'));
    // It waits for the owner: the line answers it, and is never sent as a new one.
    expect(long.answers?.msg, '发 0.15.240？');
    expect(long.answers?.seq, 7);
    expect(long.sayCmd, isNull);
    // A name that is no Host's goes to nobody, not to the lead instead.
    final nobody = routeOf('@小红B 周报呢', _g);
    expect((nobody.host, nobody.unknown, nobody.sayCmd), (null, '小红B', null));
    // A name must end where the name ends.
    expect(routeOf('@森林 好', _g).unknown, '森林');
    // In any case.
    final latin = Everyone.fromJson({'hosts': [{'device': 'x', 'name': 'XiaoBu'}]});
    expect(routeOf('@xiaobu hi', latin).host?.device, 'x');
  });

  test('no_name_goes_to_lead', () {
    final r = routeOf('  周报什么时候好？ ', _g);
    expect((r.host?.device, r.text, r.named, r.answers), ('m4', '周报什么时候好？', false, null));
    expect(r.sayCmd, {'cmd': 'chat_say', 'device': 'm4', 'text': '周报什么时候好？'});
    expect(r.sayCmd!.containsKey('queue'), isFalse, reason: 'the group has only 说');
    // Nobody takes unnamed lines yet: nothing is sent.
    expect(routeOf('在吗', Everyone.fromJson({'hosts': [], 'lead': null})).sayCmd, isNull);
    expect(routeOf('   ', _g).sayCmd, isNull);
  });

  test('log_cmd_asks_for_the_group', () {
    expect(everyoneLogCmd(), {'cmd': 'chat_log', 'all': true});
    expect(everyoneLogCmd(limit: 80, pair: ('m4', 'mini'), sent: [{'device': 'm4', 'text': 'x', 'sent_at': 1}]), {
      'cmd': 'chat_log',
      'all': true,
      'limit': 80,
      'pair': ['m4', 'mini'],
      'sent': [{'device': 'm4', 'text': 'x', 'sent_at': 1}],
    });
  });
}
