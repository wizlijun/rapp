// What a page asks the hub about a document it can write in (live documents step 2 spec §11): the commands as they are sent,
// and the 'doc_more' events, which go to the page that follows it and to nobody else.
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

  /// Answers the last command with [m].
  void answer(String event, Map<String, dynamic> m) => t.emit({'event': event, 'req': t.sent.last['req'], ...m});

  test('a change is sent as it is, and its number comes back', () async {
    final edit = {'heading': 'h', 'old': 'a', 'new': 'b', 'before': '', 'after': ''};
    final mid = hub.docDo('111', addr, base: '9f2c41', act: {'kind': 'edit', 'edit': edit});
    expect(t.sent.last, {
      'cmd': 'doc_do', 'req': anything, 'id': '111', 'addr': addr, 'base': '9f2c41', 'do': {'kind': 'edit', 'edit': edit}, //
    });
    answer('doc_do', {'ok': true, 'mid': 'p-1'});
    expect(await mid, 'p-1');
  });

  test('one that cannot be kept throws the word for it', () async {
    final mid = hub.docDo('111', addr, base: '', act: {'kind': 'skip', 'of': 'x'});
    final said = expectLater(mid, throwsA(isA<HubException>().having((e) => e.message, 'message', 'queue_full')));
    answer('doc_do', {'ok': false, 'error': 'queue_full'});
    await said;
  });

  test('reading: with the address, with a version, and the list of a device without either', () async {
    final notes = hub.docRead('111', 'notes', addr: addr);
    expect(t.sent.last, {'cmd': 'doc_read', 'req': anything, 'id': '111', 'addr': addr, 'what': 'notes'});
    answer('doc_read', {'ok': true, 'items': []});
    expect((await notes)['items'], isEmpty);
    final version = hub.docRead('111', 'version', addr: addr, rev: 'r1');
    expect(t.sent.last, {'cmd': 'doc_read', 'req': anything, 'id': '111', 'addr': addr, 'what': 'version', 'rev': 'r1'});
    final said = expectLater(version, throwsA(isA<HubException>().having((e) => e.message, 'message', 'no version')));
    answer('doc_read', {'ok': false, 'error': 'no version'});
    await said;
    final list = hub.docRead('111', 'list');
    expect(t.sent.last, {'cmd': 'doc_read', 'req': anything, 'id': '111', 'what': 'list'});
    answer('doc_read', {'ok': true, 'docs': []});
    await list;
  });

  test('what is not sent yet, and taking one of it back', () async {
    final out = hub.docOut();
    expect(t.sent.last, {'cmd': 'doc_out', 'req': anything});
    answer('doc_out', {'items': [{'mid': 'p-1', 'id': '111', 'path': '/w/a.md', 'at': 1, 'kind': 'edit', 'state': 'stuck', 'why': 'gone', 'text': 'b'}]});
    expect((await out).single['mid'], 'p-1');
    final drop = hub.docDrop('p-1');
    expect(t.sent.last, {'cmd': 'doc_drop', 'req': anything, 'mid': 'p-1'});
    answer('doc_drop', {'ok': true});
    await drop;
  });

  test('doc_more goes by its tag, and no listener of the hub is told', () async {
    final one = HubLive(hub, '111', addr), two = HubLive(hub, '111', 'rapp://111/term:pty:a/w/b.md');
    final a = <DocMore>[], b = <DocMore>[];
    one.open().listen((_) {});
    two.open().listen((_) {});
    one.desk.more.listen(a.add);
    two.desk.more.listen(b.add);
    final tag = t.sent.where((m) => m['cmd'] == 'doc_watch').first['tag'];
    var told = 0;
    hub.addListener(() => told++);
    t.emit({
      'event': 'doc_more', 'tag': tag,
      'more': {'write': true, 'why': null, 'open': true, 'note_rev': 'n1', 'conflicts': 1, 'covered': 2},
      'out': {'waiting': 3, 'stuck': 4}, 'view': '/v/r1.md', //
    });
    await pumpEventQueue();
    expect(b, isEmpty);
    final m = a.single;
    expect((m.write, m.why, m.open, m.noteRev), (true, null, true, 'n1'));
    expect((m.conflicts, m.covered, m.waiting, m.stuck, m.view), (1, 2, 3, 4, '/v/r1.md'));
    expect(told, 0);
  });

  test('the page of a document lists what waits for its device, not what waits for others', () async {
    final out = HubLive(hub, '111', addr).desk.out();
    answer('doc_out', {'items': [{'mid': 'a', 'id': '111'}, {'mid': 'b', 'id': '222'}, {'mid': 'c', 'id': '111'}]});
    expect([for (final i in await out) i['mid']], ['a', 'c']);
  });

  test('a device from before notes, with something still waiting for it', () async {
    final one = HubLive(hub, '111', addr), heard = <DocMore>[];
    one.open().listen((_) {});
    one.desk.more.listen(heard.add);
    t.emit({'event': 'doc_more', 'tag': t.sent.last['tag'], 'more': null, 'out': {'waiting': 1, 'stuck': 0}, 'view': ''});
    await pumpEventQueue();
    expect((heard.single.write, heard.single.why, heard.single.waiting, heard.single.view), (false, null, 1, null));
  });
}
