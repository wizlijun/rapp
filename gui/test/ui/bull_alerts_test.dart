// SF-261213-15: Bull's remaining warnings and errors carry ⚠ or ✕ and a frame; Terminal keeps the plain coloured words.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/access_log.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/linux_firewall.dart';
import 'package:rapp/llm_api.dart';
import 'package:rapp/pages/access_log_section.dart';
import 'package:rapp/pages/local_section.dart';
import 'package:rapp/pages/sync_section.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/replies.dart';
import 'package:rapp/phone/reply_card.dart';
import 'package:rapp/phone/reply_model.dart';
import 'package:rapp/quick/quick_prefs.dart';
import 'package:rapp/quick/quick_sync.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/access_setup.dart';
import 'package:rapp/ui/alert_marks.dart';
import 'package:rapp/ui/diag_sheet.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/llm_settings_row.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_block.dart' show LabelDialog, LabelEdit;
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/unlock.dart';

import '../fakes.dart';
import '../service_client_test.dart' show FakeService, until;
import 'helpers.dart';

const bull = RappTheme.bull;
const terminal = RappTheme.matrix;

/// Terminal's colour scheme error and warning colour: what the plain words were drawn in before shapes came.
Color terminalError() => themeDataFor(terminal).colorScheme.error;
Color terminalWarn() => tokensFor(terminal).warn;

Widget page(RappTheme th, Widget child) => MaterialApp(
      theme: themeDataFor(th),
      home: Scaffold(body: SingleChildScrollView(child: Padding(padding: const EdgeInsets.all(16), child: child))),
    );

/// The words of the Text keyed [k], icons left out.
String wordsOf(WidgetTester tester, Key k) {
  final t = tester.widget<Text>(find.byKey(k));
  return t.data ?? t.textSpan!.toPlainText(includePlaceholders: false);
}

/// Bull's warning: ⚠ inside the keyed Text, in the warning colour, no ✕ frame round it.
void expectBullWarn(WidgetTester tester, Key k, String words) {
  expect(find.byKey(k), findsOneWidget);
  expect(wordsOf(tester, k), words);
  expect(find.descendant(of: find.byKey(k), matching: find.byIcon(alertWarnIcon)), findsOneWidget);
  expect(find.descendant(of: find.byKey(k), matching: find.byIcon(alertFaultIcon)), findsNothing);
  expect(find.ancestor(of: find.byKey(k), matching: find.byKey(const Key('alert-fault-frame'))), findsNothing);
  expect(tester.widget<Text>(find.byKey(k)).style?.color, tokensFor(bull).warn);
}

/// Bull's error: ✕ inside the keyed Text, bold, in a 2 px frame in the warning colour.
void expectBullFault(WidgetTester tester, Key k, String words) {
  expect(find.byKey(k), findsOneWidget);
  expect(wordsOf(tester, k), words);
  expect(find.descendant(of: find.byKey(k), matching: find.byIcon(alertFaultIcon)), findsOneWidget);
  expect(find.descendant(of: find.byKey(k), matching: find.byIcon(alertWarnIcon)), findsNothing);
  final frame = find.ancestor(of: find.byKey(k), matching: find.byKey(const Key('alert-fault-frame')));
  expect(frame, findsOneWidget);
  final border = (tester.widget<DecoratedBox>(frame).decoration as BoxDecoration).border! as Border;
  expect((border.top.width, border.top.color), (alertFaultFrame, tokensFor(bull).warn));
  expect(tester.widget<Text>(find.byKey(k)).style?.fontWeight, FontWeight.w700);
}

/// Terminal: a plain Text of [words] in [colour], no icon, no frame.
void expectTerminalPlain(WidgetTester tester, Key k, String words, Color colour) {
  expect(find.byKey(k), findsOneWidget);
  final t = tester.widget<Text>(find.byKey(k));
  expect(t.data, words, reason: 'a plain Text, not Text.rich');
  expect(t.style?.color, colour);
  expect(find.descendant(of: find.byKey(k), matching: find.byIcon(alertWarnIcon)), findsNothing);
  expect(find.descendant(of: find.byKey(k), matching: find.byIcon(alertFaultIcon)), findsNothing);
  expect(find.byKey(const Key('alert-fault-frame')), findsNothing);
}

void main() {
  // ---- 1. lib/pages/access_log_section.dart ----
  group('access_log_section.dart', () {
    const ts = '2026-11-12T03:04:05.123Z';
    const refusedEvent = {'ts': ts, 'ev': 'auth_fail', 'peer': '5.6.7.8:1', 'path': 'direct', 'reason': 'wrong password'};
    final r = historyRow(refusedEvent);
    final detail = [r.path, r.app, r.duration, r.result].where((s) => s.isNotEmpty).join(' · ');
    const refused = Key('access-log-refused');
    const error = Key('access-log-error');

    Future<void> rows(WidgetTester tester, RappTheme th) async {
      await tester.pumpWidget(page(th, AccessLogSection(
        load: () async => [
          refusedEvent,
          {'ts': ts, 'ev': 'session_start', 'peer': '192.168.1.20:5', 'name': 'MacBook-M4', 'path': 'lan', 'app': 'com.x'},
        ],
        logDir: '/logs/rapp',
        openFolder: (_) async {},
      )));
      await tester.pumpAndSettle();
    }

    Future<void> broken(WidgetTester tester, RappTheme th) async {
      await tester.pumpWidget(page(th, AccessLogSection(load: () async => throw Exception('down'), logDir: null, openFolder: (_) async {})));
      await tester.pumpAndSettle();
    }

    testWidgets('Bull: a refused visit row reads ⚠ before its detail', (tester) async {
      await rows(tester, bull);
      expect(detail, contains('拒绝：wrong password'));
      expectBullWarn(tester, refused, detail);
    });

    testWidgets('Terminal: a refused visit row is plain words in the colour scheme error, no ⚠', (tester) async {
      await rows(tester, terminal);
      expectTerminalPlain(tester, refused, detail, terminalError());
    });

    testWidgets('Bull: a read failure is ✕ in a frame', (tester) async {
      await broken(tester, bull);
      expectBullFault(tester, error, '读取失败：Exception: down');
    });

    testWidgets('Terminal: a read failure is plain words in the colour scheme error, no ✕', (tester) async {
      await broken(tester, terminal);
      expectTerminalPlain(tester, error, '读取失败：Exception: down', terminalError());
    });
  });

  // ---- 2. lib/ui/access_setup.dart ----
  group('access_setup.dart', () {
    const k = Key('access-error');

    Future<void> refused(WidgetTester tester, RappTheme th) async {
      final t = FakeTransport();
      final hub = HubClient(t);
      t.onSend = (cmd) {
        if (cmd['cmd'] == 'set_access') t.emit({'event': 'error', 'error': 'bad key', 'req': cmd['req']});
      };
      await tester.pumpWidget(wrap(AccessSetup(hub: hub, onDone: (_) {}), theme: th));
      await tester.enterText(find.byKey(const Key('access-relay')), 'r:1');
      await tester.enterText(find.byKey(const Key('access-key')), 'nope');
      await tester.pump();
      await tester.tap(find.byKey(const Key('access-go')));
      await tester.runAsync(() => Future<void>.delayed(Duration.zero));
      await tester.pump();
    }

    testWidgets('Bull: an error after 接入 fails is ✕ in a frame', (tester) async {
      await refused(tester, bull);
      expectBullFault(tester, k, 'key 不对');
    });

    testWidgets('Terminal: an error after 接入 fails is plain words in the colour scheme error, no ✕', (tester) async {
      await refused(tester, terminal);
      expectTerminalPlain(tester, k, 'key 不对', terminalError());
    });
  });

  // ---- 3. lib/pages/sync_section.dart ----
  group('sync_section.dart', () {
    late Directory tmp;
    late MainState s;
    const over = Key('sync-size-over');
    const other = Key('sync-other-center-dev2');
    const otherWords = 'mini 上也开着中心服务，各设备可能连到不同的那个，设置会对不上';
    final overWords = '中心服务的数据有 ${bytesText(17 << 20)}，占得比较多，可以清理一下';

    setUp(() {
      tmp = Directory.systemTemp.createTempSync('bull_alerts_sync');
      Directory('${tmp.path}/local').createSync();
      final quick = QuickPrefs.migrate(const []);
      final qs = QuickSync(prefs: quick, localDir: '${tmp.path}/local', device: null)
        ..status = QuickSyncStatus.synced
        ..hostId = 'dev1';
      final sync = _SizedStateSync(tmp.path)
        ..centerNames['dev2'] = 'mini'
        // Over the prefs line (16 MB), the total under 1 GB.
        ..size = {'prefs': 17 << 20};
      s = MainState(
          hub: HubClient(FakeTransport()),
          data: DataDir(tmp.path),
          prefs: UiPrefs(),
          port: FakeSessionPort(),
          quick: quick,
          quickSync: qs,
          stateSync: sync);
    });

    tearDown(() {
      s.dispose();
      tmp.deleteSync(recursive: true);
    });

    Future<void> show(WidgetTester tester, RappTheme th) async {
      await tester.binding.setSurfaceSize(const Size(900, 1400));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      await tester.pumpWidget(page(th, SyncSection(state: s, centers: () async => ['dev1', 'dev2'])));
      await tester.pump();
      await tester.pump();
    }

    testWidgets('Bull: another device also running 中心服务 reads ⚠ before the words', (tester) async {
      await show(tester, bull);
      expectBullWarn(tester, other, otherWords);
    });

    testWidgets('Bull: data over the size limit reads ⚠ before the words', (tester) async {
      await show(tester, bull);
      expectBullWarn(tester, over, overWords);
    });

    testWidgets('Terminal: both lines are plain words in the colour scheme error, no ⚠', (tester) async {
      await show(tester, terminal);
      expectTerminalPlain(tester, other, otherWords, terminalError());
      expectTerminalPlain(tester, over, overWords, terminalError());
    });
  });

  // ---- 4. lib/pages/local_section.dart ----
  group('local_section.dart', () {
    late Directory tmp;
    late FakeService svc;
    late ServiceMonitor m;
    const changed = {'relay_addr': 'vps:22026', 'relay': 'error', 'relay_error': 'key changed', 'has_key': true};
    const k = Key('relay-key-changed');

    setUp(() {
      tmp = Directory.systemTemp.createTempSync('bull_alerts_local');
      Directory('${tmp.path}/local').createSync();
    });

    tearDown(() => tmp.deleteSync(recursive: true));

    Future<void> pump(WidgetTester tester, RappTheme th) async {
      svc = FakeService('tok')..extraStatus = changed;
      await tester.binding.setSurfaceSize(const Size(900, 1600));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async => null);
      addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
      await tester.runAsync(() async {
        await svc.start();
        m = ServiceMonitor(readToken: () async => 'tok', port: svc.port, retry: const Duration(milliseconds: 50));
        m.start();
        await until(() => m.status != null);
      });
      addTearDown(() async {
        m.dispose();
        await tester.runAsync(svc.stop);
      });
      await tester.pumpWidget(wrap(
        SingleChildScrollView(
          child: LocalSection(platform: TargetPlatform.windows, monitor: m, control: null, data: DataDir(tmp.path),
            consoleUsers: () async => 1,
            firewallCheck: ({required port, required localAddresses, bool authorize = false}) async => const FirewallReport()),
        ),
        theme: th,
      ));
      await tester.pump();
    }

    testWidgets('Bull: relay key changed is ✕ 安全变更：中继换了 key in a frame', (tester) async {
      await pump(tester, bull);
      expectBullFault(tester, k, '安全变更：中继换了 key');
      expect(find.text('⚠ 安全变更：中继换了 key'), findsNothing, reason: 'the ⚠ in the words is for the other themes');
    });

    testWidgets('Terminal: relay key changed is the old SelectableText ⚠ 安全变更 in the colour scheme error, no ✕',
        (tester) async {
      await pump(tester, terminal);
      final old = find.byWidgetPredicate((w) => w is SelectableText && w.data == '⚠ 安全变更：中继换了 key');
      expect(old, findsOneWidget);
      expect(tester.widget<SelectableText>(old).style?.color, terminalError());
      expect(find.byKey(k), findsNothing);
      expect(find.byIcon(alertFaultIcon), findsNothing);
      expect(find.byKey(const Key('alert-fault-frame')), findsNothing);
    });
  });

  // ---- 5. lib/ui/llm_settings_row.dart ----
  group('llm_settings_row.dart', () {
    late Directory tmp;
    late MainState s;
    const k = Key('llm-status');

    setUp(() {
      tmp = Directory.systemTemp.createTempSync('bull_alerts_llm');
      Directory('${tmp.path}/local').createSync();
      s = MainState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs(), llmApi: const _FailingLlm());
    });

    tearDown(() {
      s.dispose();
      tmp.deleteSync(recursive: true);
    });

    Future<void> failedTest(WidgetTester tester, RappTheme th) async {
      await tester.pumpWidget(page(th, LlmSettingsRow(state: s, style: const TextStyle(fontSize: 14))));
      await tester.enterText(find.byKey(const Key('llm-url')), 'localhost:28001');
      await tester.enterText(find.byKey(const Key('llm-key')), 'wrong');
      await tester.tap(find.byKey(const Key('llm-test')));
      await tester.pump();
    }

    testWidgets('Bull: a failed key test is ✕ in a frame', (tester) async {
      await failedTest(tester, bull);
      expectBullFault(tester, k, 'key 不对');
    });

    testWidgets('Terminal: a failed key test is plain words in the colour scheme error, no ✕', (tester) async {
      await failedTest(tester, terminal);
      expectTerminalPlain(tester, k, 'key 不对', terminalError());
    });
  });

  // ---- 6. lib/ui/session_block.dart LabelDialog ----
  group('session_block.dart LabelDialog', () {
    const k = Key('label-error');
    const why = '设备不在线，没改成';

    Future<void> refused(WidgetTester tester, RappTheme th) async {
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(th),
        home: Scaffold(
          body: LabelDialog(
            edit: LabelEdit(
              label: null,
              defaultTitle: 'Safari',
              save: (a, b) => Future<void>.error(why),
              reset: () async {},
              say: (_) {},
            ),
          ),
        ),
      ));
      await tester.enterText(find.byKey(const Key('label-title')), '构建');
      await tester.tap(find.byKey(const Key('label-save')));
      await tester.pump();
    }

    testWidgets('Bull: an error is ✕ in a frame', (tester) async {
      await refused(tester, bull);
      expectBullFault(tester, k, why);
    });

    testWidgets('Terminal: an error is plain words in the colour scheme error, no ✕', (tester) async {
      await refused(tester, terminal);
      expectTerminalPlain(tester, k, why, terminalError());
    });
  });

  // ---- 7. lib/phone/reply_card.dart ----
  group('reply_card.dart', () {
    late Directory tmp;
    late MainState s;
    late _Replies r;
    const k = Key('reply-failed');
    const word = '没成功，进去看看';
    const id = 'term\nm1\nterm:pty:a';

    setUp(() {
      tmp = Directory.systemTemp.createTempSync('bull_alerts_reply');
      s = MainState(
          hub: HubClient(FakeTransport()),
          data: DataDir(tmp.path),
          prefs: UiPrefs(),
          port: FakeSessionPort(),
          unlockStore: UnlockStore(supported: false, memory: false),
          termPort: FakeTermSessionPort());
      r = _Replies(s)..outcomes[id] = const ReplyOutcome(word, failed: true);
    });

    tearDown(() {
      r.dispose();
      s.dispose();
      tmp.deleteSync(recursive: true);
    });

    Future<void> failed(WidgetTester tester, RappTheme th) async {
      const item = HomeItem(
        kind: HomeKind.waiting,
        id: id,
        lamp: Lamp.active,
        what: '在等确认',
        program: 'claude',
        device: 'mini',
        line: 'x',
        since: 1,
        button: HomeButton.goLook,
        sessionKey: 'm1/a',
        seq: 1,
      );
      const reply = CardReply(ReplyKind.approve,
          target: ReplyTarget('m1', 'term:pty:a'), seq: 1, allow: ['1'], deny: ['Esc'], quote: 'ls');
      await tester.pumpWidget(MediaQuery(
        data: const MediaQueryData(size: Size(390, 844)),
        child: page(th, ReplyActions(item: item, reply: reply, replies: r, onGoLook: () {})),
      ));
    }

    testWidgets('Bull: a failed reply word reads ⚠ before the words', (tester) async {
      await failed(tester, bull);
      expectBullWarn(tester, k, word);
      expect(find.text('进去看'), findsOneWidget);
    });

    testWidgets('Terminal: a failed reply word is plain words in the warning colour, no ⚠', (tester) async {
      await failed(tester, terminal);
      expectTerminalPlain(tester, k, word, terminalWarn());
    });
  });

  // ---- 8. lib/ui/diag_sheet.dart ----
  group('diag_sheet.dart', () {
    const run = '20261213-150000';
    const note = Key('diag-note-3');
    const logFailed = Key('diag-log-failed');

    Map<String, dynamic> answer(Map<String, dynamic> b) => switch (b['act']) {
          'start' => {'ok': true, 'run': run, 'tool': 'claude'},
          'log' => {
              'ok': true,
              'records': [
                {
                  'ts': DateTime(2026, 12, 13, 15, 9).millisecondsSinceEpoch ~/ 1000, 'run': run, 'plan': 1,
                  'title': '暂停 Host 的每小时备份', 'ok': false, 'error': '方案刚改过，再看一眼', 'by': {'via': 'app'},
                },
              ],
            },
          _ => b['run'] == null
              ? {'ok': true, 'state': 'none'}
              : {
                  'ok': true,
                  'run': run,
                  'tool': 'claude',
                  'term': 't9',
                  'state': 'ready',
                  'summary': 'Host 的周报很慢',
                  'plans': [
                    {
                      'n': 3, 'title': '暂停 Host 的周报', 'why': '周报很慢', 'effect': '周报停掉', 'kind': 'pause_host_cron',
                      'jobs': ['weekly'], 'runnable': false, 'note': '定时任务里没有 weekly',
                    },
                  ],
                },
        };

    Future<void> settle(WidgetTester tester) async {
      for (var i = 0; i < 5; i++) {
        await tester.pump();
      }
    }

    Future<void> open(WidgetTester tester, RappTheme th) async {
      tester.view.physicalSize = const Size(1000, 1400);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(wrap(
        Builder(
          builder: (c) => TextButton(
            key: const Key('opener'),
            onPressed: () => showDialog<void>(
              context: c,
              builder: (_) => DiagSheet(name: 'mini', ask: (b) async => answer(b), now: () => DateTime(2026, 12, 13, 15, 5)),
            ),
            child: const Text('open'),
          ),
        ),
        theme: th,
      ));
      await tester.tap(find.byKey(const Key('opener')));
      await settle(tester);
    }

    Future<void> openLog(WidgetTester tester) async {
      await tester.tap(find.byKey(const Key('diag-log')));
      await settle(tester);
    }

    Future<void> close(WidgetTester tester) async {
      await tester.tap(find.byKey(const Key('diag-log-close')));
      await settle(tester);
      await tester.tap(find.byKey(const Key('diag-close')));
      await settle(tester);
      await tester.pump(const Duration(seconds: 1));
    }

    testWidgets('Bull: a pause plan that cannot run has its note as ⚠ before the words', (tester) async {
      await open(tester, bull);
      expectBullWarn(tester, note, '定时任务里没有 weekly');
      await openLog(tester);
      await close(tester);
    });

    testWidgets('Bull: a failed entry in 执行记录 reads ⚠ 没成', (tester) async {
      await open(tester, bull);
      await openLog(tester);
      expectBullWarn(tester, logFailed, '没成');
      await close(tester);
    });

    testWidgets('Terminal: the note and 没成 are plain words in the warning colour, no ⚠', (tester) async {
      await open(tester, terminal);
      expectTerminalPlain(tester, note, '定时任务里没有 weekly', terminalWarn());
      await openLog(tester);
      expectTerminalPlain(tester, logFailed, '没成', terminalWarn());
      await close(tester);
    });
  });

  testWidgets('alert_marks.dart Bull: the ⚠ is as big as the words where it is placed, not where it was made (trust_page)',
      (tester) async {
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(bull, textSize: 13, platform: TargetPlatform.macOS),
      // Made above the Scaffold, as trust_page does: MaterialApp's own default style there is 48.
      home: Builder(builder: (outside) {
        final warning = alertText(outside, '放行记录读不了', key: const Key('outside-made'));
        return Scaffold(body: Center(child: warning));
      }),
    ));
    final icon = find.descendant(of: find.byKey(const Key('outside-made')), matching: find.byIcon(alertWarnIcon));
    final words = DefaultTextStyle.of(tester.element(find.byKey(const Key('outside-made')))).style.fontSize!;
    // ignore: avoid_print
    print('⚠ ${tester.getSize(icon)} beside words of $words');
    expect(tester.getSize(icon).height, words + 1);
  });
}

/// A center service that says how much it keeps (§7.10).
class _SizedStateSync extends FakeStateSync {
  _SizedStateSync(super.localDir);
  Map<String, int> size = const {};
  @override
  Map<String, int> get centerSize => size;
}

/// A gateway that refuses the key.
class _FailingLlm extends LlmApi {
  const _FailingLlm();
  @override
  Future<LlmProbe> probe(LlmEndpoint e) async => const LlmProbeFailed('key 不对');
}

/// Replies whose outcome the test sets.
class _Replies extends PhoneReplies {
  _Replies(super.state);
  final outcomes = <String, ReplyOutcome>{};
  @override
  ReplyOutcome? outcomeOf(String itemId) => outcomes[itemId];
}
