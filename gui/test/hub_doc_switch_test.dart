// What the hub is told and tells when another computer keeps a document (live documents step 3 spec §11, §12.3; C group
// contract §1.7–§1.10).
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/view/doc_switch.dart';

import 'fakes.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  const addr = 'rapp://111/term:pty:a/w/a.md';

  setUp(() {
    t = FakeTransport();
    hub = HubClient(t);
  });

  test('where, switch and what is new there are asked of the hub', () async {
    final live = HubLive(hub, '111', addr);
    final where = live.where();
    expect(t.sent.last, {'cmd': 'doc_where', 'req': anything, 'id': '111', 'addr': addr});
    t.emit({'event': 'doc_where', 'req': t.sent.last['req'], 'ok': true, 'home': null, 'there': [], 'unsent': 0});
    expect((await where)['unsent'], 0);

    final to = live.switchTo('222', '/e/a.md');
    expect(t.sent.last, {'cmd': 'doc_switch', 'req': anything, 'from': {'id': '111', 'addr': addr}, 'to': {'id': '222', 'path': '/e/a.md'}});
    t.emit({'event': 'doc_switch', 'req': t.sent.last['req'], 'ok': true, 'id': '222', 'addr': 'rapp://222/term:pty:none/e/a.md'});
    expect(await to, (id: '222', name: '', addr: 'rapp://222/term:pty:none/e/a.md'));

    final refused = expectLater(live.switchTo('222', ''), throwsA(isA<HubException>().having((e) => e.message, 'message', 'not here')));
    t.emit({'event': 'doc_switch', 'req': t.sent.last['req'], 'ok': false, 'error': 'not here'});
    await refused;

    final behind = live.behind();
    expect(t.sent.last, {'cmd': 'doc_behind', 'req': anything, 'id': '111', 'addr': addr});
    t.emit({'event': 'doc_behind', 'req': t.sent.last['req'], 'ok': true, 'name': 'mini', 'parts': [], 'sum': {}});
    expect((await behind)['name'], 'mini');
  });

  test('a page hears where its document went, and only its own', () async {
    final a = HubLive(hub, '111', addr), b = HubLive(hub, '111', addr);
    final heard = <DocTarget>[], other = <DocTarget>[];
    a.open().listen((_) {});
    b.open().listen((_) {});
    a.moves.listen(heard.add);
    b.moves.listen(other.add);
    final tags = [for (final m in t.sent) if (m['cmd'] == 'doc_watch') m['tag']];
    t.emit({'event': 'doc_moved', 'tag': tags[0], 'from': {'id': '111', 'addr': addr}, 'to': {'id': '222', 'name': 'MacBook Air', 'addr': 'rapp://222/x', 'at': 5}});
    // The one a switch makes has no page: whoever switched knows.
    t.emit({'event': 'doc_moved', 'from': {'id': '111', 'addr': addr}, 'to': {'id': '222', 'name': 'MacBook Air', 'addr': 'rapp://222/x', 'at': 5}});
    t.emit({'event': 'doc_moved', 'tag': tags[0], 'to': 'junk'});
    await pumpEventQueue();
    expect(heard, [(id: '222', name: 'MacBook Air', addr: 'rapp://222/x')]);
    expect(other, isEmpty);
  });

  test('the place in an address', () {
    expect(docPlaceOf('rapp://111/term%3Apty%3Anone/e/a%20b.md'), (term: 'term:pty:none', path: '/e/a b.md'));
    expect(docPlaceOf('rapp://111/term:pty:k/d/a.md'), (term: 'term:pty:k', path: '/d/a.md'));
    expect(docPlaceOf('rapp://111/x'), isNull);
    expect(docPlaceOf('http://x/y/z'), isNull);
  });
}
