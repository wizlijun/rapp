// What a page tells the hub of a document in step 3 (live documents step 3 spec §12.2, §12.3; C group contract §1): it follows
// with v:3, holds what it is writing, asks for two versions compared, and reads the new parts of doc_more.
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/view/live_doc.dart';

import 'fakes.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  const addr = 'rapp://111/term:pty:a/w/a.md';

  setUp(() {
    t = FakeTransport();
    hub = HubClient(t);
  });

  List<Map<String, dynamic>> watches() => [for (final m in t.sent) if (m['cmd'] == 'doc_watch') m];

  test('a page follows its document with v:3, and refreshes it so too', () async {
    final live = HubLive(hub, '111', addr);
    final sub = live.open().listen((_) {});
    final first = watches().single;
    expect(first, {'cmd': 'doc_watch', 'tag': first['tag'], 'on': true, 'id': '111', 'addr': addr, 'v': 3});
    live.refresh();
    expect(watches().last, {'cmd': 'doc_watch', 'tag': first['tag'], 'on': true, 'id': '111', 'addr': addr, 'v': 3, 'fetch': true});
    await sub.cancel();
    expect(watches().last, {'cmd': 'doc_watch', 'tag': first['tag'], 'on': false});
  });

  test('a hub started again is asked with v:3 again', () async {
    final live = HubLive(hub, '111', addr);
    live.open().listen((_) {});
    final next = FakeTransport();
    await hub.restart(() => next);
    await pumpEventQueue();
    expect(next.sent.where((m) => m['cmd'] == 'doc_watch').single['v'], 3);
  });

  test('holding a part, and letting it go: no answer is waited for', () {
    final desk = HubLive(hub, '111', addr).desk;
    desk.hold({'heading': '2. 上线步骤', 'old': '先换缓存。'});
    expect(t.sent.last, {'cmd': 'doc_hold', 'id': '111', 'addr': addr, 'part': {'heading': '2. 上线步骤', 'old': '先换缓存。'}, 'off': false});
    desk.hold({'heading': '2. 上线步骤', 'old': '先换缓存。'}, off: true);
    expect(t.sent.last['off'], true);
    expect(t.sent.last.containsKey('req'), isFalse);
  });

  test('two versions compared, and one with what is here now', () async {
    final desk = HubLive(hub, '111', addr).desk;
    final c = desk.compare('r1', '');
    expect(t.sent.last, {'cmd': 'doc_read', 'req': anything, 'id': '111', 'addr': addr, 'what': 'compare', 'a': 'r1', 'b': ''});
    t.emit({'event': 'doc_read', 'req': t.sent.last['req'], 'what': 'compare', 'parts': [{'do': 'same', 'b': 'x'}], 'sum': {'changed': 0}});
    expect((await c)['parts'], [{'do': 'same', 'b': 'x'}]);
    final d = desk.compare('r1', 'r2');
    expect((t.sent.last['a'], t.sent.last['b']), ('r1', 'r2'));
    final said = expectLater(d, throwsA(isA<HubException>().having((e) => e.message, 'message', 'no version')));
    t.emit({'event': 'doc_read', 'req': t.sent.last['req'], 'ok': false, 'error': 'no version'});
    await said;
  });

  test('doc_more: merge, held, home, moved and switched', () async {
    final live = HubLive(hub, '111', addr), heard = <DocMore>[];
    live.open().listen((_) {});
    live.desk.more.listen(heard.add);
    final tag = watches().first['tag'];
    t.emit({
      'event': 'doc_more', 'tag': tag,
      'more': {
        'write': true, 'conflicts': 1, 'merge': true,
        'held': [
          {'heading': '2. 上线步骤', 'by': 'iPad', 'until': 1700},
          {'heading': '', 'by': 'Pixel', 'until': 1800},
          {'heading': 'x', 'until': 1}, // nobody
          'junk',
        ],
        'home': {'vault': 'v-1', 'rel': 'project/rapp/a.md'},
        'moved': {'device': '222', 'name': 'MacBook Air', 'at': 99},
      },
      'out': {'waiting': 2},
      'switched': {'from': {'id': '333', 'name': 'Mac mini', 'addr': 'rapp://333/w/a.md'}, 'at': 77, 'behind': null},
    });
    await pumpEventQueue();
    final m = heard.single;
    expect((m.write, m.conflicts, m.waiting, m.merge), (true, 1, 2, true));
    expect(m.held, [(heading: '2. 上线步骤', by: 'iPad', until: 1700), (heading: '', by: 'Pixel', until: 1800)]);
    expect(m.home, {'vault': 'v-1', 'rel': 'project/rapp/a.md'});
    expect(m.moved, (device: '222', name: 'MacBook Air', at: 99));
    expect(m.switched, (id: '333', name: 'Mac mini', addr: 'rapp://333/w/a.md', at: 77, behind: null));
    t.emit({
      'event': 'doc_more', 'tag': tag, 'more': {'write': true},
      'switched': {'from': {'id': '333', 'name': 'Mac mini', 'addr': 'rapp://333/w/a.md'}, 'at': 77, 'behind': 4},
    });
    await pumpEventQueue();
    expect(heard.last.switched?.behind, 4);
  });

  test('a doc_more of step 2 has none of them', () async {
    final m = DocMore.fromJson({'more': {'write': true, 'note_rev': 'n1'}, 'out': {'waiting': 1}});
    expect((m.merge, m.held.length, m.home, m.moved, m.switched), (false, 0, null, null, null));
    final odd = DocMore.fromJson({'more': {'merge': 'yes', 'held': 'x', 'home': 3, 'moved': {'name': 'x'}}, 'switched': {'at': 1}});
    expect((odd.merge, odd.held.length, odd.home, odd.moved, odd.switched), (false, 0, null, null, null));
  });
}
