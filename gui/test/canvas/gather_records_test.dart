import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:fake_async/fake_async.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/gather_records.dart';
import 'package:rapp/state/center_part.dart';
import 'package:rapp/state/state_link.dart';

/// Answers since from replies put in beforehand, in order; notes every call.
class FakeGather extends StateLink {
  FakeGather({bool has = true}) : super(Uri.parse('http://fake')) {
    gather = has;
  }
  final replies = <(int, Object?)>[];

  /// While set, a call waits for it.
  Completer<void>? gate;

  /// The next call throws, as a dropped connection does.
  bool throwNext = false;
  final calls = <({String method, String path, Map<String, String> query})>[];

  @override
  Future<(int, Object?)> call(String method, String path, {Map<String, String>? query, Object? body}) async {
    calls.add((method: method, path: path, query: {...?query}));
    await gate?.future;
    if (throwNext) {
      throwNext = false;
      throw const StateLinkError(0);
    }
    if (replies.isEmpty) return (500, null);
    return replies.removeAt(0);
  }
}

Map<String, Object?> rec(String id, int seq, {int at = 1, String scope = 'p', Map<String, Object?> extra = const {}}) =>
    {'id': id, 'seq': seq, 'at': at, 'scope': scope, 'kind': 'task', 'title': id, ...extra};

Map<String, Object?> page(List<Map<String, Object?>> recs, {String store = 's1', required int seq, bool more = false}) =>
    {'store': store, 'seq': seq, 'more': more, 'records': recs};

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('gather_records_'));
  tearDown(() => tmp.deleteSync(recursive: true));

  test('pulls a watched project by scope until more is false', () async {
    final link = FakeGather()
      ..replies.addAll([
        (200, page([rec('a', 1), rec('b', 2)], seq: 2, more: true)),
        (200, page([rec('c', 5)], seq: 5)),
      ]);
    final g = GatherRecords(localDir: tmp.path);
    addTearDown(g.dispose);
    await g.attach(link);
    expect(link.calls, isEmpty, reason: 'nothing watched: nothing pulled');
    g.watch('p');
    await g.settled;
    expect(link.calls.map((c) => '${c.method} ${c.path}').toList(), ['GET /gather/v1/since', 'GET /gather/v1/since']);
    expect(link.calls.map((c) => c.query).toList(), [
      {'seq': '0', 'limit': '5000', 'scope': 'p'},
      {'seq': '2', 'limit': '5000', 'scope': 'p'},
    ]);
    expect(g.of('p').map((r) => r['id']).toList(), ['a', 'b', 'c']);
    expect(g.of('q'), isEmpty);
  });

  test('same id replaces', () async {
    final link = FakeGather()
      ..replies.addAll([
        (200, page([rec('x', 3, at: 1), rec('y', 4)], seq: 4)),
        (200, page([rec('x', 7, at: 2)], seq: 7)),
      ]);
    final g = GatherRecords(localDir: tmp.path);
    addTearDown(g.dispose);
    await g.attach(link);
    g.watch('p');
    await g.settled;
    g.onPush({'what': 'gather.added', 'seq': 7});
    await g.settled;
    expect(g.of('p').map((r) => (r['id'], r['seq'])).toList(), [('y', 4), ('x', 7)]);
  });

  test('gather.added pulls again', () async {
    final link = FakeGather()
      ..replies.addAll([
        (200, page([rec('a', 1)], seq: 1)),
        (200, page([rec('b', 9)], seq: 9)),
        (200, page([rec('b', 9)], seq: 9)),
      ]);
    final g = GatherRecords(localDir: tmp.path);
    addTearDown(g.dispose);
    final changed = <String>[];
    final sub = g.changed.listen(changed.add);
    addTearDown(sub.cancel);
    await g.attach(link);
    g.watch('p');
    await g.settled;
    await pumpEventQueue();
    changed.clear();
    g.onPush({'what': 'gather.added', 'seq': 9});
    await g.settled;
    await pumpEventQueue();
    expect(link.calls[1].query['seq'], '1');
    expect(changed, ['p']);
    expect(g.of('p').map((r) => r['id']).toList(), ['a', 'b']);
    g.onPush({'what': 'gather.added', 'seq': 9});
    await g.settled;
    await pumpEventQueue();
    expect(link.calls[2].query['seq'], '9');
    expect(changed, ['p'], reason: 'the same records again: no change');
    g.onPush({'what': 'inputs.added', 'seq': 10});
    await g.settled;
    expect(link.calls, hasLength(3), reason: 'not ours');
  });

  test('a burst of pushes queues one pull per project', () async {
    final link = FakeGather()
      ..replies.addAll([
        (200, page([rec('a', 1)], seq: 1)),
        (200, page([rec('b', 2)], seq: 2)),
        (200, page([rec('c', 3)], seq: 3)),
      ]);
    final g = GatherRecords(localDir: tmp.path);
    addTearDown(g.dispose);
    await g.attach(link);
    g.watch('p');
    await g.settled;
    final gate = link.gate = Completer<void>();
    g.onPush({'what': 'gather.added', 'seq': 2});
    await pumpEventQueue();
    expect(link.calls, hasLength(2), reason: 'one pull on the way');
    for (var i = 0; i < 50; i++) {
      g.onPush({'what': 'gather.added', 'seq': 3 + i});
    }
    gate.complete();
    await g.settled;
    expect(link.calls, hasLength(3), reason: 'the 50 pushes made one more pull');
    expect(g.of('p').map((r) => r['id']).toList(), ['a', 'b', 'c']);
  });

  test("new store resets the project's records", () async {
    final link = FakeGather()
      ..replies.addAll([
        (200, page([rec('a', 1), rec('b', 2)], seq: 2)),
        (200, page([rec('a', 1)], store: 's2', seq: 1)),
        (200, page([rec('a', 1), rec('c', 2)], store: 's2', seq: 2)),
      ]);
    final g = GatherRecords(localDir: tmp.path);
    addTearDown(g.dispose);
    await g.attach(link);
    g.watch('p');
    await g.settled;
    g.onPush({'what': 'gather.added', 'seq': 3});
    await g.settled;
    expect(link.calls.map((c) => c.query['seq']).toList(), ['0', '2', '0']);
    expect(g.of('p').map((r) => r['id']).toList(), ['a', 'c']);
  });

  test('dropped months pull the project again from 0 and swap', () async {
    final link = FakeGather()
      ..replies.addAll([
        (200, page([rec('a', 1), rec('b', 2)], seq: 2)),
        (200, page([rec('b', 2)], seq: 2)),
      ]);
    final g = GatherRecords(localDir: tmp.path);
    addTearDown(g.dispose);
    await g.attach(link);
    g.watch('p');
    await g.settled;
    g.onPush({'what': 'gather.dropped', 'before': '2026-12'});
    await g.settled;
    expect(link.calls.map((c) => c.query['seq']).toList(), ['0', '0']);
    expect(g.of('p').map((r) => r['id']).toList(), ['b']);
  });

  test('a pull queued before a reconnect is not lost', () async {
    final link = FakeGather()
      ..replies.addAll([
        (200, page([rec('a', 1)], seq: 1)),
        (200, page([rec('a', 1), rec('b', 2)], seq: 2)),
      ]);
    final g = GatherRecords(localDir: tmp.path);
    addTearDown(g.dispose);
    final gate = link.gate = Completer<void>();
    unawaited(g.attach(link));
    g.watch('p');
    await pumpEventQueue();
    expect(link.calls, hasLength(1), reason: 'a pull on the way');
    g.onPush({'what': 'gather.added', 'seq': 2});
    g.suspend();
    unawaited(g.attach(link));
    gate.complete();
    await g.settled;
    expect(link.calls, hasLength(2), reason: 'the pull queued by the new attach ran');
    expect(g.of('p').map((r) => r['id']).toList(), ['a', 'b']);
  });

  test('a page that fails later keeps the pages before it', () async {
    final link = FakeGather()
      ..replies.addAll([
        (200, page([rec('a', 1), rec('b', 2)], seq: 2, more: true)),
        (500, null),
      ]);
    final g = GatherRecords(localDir: tmp.path, save: Duration.zero);
    addTearDown(g.dispose);
    final changed = <String>[];
    final sub = g.changed.listen(changed.add);
    addTearDown(sub.cancel);
    await g.attach(link);
    g.watch('p');
    await g.settled;
    await pumpEventQueue();
    expect(g.of('p').map((r) => r['id']).toList(), ['a', 'b']);
    expect(changed, ['p']);
    expect(g.items.single.state, SyncState.pending);
    final j = jsonDecode(File('${tmp.path}/gather-cache/p.json').readAsStringSync()) as Map;
    expect(j['seq'], 2);
    expect((j['records'] as List), hasLength(2));
  });

  test('a call that throws shows pending', () async {
    final link = FakeGather()
      ..throwNext = true
      ..replies.add((200, page([rec('a', 1)], seq: 1)));
    final g = GatherRecords(localDir: tmp.path);
    addTearDown(g.dispose);
    await g.attach(link);
    g.watch('p');
    await g.settled;
    expect(g.items.single.state, SyncState.pending);
    expect(g.of('p'), isEmpty);
    g.onPush({'what': 'gather.added', 'seq': 1});
    await g.settled;
    expect(g.items.single.state, SyncState.synced);
    expect(g.of('p').map((r) => r['id']).toList(), ['a']);
  });

  test('kept on disk and read back', () {
    fakeAsync((fa) {
      final link = FakeGather()
        ..replies.addAll([
          (200, page([rec('a', 1), rec('b', 2)], seq: 2)),
          (200, page([rec('t', 3, scope: 'team/x')], seq: 3)),
        ]);
      final g = GatherRecords(localDir: tmp.path);
      g.attach(link);
      g.watch('p');
      g.watch('team/x');
      fa.flushMicrotasks();
      final f = File('${tmp.path}/gather-cache/p.json');
      expect(f.existsSync(), isFalse, reason: 'written at most every 5 s');
      fa.elapse(const Duration(seconds: 5));
      expect(f.existsSync(), isTrue);
      final j = jsonDecode(f.readAsStringSync()) as Map;
      expect(j['store'], 's1');
      expect(j['seq'], 2);
      expect((j['records'] as List).map((r) => (r as Map)['id']).toList(), ['a', 'b']);
      expect(File('${tmp.path}/gather-cache/${Uri.encodeComponent('team/x')}.json').existsSync(), isTrue);
      final kept = g.of('p');
      g.dispose();

      final g2 = GatherRecords(localDir: tmp.path);
      g2.watch('p');
      expect(g2.of('p'), kept);
      g2.dispose();
    });
  });

  test('no center keeps what was kept', () async {
    final link = FakeGather()..replies.add((200, page([rec('a', 1)], seq: 1)));
    final g = GatherRecords(localDir: tmp.path, save: Duration.zero);
    await g.attach(link);
    g.watch('p');
    await g.settled;
    expect(g.supported, isTrue);
    expect(g.attached, isTrue);
    g.detach(reachable: false);
    expect(g.of('p').map((r) => r['id']).toList(), ['a']);
    expect(g.attached, isFalse);
    expect(g.items.single.state, SyncState.waiting);
    g.dispose();

    final old = FakeGather(has: false);
    final g2 = GatherRecords(localDir: tmp.path);
    addTearDown(g2.dispose);
    g2.watch('p');
    await g2.attach(old);
    g2.onPush({'what': 'gather.added', 'seq': 2});
    await g2.settled;
    expect(old.calls, isEmpty);
    expect(g2.supported, isFalse);
    expect(g2.items.single.state, SyncState.old);
    expect(g2.items.single.label, '画布的数据');
    expect(g2.of('p').map((r) => r['id']).toList(), ['a']);
  });

  test('latest skips links and gone', () async {
    final link = FakeGather()
      ..replies.add((
        200,
        page([
          rec('c', 1, at: 100),
          rec('g', 2, at: 200, extra: {'gone': true}),
          {'id': 'l', 'seq': 3, 'at': 300, 'scope': 'p', 'link': {'from': 'c', 'to': 'g', 'rel': 'next'}},
        ], seq: 3)
      ));
    final g = GatherRecords(localDir: tmp.path);
    addTearDown(g.dispose);
    expect(g.latest('p'), isNull);
    await g.attach(link);
    g.watch('p');
    await g.settled;
    expect(g.latest('p'), 100);
  });

  test('unwatch counts and stops at the last one', () async {
    final link = FakeGather()
      ..replies.addAll([
        (200, page([rec('a', 1)], seq: 1)),
        (200, page([rec('b', 2)], seq: 2)),
      ]);
    final g = GatherRecords(localDir: tmp.path);
    addTearDown(g.dispose);
    await g.attach(link);
    g.watch('p');
    g.watch('p');
    await g.settled;
    g.unwatch('p');
    g.onPush({'what': 'gather.added', 'seq': 2});
    await g.settled;
    expect(link.calls, hasLength(2), reason: 'still watched once');
    g.unwatch('p');
    g.onPush({'what': 'gather.added', 'seq': 3});
    await g.settled;
    expect(link.calls, hasLength(2));
    expect(g.of('p'), isEmpty);
    expect(File('${tmp.path}/gather-cache/p.json').existsSync(), isTrue, reason: 'kept when the last watcher goes');
  });

  test('a failed pull keeps the records and shows pending', () async {
    final link = FakeGather()..replies.addAll([(200, page([rec('a', 1)], seq: 1)), (503, null)]);
    final g = GatherRecords(localDir: tmp.path);
    addTearDown(g.dispose);
    await g.attach(link);
    g.watch('p');
    await g.settled;
    expect(g.items.single.state, SyncState.synced);
    g.onPush({'what': 'gather.added', 'seq': 2});
    await g.settled;
    expect(g.items.single.state, SyncState.pending);
    expect(g.of('p').map((r) => r['id']).toList(), ['a']);
  });
}
