// 能力目录页 (who-directory spec §7.6): read-only, one group per device, the services' states, nothing the Host alone uses.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/state/state_link.dart';
import 'package:rapp/state/who_dir.dart';
import 'package:rapp/ui/who_page.dart';

import 'helpers.dart';

/// Answers `GET /who/v1/all` from replies put in beforehand, in order; notes every call.
class FakeWho extends StateLink {
  FakeWho({bool has = true}) : super(Uri.parse('http://fake')) {
    who = has;
  }
  final replies = <(int, Object?)>[];
  final calls = <String>[];

  /// The next call throws, as a dropped connection does.
  bool throwNext = false;

  @override
  Future<(int, Object?)> call(String method, String path, {Map<String, String>? query, Object? body}) async {
    calls.add('$method $path');
    if (throwNext) {
      throwNext = false;
      throw const StateLinkError(0);
    }
    if (replies.isEmpty) return (500, null);
    return replies.removeAt(0);
  }
}

final now = DateTime(2026, 12, 14, 10, 32);
int ms(DateTime t) => t.millisecondsSinceEpoch;

Map<String, Object?> entry(Map<String, Object?> rec) => {'v': 1, 'at': ms(now), 'rec': rec};

Map<String, Object?> table({Map<String, Object?> extra = const {}}) => {
      'store': 's1',
      'seq': 9,
      'entries': {
        'host:250068177': entry({
          'device': '250068177',
          'device_name': 'MacBook',
          'name': '森·太一',
          'scope': '个人电脑：写作、记账',
          'duties': [
            {'id': 'terms', 'text': '这台 Mac 上所有终端，卡住、出错的由我管', 'approved': '2026-12-10'},
            {'id': 'usage', 'text': '每天记 AI 用量', 'approved': '2026-12-11'},
          ],
        }),
        'svc:250068177:asr': entry({
          'device': '250068177',
          'name': 'asr',
          'title': '语音转文字',
          'does': '把录音转成文字',
          'input': '一段录音的路径',
          'output': '同名的 .txt 放在录音旁边',
          'runs_in': {'term': 'asr'},
          'ports': [8790],
          'check': {'port': 8790},
          'start': 'cd ~/asr && ./run.sh',
          'how': 'curl -F f=@a.wav localhost:8790',
          'ask_owner': true,
        }),
        'svc:250068177:mail': entry({
          'device': '250068177',
          'name': 'mail',
          'title': '发票收件',
          'does': '收发票邮件',
          'runs_in': {'app': 'Mail'},
          'check': {'app': 'Mail'},
        }),
        'svc:250068177:photos': entry({
          'device': '250068177',
          'name': 'photos',
          'title': '照片整理',
          'does': '把照片按日子分好',
          'runs_in': {'term': 'photos'},
          'check': {'term': 'photos'},
        }),
        'host:111111111': entry({'device': '111111111', 'device_name': 'Studio', 'name': '阿明', 'duties': []}),
        ...extra,
      },
      'seen': {
        'svc:250068177:asr': {'state': 'up', 'at': ms(DateTime(2026, 12, 14, 10, 15))},
        'svc:250068177:mail': {'state': 'down', 'at': ms(DateTime(2026, 12, 14, 9, 40))},
      },
    };

void main() {
  late WhoDir dir;
  late FakeWho link;

  // Made in each test's own zone: a widget test's fake clock cannot finish what a future from outside it waits on.
  void make() {
    dir = WhoDir(clock: () => now);
    addTearDown(dir.dispose);
    link = FakeWho();
  }

  Future<void> show(WidgetTester tester) async {
    await tester.binding.setSurfaceSize(const Size(900, 1400));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    await tester.pumpWidget(wrap(WhoPage(dir: dir, nameOf: (id) => '设备$id', now: () => now)));
    await tester.pump();
  }

  Finder inGroup(String device, String text) =>
      find.descendant(of: find.byKey(Key('who-group-$device')), matching: find.textContaining(text));
  Finder svc(String id) => find.byKey(Key('who-svc-$id'));
  Finder inSvc(String id, String text) => find.descendant(of: svc(id), matching: find.textContaining(text));

  testWidgets('groups by device with scope and duties', (tester) async {
    make();
    link.replies.add((200, table()));
    await dir.attach(link);
    await show(tester);
    expect(link.calls, ['GET /who/v1/all']);
    expect(find.text('能力目录'), findsOneWidget);
    expect(find.text('目录 12-14 10:32 的样子'), findsOneWidget);
    expect(inGroup('250068177', '森·太一 · MacBook (250068177)'), findsOneWidget);
    expect(inGroup('250068177', '范围：个人电脑：写作、记账'), findsOneWidget);
    expect(inGroup('250068177', '这台 Mac 上所有终端，卡住、出错的由我管'), findsOneWidget);
    expect(inGroup('250068177', '每天记 AI 用量'), findsOneWidget);
    for (final id in ['asr', 'mail', 'photos']) {
      expect(find.descendant(of: find.byKey(const Key('who-group-250068177')), matching: svc('svc:250068177:$id')), findsOneWidget);
    }
    // The other device: its own group, nothing of the first one's.
    expect(inGroup('111111111', '阿明 · Studio (111111111)'), findsOneWidget);
    expect(inGroup('111111111', '职责：还没有'), findsOneWidget);
    expect(inGroup('111111111', '服务：还没有'), findsOneWidget);
    expect(inGroup('111111111', '语音转文字'), findsNothing);
    // Read-only: nothing to edit or remove.
    expect(find.byType(TextField), findsNothing);
    expect(find.byType(FilledButton), findsNothing);
  });

  testWidgets('a service with no Host entry is grouped under its device', (tester) async {
    make();
    link.replies.add((200, table(extra: {
      'svc:222222222:tts': entry({'device': '222222222', 'name': 'tts', 'title': '念字', 'does': '把字念出来', 'runs_in': {'other': 'launchd 的 com.x.tts'}, 'check': {'process': 'tts'}}),
    })));
    await dir.attach(link);
    await show(tester);
    expect(inGroup('222222222', '设备222222222 (222222222)'), findsOneWidget);
    expect(inGroup('222222222', '这台没有 Host'), findsOneWidget);
    expect(inSvc('svc:222222222:tts', 'launchd 的 com.x.tts'), findsOneWidget);
  });

  testWidgets('service row states', (tester) async {
    make();
    link.replies.add((200, table(extra: {
      'svc:111111111:sum': entry({'device': '111111111', 'name': 'sum', 'title': '摘要', 'does': '写摘要', 'runs_in': {'term': 'sum'}, 'check': {'term': 'sum'}}),
    })..['seen'] = {
        ...(table()['seen'] as Map<String, Object?>),
        'svc:111111111:sum': {'state': 'up', 'at': ms(now.subtract(const Duration(hours: 3)))},
      }));
    await dir.attach(link);
    await show(tester);
    expect(inSvc('svc:250068177:asr', '语音转文字'), findsOneWidget);
    expect(inSvc('svc:250068177:asr', '终端「asr」'), findsOneWidget);
    expect(inSvc('svc:250068177:asr', ':8790'), findsOneWidget);
    expect(inSvc('svc:250068177:asr', '在跑 · 10:15 核对'), findsOneWidget);
    expect(inSvc('svc:250068177:mail', 'app「Mail」'), findsOneWidget);
    expect(inSvc('svc:250068177:mail', '停了 · 09:40 核对'), findsOneWidget);
    expect(inSvc('svc:250068177:photos', '没核对过'), findsOneWidget);
    expect(inSvc('svc:111111111:sum', '在跑 · 3 小时没核对了'), findsOneWidget);
  });

  testWidgets('hides how and start', (tester) async {
    make();
    link.replies.add((200, table()));
    await dir.attach(link);
    await show(tester);
    // Folded: only the one line.
    expect(find.textContaining('把录音转成文字'), findsNothing);
    await tester.tap(svc('svc:250068177:asr'));
    await tester.pump();
    expect(inSvc('svc:250068177:asr', '把录音转成文字'), findsOneWidget);
    expect(inSvc('svc:250068177:asr', '一段录音的路径'), findsOneWidget);
    expect(inSvc('svc:250068177:asr', '同名的 .txt 放在录音旁边'), findsOneWidget);
    expect(inSvc('svc:250068177:asr', '每次都先问你'), findsOneWidget);
    // For the Host that runs it only.
    expect(find.textContaining('run.sh'), findsNothing);
    expect(find.textContaining('curl'), findsNothing);
    // ask_owner unset: not said.
    await tester.tap(svc('svc:250068177:mail'));
    await tester.pump();
    expect(inSvc('svc:250068177:mail', '收发票邮件'), findsOneWidget);
    expect(inSvc('svc:250068177:mail', '每次都先问你'), findsNothing);
    // A second tap folds it again.
    await tester.tap(svc('svc:250068177:asr'));
    await tester.pump();
    expect(find.textContaining('把录音转成文字'), findsNothing);
  });

  testWidgets('offline says so', (tester) async {
    make();
    link.replies.add((200, table()));
    await dir.attach(link);
    await show(tester);
    expect(find.textContaining('语音转文字'), findsOneWidget);
    // Unreachable: says so, and shows nothing from before.
    dir.detach(reachable: false);
    await tester.pump();
    expect(find.text('中心服务连不上'), findsOneWidget);
    expect(find.textContaining('语音转文字'), findsNothing);
    // No center service in use: says that, not a fault (as the CLI does).
    dir.detach(reachable: true);
    await tester.pump();
    expect(find.text('没有在用中心服务'), findsOneWidget);
    expect(find.text('中心服务连不上'), findsNothing);
    // Connected, but the table could not be read.
    link.replies.add((500, null));
    await dir.attach(link);
    await tester.pump();
    expect(find.text('中心服务连不上'), findsOneWidget);
    // An older center service: no directory there.
    await dir.attach(FakeWho(has: false));
    await tester.pump();
    expect(find.textContaining('中心服务的版本还没有能力目录'), findsOneWidget);
    expect(find.text('中心服务连不上'), findsNothing);
  });

  testWidgets('a reconnect keeps what is shown', (tester) async {
    make();
    link.replies.add((200, table()));
    await dir.attach(link);
    await show(tester);
    dir.suspend();
    await tester.pump();
    expect(find.textContaining('语音转文字'), findsOneWidget);
    expect(find.text('中心服务连不上'), findsNothing);
  });

  testWidgets('refreshes on who.changed', (tester) async {
    make();
    link.replies.add((200, table()));
    await dir.attach(link);
    await show(tester);
    expect(find.textContaining('念字'), findsNothing);
    link.replies.add((200, table(extra: {
      'svc:111111111:tts': entry({'device': '111111111', 'name': 'tts', 'title': '念字', 'does': '把字念出来', 'runs_in': {'term': 'tts'}, 'check': {'term': 'tts'}}),
    })));
    dir.onPush({'what': 'who.changed', 'id': 'svc:111111111:tts', 'v': 1});
    await dir.settled;
    await tester.pump();
    expect(inGroup('111111111', '念字'), findsOneWidget);
    // who.seen as well; another builtin's push is not ours.
    final t = table();
    (t['seen'] as Map<String, Object?>)['svc:250068177:asr'] = {'state': 'down', 'at': ms(DateTime(2026, 12, 14, 10, 30))};
    link.replies.add((200, t));
    dir.onPush({'what': 'pins.item'});
    await dir.settled;
    expect(link.calls, hasLength(2));
    dir.onPush({'what': 'who.seen', 'ids': ['svc:250068177:asr']});
    await dir.settled;
    await tester.pump();
    expect(link.calls, hasLength(3));
    expect(inSvc('svc:250068177:asr', '停了 · 10:30 核对'), findsOneWidget);
  });

  test('WhoDir is not in the sync list', () async {
    make();
    link.replies.add((200, table()));
    await dir.attach(link);
    expect(dir.items, isEmpty);
    expect(dir.supported, isTrue);
    expect(dir.reachable, isTrue);
    expect(dir.all?['seq'], 9);
  });

  test('a call that throws reads as unreachable', () async {
    make();
    link.throwNext = true;
    await dir.attach(link);
    expect(dir.reachable, isFalse);
    expect(dir.all, isNull);
    // The next push reads it again.
    link.replies.add((200, table()));
    dir.onPush({'what': 'who.changed', 'id': 'host:111111111', 'v': 2});
    await dir.settled;
    expect(dir.reachable, isTrue);
    expect(dir.all, isNotNull);
  });

  test('a push while not attached reads nothing', () async {
    make();
    dir.onPush({'what': 'who.changed', 'id': 'host:111111111', 'v': 2});
    await dir.settled;
    expect(link.calls, isEmpty);
    await dir.attach(FakeWho(has: false));
    dir.onPush({'what': 'who.changed', 'id': 'host:111111111', 'v': 2});
    await dir.settled;
    expect(dir.supported, isFalse);
  });
}
