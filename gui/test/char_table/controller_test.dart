// The character table's controller (iOS spec §6, §12, §14; plan Task 12): every 3 s the Hosts and the bars go to the page
// while it is on top, the pictures are asked for every minute, a tap on a seat opens that Host's chat.
import 'dart:async';

import 'package:fake_async/fake_async.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/char_table/char_table_controller.dart';
import 'package:rapp/char_table/char_table_pane.dart';
import 'package:rapp/char_table/sync.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_source.dart';
import 'package:rapp/chat/metric_bar.dart';

import '../roundtable/fake_rt.dart';
import 'fake_char_table.dart';

class _Counted extends FakeChat {
  _Counted(super.hosts);
  int asked = 0;

  @override
  Future<ChatBoard> ls() {
    asked++;
    return super.ls();
  }
}

/// Hosts that come back only when [board] does.
class _Slow extends FakeChat {
  _Slow(this.board) : super(const []);
  final Future<ChatBoard> board;

  @override
  Future<ChatBoard> ls() => board;
}

void main() {
  late FakeCharTablePane pane;
  late FakeSync sync;
  late _Counted chat;
  var bars = const MetricBoard();
  var hubUp = true;

  CharTableController make({bool pad = true}) => CharTableController(
        source: chat,
        metrics: () async => bars,
        pane: pane,
        sync: sync,
        pad: pad,
        hubUp: () => hubUp,
        hubWhy: () => 'no route',
      );

  setUp(() {
    pane = FakeCharTablePane();
    sync = FakeSync();
    chat = _Counted([hostJson('a', 0), hostJson('b', 1, status: 'working')]);
    bars = MetricBoard.fromJson({
      'metrics': [
        {'who': 'a', 'name': 'load', 'abbr': 'LD', 'value': 40},
      ],
    });
    hubUp = true;
  });

  test('nothing is fed before ready', () {
    fakeAsync((async) {
      final c = make();
      unawaited(c.open());
      async.flushMicrotasks();
      expect(chat.asked, 1);
      expect(c.board?.hosts.length, 2);
      expect(pane.calls, isEmpty, reason: 'the page has not loaded');
      pane.say(const CharTableReady());
      async.flushMicrotasks();
      expect(pane.feeds, hasLength(1));
      final f = pane.feeds.single;
      expect(f['v'], 1);
      expect((f['chat'] as Map)['hosts'], hasLength(2));
      expect(f['metric'], bars.raw);
      expect(f['error'], isNull);
      expect(pane.callsOf('power'), [(fps: 30, liveMax: 6, still: false)]);
      expect(pane.callsOf('visible'), [true]);
      c.dispose();
    });
  });

  test('laid once the first feed has gone; the corner goes to the page each time it is ready', () {
    fakeAsync((async) {
      final c = make();
      c.bar(140, 54);
      expect(pane.callsOf('bar'), isEmpty, reason: 'not loaded yet');
      unawaited(c.open());
      async.flushMicrotasks();
      expect(c.laid, isFalse);
      pane.say(const CharTableReady());
      async.flushMicrotasks();
      expect(c.laid, isTrue, reason: 'fed');
      expect(pane.callsOf('bar'), [(140.0, 54.0)]);
      c.bar(140, 54);
      expect(pane.callsOf('bar'), hasLength(1), reason: 'the same corner is not told again');
      c.bar(200, 54);
      expect(pane.callsOf('bar').last, (200.0, 54.0));
      // Made again: the stand-in until it is ready and fed, and the corner told again.
      c.reopen();
      expect(c.laid, isFalse);
      pane.say(const CharTableReady());
      async.flushMicrotasks();
      expect(c.laid, isTrue);
      expect(pane.callsOf('bar').last, (200.0, 54.0));
      expect(pane.callsOf('bar'), hasLength(3));
      c.dispose();
    });
  });

  test('laid 2 s after ready when nothing came to feed; the probe page counts as laid', () {
    fakeAsync((async) {
      final slow = Completer<ChatBoard>();
      final c = CharTableController(
          source: _Slow(slow.future), metrics: () async => bars, pane: pane, sync: sync, pad: true);
      unawaited(c.open());
      pane.say(const CharTableReady());
      async.flushMicrotasks();
      expect(pane.feeds, isEmpty);
      expect(c.laid, isFalse);
      async.elapse(const Duration(milliseconds: 1900));
      expect(c.laid, isFalse);
      async.elapse(const Duration(milliseconds: 200));
      expect(c.laid, isTrue);
      c.reopen();
      expect(c.laid, isFalse);
      c.probe('gl=32');
      expect(c.laid, isTrue, reason: 'the probe page has no ready: nothing may cover it');
      c.dispose();
    });
  });

  test('a round every 3 s while shown, none while hidden', () {
    fakeAsync((async) {
      final c = make();
      unawaited(c.open());
      pane.say(const CharTableReady());
      async.flushMicrotasks();
      expect(chat.asked, 1);
      async.elapse(const Duration(seconds: 3));
      expect(chat.asked, 2);
      async.elapse(const Duration(seconds: 3));
      expect(chat.asked, 3);
      final fed = pane.feeds.length;
      c.shown(false);
      async.flushMicrotasks();
      expect(pane.callsOf('visible').last, false);
      expect(pane.callsOf('power').last, (fps: 0, liveMax: 6, still: false));
      async.elapse(const Duration(seconds: 30));
      expect(chat.asked, 3, reason: 'nothing is fetched while covered');
      expect(pane.feeds.length, fed);
      c.shown(true);
      async.flushMicrotasks();
      expect(chat.asked, 4, reason: 'back on top: a round at once');
      expect(pane.callsOf('visible').last, true);
      async.elapse(const Duration(seconds: 3));
      expect(chat.asked, 5);
      c.dispose();
      async.elapse(const Duration(seconds: 10));
      expect(chat.asked, 5, reason: 'no round after dispose');
    });
  });

  test('a failed round feeds the last board with the error', () {
    fakeAsync((async) {
      final c = make();
      unawaited(c.open());
      pane.say(const CharTableReady());
      async.flushMicrotasks();
      final first = pane.feeds.last['chat'];
      chat.fail = ChatException('no host');
      async.elapse(const Duration(seconds: 3));
      expect(pane.feeds.last['chat'], first, reason: 'the last board stays');
      expect(pane.feeds.last['error'], {'kind': 'failed', 'message': 'no host'});
      // Not one computer online: the hub's list says so.
      sync.devices = [];
      chat.fail = ChatException('offline');
      async.elapse(const Duration(seconds: 3));
      expect((pane.feeds.last['error'] as Map)['kind'], 'none_online');
      // rApp does not reach the hub: that comes first.
      hubUp = false;
      async.elapse(const Duration(seconds: 3));
      expect(pane.feeds.last['error'], {'kind': 'hub', 'message': 'no route'});
      expect(pane.feeds.last['chat'], first);
      // Back: the error goes.
      hubUp = true;
      sync.devices = ['a'];
      chat.fail = null;
      async.elapse(const Duration(seconds: 3));
      expect(pane.feeds.last['error'], isNull);
      c.dispose();
    });
  });

  test('the first round failing still says why, on an empty table', () {
    fakeAsync((async) {
      chat.fail = TimeoutException('slow');
      final c = make();
      unawaited(c.open());
      pane.say(const CharTableReady());
      async.flushMicrotasks();
      expect(pane.feeds.single['chat'], isEmpty);
      expect((pane.feeds.single['error'] as Map)['kind'], 'timeout');
      c.dispose();
    });
  });

  test('open seat:<device> calls onSeat for a device on the board', () {
    fakeAsync((async) {
      final c = make();
      final seats = <String>[];
      c.onSeat = seats.add;
      unawaited(c.open());
      async.flushMicrotasks();
      pane.say(const CharTableOpen('seat:b'));
      expect(seats, ['b']);
      c.dispose();
    });
  });

  test('open seat:<unknown> does nothing', () {
    fakeAsync((async) {
      final c = make();
      final seats = <String>[];
      c.onSeat = seats.add;
      unawaited(c.open());
      async.flushMicrotasks();
      pane.say(const CharTableOpen('seat:zz'));
      pane.say(const CharTableOpen('line:a:b'));
      pane.say(const CharTableOpen('me'));
      expect(seats, isEmpty);
      c.dispose();
    });
  });

  test('open summary goes to the next one waiting, then news', () {
    fakeAsync((async) {
      chat.hosts = [
        hostJson('a', 0),
        hostJson('b', 1, status: 'needs_you', since: 200),
        hostJson('c', 2, status: 'needs_you', since: 100),
        hostJson('d', 3, status: 'news', last: {'at': 50, 'text': 'x', 'who': 'host'}),
      ];
      final c = make();
      final seats = <String>[];
      c.onSeat = seats.add;
      unawaited(c.open());
      async.flushMicrotasks();
      pane.say(const CharTableOpen('summary'));
      expect(seats, ['c'], reason: 'the one waiting longest');
      // c's chat is open: the next after it.
      c.focus('c');
      pane.say(const CharTableOpen('summary'));
      expect(seats.last, 'b');
      c.focus(null);
      chat.hosts = [hostJson('a', 0), hostJson('d', 3, status: 'news', last: {'at': 50, 'text': 'x', 'who': 'host'})];
      async.elapse(const Duration(seconds: 3));
      pane.say(const CharTableOpen('summary'));
      expect(seats.last, 'd', reason: 'nobody waits: the one with news');
      chat.hosts = [hostJson('a', 0)];
      async.elapse(const Duration(seconds: 3));
      pane.say(const CharTableOpen('summary'));
      expect(seats, hasLength(3), reason: 'nothing to go to');
      c.dispose();
    });
  });

  test('an updated sync pushes packs()', () {
    fakeAsync((async) {
      sync.results.addAll([SyncResult.same, SyncResult.updated, SyncResult.failed]);
      final c = make();
      unawaited(c.open());
      pane.say(const CharTableReady());
      async.flushMicrotasks();
      expect(sync.rounds, 1, reason: 'once on open');
      expect(pane.callsOf('packs'), isEmpty);
      async.elapse(const Duration(seconds: 60));
      expect(sync.rounds, 2);
      expect(pane.callsOf('packs'), hasLength(1));
      async.elapse(const Duration(seconds: 60));
      expect(sync.rounds, 3);
      expect(pane.callsOf('packs'), hasLength(1), reason: 'a failed one changes nothing');
      c.shown(false);
      async.elapse(const Duration(seconds: 120));
      expect(sync.rounds, 3, reason: 'not while covered');
      c.dispose();
      async.elapse(const Duration(seconds: 120));
      expect(sync.rounds, 3);
    });
  });

  test('power changes are pushed as rt.power', () {
    fakeAsync((async) {
      final c = make(pad: false);
      unawaited(c.open());
      pane.say(const CharTableReady());
      async.flushMicrotasks();
      expect(pane.callsOf('power').last, (fps: 30, liveMax: 3, still: false));
      pane.say(const CharTablePowerChanged(lowPower: true, thermal: 'nominal'));
      expect(pane.callsOf('power').last, (fps: 15, liveMax: 1, still: false));
      pane.say(const CharTablePowerChanged(lowPower: true, thermal: 'serious'));
      expect(pane.callsOf('power').last, (fps: 15, liveMax: 0, still: true));
      c.dispose();
    });
  });

  test('the focus goes to the page, and again once it has loaded again', () {
    fakeAsync((async) {
      final c = make();
      unawaited(c.open());
      c.focus('a');
      expect(pane.callsOf('focus'), isEmpty, reason: 'not loaded yet');
      pane.say(const CharTableReady());
      async.flushMicrotasks();
      expect(pane.callsOf('focus'), ['a']);
      c.focus(null);
      expect(pane.callsOf('focus'), ['a', null]);
      c.dispose();
    });
  });

  test('a page that failed is made again on reopen, and fed once ready', () {
    fakeAsync((async) {
      final c = make();
      unawaited(c.open());
      pane.say(const CharTableReady());
      async.flushMicrotasks();
      pane.say(const CharTableFailed());
      expect(c.failed, isTrue);
      final fed = pane.feeds.length;
      async.elapse(const Duration(seconds: 3));
      expect(pane.feeds.length, fed, reason: 'nothing is fed to a page that is not there');
      c.reopen();
      expect(c.failed, isFalse);
      expect(pane.reopened, 1);
      pane.say(const CharTableReady());
      async.flushMicrotasks();
      expect(pane.feeds.length, fed + 1);
      c.dispose();
    });
  });
}
