// The character round table's feed (iOS spec §6, plan Task 10): what the page is given each time, made from the hub's own
// data — the boards as they came, the seats this phone does not reach kept grey, an error said by its kind.
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/char_table/feed.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_source.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/hub_client.dart';

import '../fakes.dart';

/// The hub, its `chat` answered by [answer].
class _Hub extends HubClient {
  _Hub(this.answer) : super(FakeTransport());
  final Future<Map<String, dynamic>> Function(String id, String act) answer;

  @override
  Future<Map<String, dynamic>> chat(String id, String act, Map<String, Object?> args) => answer(id, act);
}

Map<String, Object?> _line(String d, int seat, {bool local = false}) => {
      'device': d,
      'device_name': 'dev-$d',
      'name': 'Host$d',
      'status': 'idle',
      'seat': seat,
      'local': local,
      'last': {'at': 1, 'text': '$d 说', 'who': 'host'},
    };

void main() {
  test('a board keeps the map it came from', () {
    final chat = {'first': 6, 'honor': 'a', 'lead': 'a', 'hosts': [_line('a', 0)], 'later': 'kept'};
    expect(ChatBoard.fromJson(chat).raw, chat);
    final metric = {
      'metrics': [
        {'who': 'a', 'name': 'load', 'abbr': 'LD', 'value': 40, 'extra': 1}
      ],
      'pick': {'a': ['load']},
    };
    expect(MetricBoard.fromJson(metric).raw, metric);
    expect(const ChatBoard().raw, isEmpty, reason: 'a board made in code came from no map');
    expect(const MetricBoard().raw, isEmpty);
    expect(ChatBoard.fromJson('not a map').raw, isEmpty);
  });

  test("the fixture's board and bars give the fixture's feed", () {
    final fixture = jsonDecode(File('test/fixtures/char_table/ios-feed.json').readAsStringSync()) as Map<String, Object?>;
    final feed = charTableFeed(board: ChatBoard.fromJson(fixture['chat']), metric: MetricBoard.fromJson(fixture['metric']));
    expect(jsonEncode(feed), jsonEncode(fixture));
  });

  test('a seat this device does not reach is fed as not reached', () async {
    // a answers for all; x sits at the table but is not in this phone's hub list.
    final hub = _Hub((id, act) async => switch ((id, act)) {
          ('a', 'ls') => {
              'ok': true,
              'first': 6,
              'hosts': [_line('a', 0, local: true), _line('x', 1)],
            },
          _ => throw StateError('$id $act'),
        });
    final reach = {'a': ChatReach.online, 'x': ChatReach.none};
    final board = await HubChatSource(hub, via: () => 'a', reach: (d) => reach[d]!).ls();
    final feed = charTableFeed(board: board);
    final hosts = ((feed['chat'] as Map)['hosts'] as List).cast<Map>();
    final x = hosts.singleWhere((h) => h['device'] == 'x');
    expect(x['error'], 'not reached');
    expect(x['status'], 'offline');
    expect(hosts.singleWhere((h) => h['device'] == 'a')['error'], isNull);
    expect(feed['metric'], isEmpty, reason: 'no bars yet: an empty map, not null');
    expect(feed['error'], isNull);
  });

  test('none online is said as none_online', () {
    final feed = charTableFeed(board: const ChatBoard(), error: CharTableError.noneOnline, message: 'None of your computers is online.');
    expect(feed['error'], {'kind': 'none_online', 'message': 'None of your computers is online.'});
    expect({for (final e in CharTableError.values) e: charTableFeed(board: const ChatBoard(), error: e)['error']}, {
      CharTableError.hub: {'kind': 'hub', 'message': ''},
      CharTableError.noneOnline: {'kind': 'none_online', 'message': ''},
      CharTableError.failed: {'kind': 'failed', 'message': ''},
      CharTableError.timeout: {'kind': 'timeout', 'message': ''},
    });
    expect(feed['v'], 1);
    expect(feed['chat'], isEmpty);
  });
}
