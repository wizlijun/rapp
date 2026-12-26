// rt-reach (峻哥 12-26): on a phone or tablet each Host's state goes by whether this one reaches its device. The seats from
// the device that answers for all; one it could not say that this one reaches, asked itself; one this one does not reach,
// grey (本机没连上它); a slow one does not hold up the table; the chat read from the Host's own device first.
import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_source.dart';
import 'package:rapp/chat/chat_words.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';

import '../fakes.dart';

/// The hub, its `chat` answered by [answer].
class FakeHub extends HubClient {
  FakeHub(this.answer) : super(FakeTransport());
  Future<Map<String, dynamic>> Function(String id, String act, Map<String, Object?> args) answer;
  final asked = <(String, String)>[];

  @override
  Future<Map<String, dynamic>> chat(String id, String act, Map<String, Object?> args) {
    asked.add((id, act));
    return answer(id, act, args);
  }
}

Map<String, Object?> line(String d, int seat, {String status = 'idle', String? error, bool local = false, String? text, String? name}) => {
      'device': d,
      'device_name': 'dev-$d',
      'name': name ?? 'Host$d',
      'status': status,
      'seat': seat,
      'local': local,
      'honor': false,
      'lead': false,
      'error': ?error,
      'last': text == null ? null : {'at': 1, 'text': text, 'who': 'host'},
    };

Map<String, Object?> unknown(String d, int seat) => line(d, seat, status: 'offline', error: 'unknown device', name: '名$d');

void main() {
  group('chatReachLine', () {
    test("unknown device from the one that answers: this one reaches it, its own line goes in, in the seat it had", () {
      final own = {...line('b', 0, status: 'working', local: true, text: '在改'), 'asks': 2, 'roles': [{'role': 'gardener'}]};
      final m = chatReachLine({...unknown('b', 3), 'honor': true}, reach: ChatReach.online, own: own);
      expect(m['status'], 'working');
      expect(m['error'], isNull);
      expect(m['seat'], 3, reason: 'the place at the table is the seats\'');
      expect(m['honor'], true);
      expect(m['local'], false);
      expect(m['asks'], 2);
      expect((m['last'] as Map)['text'], '在改');
      expect(m['roles'], [{'role': 'gardener'}]);
      final h = ChatHost.fromJson(m)!;
      expect(h.unknownDevice, isFalse);
      expect(h.notReached, isFalse);
    });

    test('this one does not reach it: grey, not reached, whatever the one that answers says', () {
      for (final seat in [unknown('c', 1), line('c', 1, status: 'working', text: '还在')]) {
        final h = ChatHost.fromJson(chatReachLine(seat, reach: ChatReach.none))!;
        expect(h.status, ChatStatus.offline);
        expect(h.notReached, isTrue);
        expect(h.unknownDevice, isFalse);
        expect(h.seat, 1);
        expect(h.ask, isNull);
      }
    });

    test('the hub says offline: offline (never unknown device), unless a good line was shown a moment ago', () {
      final h = ChatHost.fromJson(chatReachLine(unknown('d', 2), reach: ChatReach.offline))!;
      expect(h.status, ChatStatus.offline);
      expect(h.error, 'offline');
      final kept = chatReachLine(unknown('d', 2), reach: ChatReach.offline, before: line('d', 7, status: 'working'));
      expect(kept['status'], 'working');
      expect(kept['seat'], 2);
    });

    test('reached, no own line: the good line as it came, else the one shown before, else offline (no reply)', () {
      final good = line('e', 0, status: 'news');
      expect(chatReachLine(good, reach: ChatReach.online), same(good));
      expect(chatReachLine(unknown('e', 0), reach: ChatReach.online, before: line('e', 0, status: 'idle'))['status'], 'idle');
      final m = chatReachLine(unknown('e', 0), reach: ChatReach.online);
      expect(m['status'], 'offline');
      expect(m['error'], 'no reply');
      expect(m['name'], '名e', reason: 'the names the seats keep');
    });
  });

  group('HubChatSource', () {
    // The seats: a (the one asked, its own), b and c on devices a never connected to, d it reaches.
    Map<String, dynamic> seats() => {
          'ok': true,
          'hosts': [line('a', 0, local: true, text: 'a 说'), unknown('b', 1), unknown('c', 2), line('d', 3, status: 'working')],
        };
    final reach = {'a': ChatReach.online, 'b': ChatReach.online, 'c': ChatReach.none, 'd': ChatReach.none};

    test('every seat, each as this one reaches it; only the one that answers could not say is asked itself', () async {
      final hub = FakeHub((id, act, args) async => switch ((id, act)) {
            ('a', 'ls') => seats(),
            ('b', 'ls') => {'ok': true, 'hosts': [line('a', 0), line('b', 0, status: 'needs_you', local: true, text: 'b 自己说')]},
            _ => throw StateError('$id $act'),
          });
      final src = HubChatSource(hub, via: () => 'a', reach: (d) => reach[d]!);
      final b = await src.ls();
      expect([for (final h in b.hosts) h.device], ['a', 'b', 'c', 'd'], reason: 'one seat each, none dropped');
      expect(hub.asked, [('a', 'ls'), ('b', 'ls')]);
      final by = {for (final h in b.hosts) h.device: h};
      expect(by['a']!.status, ChatStatus.idle);
      expect(by['b']!.status, ChatStatus.needsYou);
      expect(by['b']!.last?.text, 'b 自己说');
      expect(by['b']!.seat, 1);
      expect(by['c']!.notReached, isTrue);
      expect(by['d']!.notReached, isTrue, reason: 'the one that answers reaches it; this one does not');
      expect(by['d']!.status, ChatStatus.offline);
    });

    test('without reach: as before (the one that answers alone)', () async {
      final hub = FakeHub((id, act, args) async => seats());
      final b = await HubChatSource(hub, via: () => 'a').ls();
      expect(b.hosts[1].unknownDevice, isTrue);
      expect(hub.asked, [('a', 'ls')]);
    });

    test('a device that does not answer in time does not hold up the table; what was shown of it stays', () async {
      var slow = false;
      final never = Completer<Map<String, dynamic>>();
      final hub = FakeHub((id, act, args) async {
        if (id == 'a') return seats();
        if (slow) return never.future;
        return {'ok': true, 'hosts': [line(id, 0, status: 'working', local: true)]};
      });
      final src = HubChatSource(hub, via: () => 'a', reach: (_) => ChatReach.online, direct: const Duration(milliseconds: 50));
      expect({for (final h in (await src.ls()).hosts) h.device: h.status},
          {'a': ChatStatus.idle, 'b': ChatStatus.working, 'c': ChatStatus.working, 'd': ChatStatus.working});
      slow = true;
      final t = Stopwatch()..start();
      final again = await src.ls();
      expect(t.elapsed, lessThan(const Duration(seconds: 1)), reason: 'b and c asked at once, each cut at 50 ms');
      expect(again.hosts[1].status, ChatStatus.working, reason: 'kept as it was while it does not answer');
      expect(again.hosts[1].unknownDevice, isFalse);
      // Kept only so long: then offline, never unknown device (this one reaches it).
      final fresh = HubChatSource(hub, via: () => 'a', reach: (_) => ChatReach.online, direct: const Duration(milliseconds: 50));
      final first = await fresh.ls();
      expect(first.hosts[1].status, ChatStatus.offline);
      expect(first.hosts[1].error, 'no reply');
    });

    test('a new device answering for all (a reconnect): the table is not greyed while the others are asked', () async {
      var via = 'a';
      var bSlow = false;
      final never = Completer<Map<String, dynamic>>();
      final hub = FakeHub((id, act, args) async {
        if (id == 'a') return {'ok': true, 'hosts': [line('a', 0, local: true), line('b', 1, status: 'working')]};
        if (id == 'x') return {'ok': true, 'hosts': [unknown('a', 0), unknown('b', 1), line('x', 2, local: true)]};
        if (id == 'b' && bSlow) return never.future;
        return {'ok': true, 'hosts': [line(id, 0, status: 'news', local: true)]};
      });
      final src = HubChatSource(hub, via: () => via, reach: (_) => ChatReach.online, direct: const Duration(milliseconds: 50));
      await src.ls();
      via = 'x';
      bSlow = true;
      final b = await src.ls();
      // a asked itself (its own line), b kept as it was while it does not answer, x the one asked.
      expect({for (final h in b.hosts) h.device: h.status}, {'a': ChatStatus.idle, 'b': ChatStatus.working, 'x': ChatStatus.idle});
      expect(b.hosts.where((h) => h.unknownDevice || h.status == ChatStatus.offline), isEmpty);
    });

    test('the chat: from the Host\'s own device when this one reaches it, else by the one that answers; neither: why', () async {
      final hub = FakeHub((id, act, args) async {
        if (act != 'log') throw StateError(act);
        if (id == 'b') return {'ok': true, 'device': 'b', 'rows': [], 'name': 'b 自己'};
        if (id == 'a' && args['device'] == 'c') return {'ok': false, 'error': 'unknown device'};
        if (id == 'a') return {'ok': true, 'device': args['device'], 'rows': [], 'name': 'by a'};
        throw HubException('offline');
      });
      final src = HubChatSource(hub, via: () => 'a', reach: (d) => reach[d]!);
      expect((await src.log('b')).name, 'b 自己');
      expect((await src.log('d')).name, 'by a', reason: 'not reached: by the one that answers');
      await expectLater(src.log('c'), throwsA(isA<ChatException>().having((e) => e.code, 'code', chatNotReached)));
      expect(hub.asked.where((a) => a.$1 == 'c'), isEmpty, reason: 'a device this one does not reach is never asked itself');
    });

    test('the chat of a reached device that does not answer: by the one that answers', () async {
      final hub = FakeHub((id, act, args) async {
        if (id == 'b') throw HubException('offline');
        return {'ok': true, 'device': args['device'], 'rows': [], 'name': 'by a'};
      });
      final src = HubChatSource(hub, via: () => 'a', reach: (_) => ChatReach.online);
      expect((await src.log('b')).name, 'by a');
    });
  });

  test('the words, in three languages: never 「离线」', () {
    for (final (l, short, long) in [
      ('zh', '本机没连上它', '本机没连上它，这里不能和它说话'),
      ('en', "This device isn't connected to it", "This device isn't connected to it, so you can't talk to it here"),
      ('ja', 'この端末はつながっていません', 'この端末はつながっていないので、ここでは話せません'),
    ]) {
      final w = lookupChatL10n(Locale(l));
      expect(w.chatNotReached, short);
      expect(w.chatNotReachedHere, long);
      expect(chatWhyWord(w, chatNotReached, device: 'x'), long);
      expect(w.chatNotReached, isNot(contains(w.chatStatusOffline)));
    }
  });
}
