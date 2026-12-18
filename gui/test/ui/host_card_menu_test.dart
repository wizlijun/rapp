import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/components_model.dart';
import 'package:rapp/host_presence.dart';
import 'package:rapp/host_settings_model.dart';
import 'package:rapp/hub_client.dart' show TermPs, TermRow;
import 'package:rapp/paths.dart';
import 'package:rapp/ui/card_detail.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/card_menu.dart';
import 'package:rapp/ui/components_page.dart';
import 'package:rapp/ui/host_card_menu.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/who_page.dart';

class _State extends MainState {
  _State(Directory tmp) : super(hub: null, data: DataDir(tmp.path), prefs: UiPrefs());
  final log = <String>[];
  final said = <String>[];
  Object? endError;

  /// The Host's terminal as the device lists it now, and its state.
  String? hostTerm = 'term:pty:7';
  TermPs? ps;

  /// What each 重新上岗 answers, in turn.
  final restartReplies = <HostActResult>[];
  final restarts = <String>[];

  @override
  Future<HostActResult?> restartHost(String deviceId, {bool reveal = true}) async {
    restarts.add(deviceId);
    return restartReplies.removeAt(0);
  }

  /// The device's components, as 下岗 from the menu reaches them.
  ComponentsSource? components;

  @override
  ComponentsSource? hostComponentsOf(String deviceId) => components;

  /// How the Host is now.
  HostKind kind = HostKind.on;

  final onboards = <String>[];

  @override
  Future<HostActResult?> onboardHost(String deviceId, {bool reveal = true}) async {
    onboards.add(deviceId);
    return const HostActResult(ok: true);
  }

  @override
  HostPresence? hostPresenceOf(String deviceId) => HostPresence(kind, '小明', termId: 'term:pty:7');

  @override
  TermRow? hostRowOf(String deviceId) => switch (hostTerm) {
        final id? => TermRow(id, 'host', 'claude', null, 1, 0, 1, false, false, hostAgent: true, ps: ps),
        _ => null,
      };

  @override
  Future<void> endTerm(String key) async {
    log.add('end $key');
    if (endError != null) throw endError!;
  }

  @override
  void say(String words) => said.add(words);
}

class _Source extends ChangeNotifier implements ComponentsSource {
  _Source(this.log, this.replies);
  final List<String> log;
  final List<Object> replies; // ComponentSet, a Future<ComponentSet>, or a thrown error
  @override
  String get deviceName => 'mini';
  @override
  String? get deviceId => 'd1';
  @override
  List<ComponentItem>? get items => const [ComponentItem(id: 'host', name: 'Host', on: true, rev: 3)];
  @override
  bool get old => false;
  @override
  bool get offline => false;
  @override
  Future<void> refresh() async {}
  @override
  Future<ComponentSet> set(String component, {bool? on, Map<String, dynamic>? config, int? rev}) async {
    log.add('set $on rev=$rev');
    final r = replies.removeAt(0);
    if (r is ComponentSet) return r;
    if (r is Future<ComponentSet>) return r;
    throw r;
  }
}

ComponentSet _ok() => const ComponentSet(ComponentItem(id: 'host', name: 'Host', rev: 4));
ComponentSet _stale(int rev) => ComponentSet(ComponentItem(id: 'host', name: 'Host', on: true, rev: rev), stale: true);

void main() {
  late Directory tmp;
  late _State st;
  late _Source src;
  late BuildContext ctx;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('host_card_menu');
    st = _State(tmp);
    addTearDown(st.dispose);
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  Future<void> open(WidgetTester tester, List<Object> replies) async {
    src = _Source(st.log, replies);
    await tester.pumpWidget(MaterialApp(theme: themeDataFor(RappTheme.matrix), home: Builder(builder: (c) {
      ctx = c;
      return const SizedBox();
    })));
  }

  Object? hubError;
  Future<void> start(WidgetTester tester) => retireHost(ctx, st, 'd1', source: src, endOnDevice: (d, t) async {
        st.log.add('hub-end $d/$t');
        if (hubError != null) throw hubError!;
      });

  final detail = CardDetail(lines: cardLines(title: '小明', kind: CardKind.cli));

  testWidgets('host_card_menu_shape', (tester) async {
    final m = hostCardMenu(st, 'd1', detail: detail);
    expect(m.primary!.key, const Key('host-menu-settings'));
    expect(m.primary!.label, '设置…');
    // 退出 last, as on every card (SF-261215-01).
    expect(m.destructive.map((a) => (a.key, a.label)),
        [(const Key('host-menu-retire'), '下岗…'), (const Key('menu-quit'), '退出')]);
    // 重新上岗… among its own rows; 下岗… stays last.
    expect(m.actions.map((a) => (a.key, a.label)), [
      (const Key('host-menu-restart'), '重新上岗…'),
      (const Key('host-menu-adopt'), '接管终端…'),
      (const Key('host-menu-who'), '能力目录'),
    ]);
    // It follows its device's column: no projects part (card-menu spec §5.2).
    expect(m.projects, isNull);
  });

  // apply-now spec §4: 重新上岗 while it is at work, 立即上岗 while it is not.
  testWidgets('a Host not at work: 立即上岗, not 重新上岗', (tester) async {
    for (final k in [HostKind.starting, HostKind.failed, HostKind.off]) {
      st.kind = k;
      expect(hostCardMenu(st, 'd1', detail: detail).actions.map((a) => (a.key, a.label)),
          [(const Key('host-menu-onboard'), '立即上岗'), (const Key('host-menu-adopt'), '接管终端…'), (const Key('host-menu-who'), '能力目录')],
          reason: '$k');
    }
    await open(tester, const []);
    st.kind = HostKind.failed;
    unawaited(showCardMenu(ctx, const Offset(100, 100), hostCardMenu(st, 'd1', detail: detail)));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-menu-onboard')));
    await tester.pumpAndSettle();
    expect(st.onboards, ['d1']);
    expect(st.said, ['小明上岗了']);
  });

  // SF-261213-22: what left the device menu is all here. 设置 and 下岗 always; 立即上岗 or 重新上岗 by how it is.
  testWidgets('the card menu has 设置, 立即上岗 / 重新上岗 and 下岗', (tester) async {
    await open(tester, const []);
    final seen = <String>{};
    for (final k in [HostKind.on, HostKind.starting, HostKind.failed, HostKind.off]) {
      st.kind = k;
      unawaited(showCardMenu(ctx, const Offset(100, 100), hostCardMenu(st, 'd1', detail: detail)));
      await tester.pumpAndSettle();
      final menu = find.byKey(const Key('card-menu'));
      expect(find.descendant(of: menu, matching: find.text('设置…')), findsOneWidget, reason: '$k');
      expect(find.descendant(of: menu, matching: find.text('下岗…')), findsOneWidget, reason: '$k');
      final work = k == HostKind.on ? '重新上岗…' : '立即上岗';
      expect(find.descendant(of: menu, matching: find.text(work)), findsOneWidget, reason: '$k');
      seen.addAll(['设置…', '下岗…', work]);
      Navigator.of(ctx).pop();
      await tester.pumpAndSettle();
    }
    expect(seen, {'设置…', '下岗…', '立即上岗', '重新上岗…'});
  });

  // who-directory spec §7.6: the same menu on a computer and a phone.
  testWidgets('host menu has 能力目录', (tester) async {
    await open(tester, const []);
    for (final k in [HostKind.on, HostKind.off]) {
      st.kind = k;
      unawaited(showCardMenu(ctx, const Offset(100, 100), hostCardMenu(st, 'd1', detail: detail)));
      await tester.pumpAndSettle();
      expect(find.descendant(of: find.byKey(const Key('card-menu')), matching: find.text('能力目录')), findsOneWidget, reason: '$k');
      Navigator.of(ctx).pop();
      await tester.pumpAndSettle();
    }
    unawaited(showCardMenu(ctx, const Offset(100, 100), hostCardMenu(st, 'd1', detail: detail)));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-menu-who')));
    await tester.pumpAndSettle();
    expect(find.byType(WhoPage), findsOneWidget);
    // No center service in this state: the page says so.
    expect(find.text('没有在用中心服务'), findsOneWidget);
  });

  testWidgets('retire_from_menu_asks_first', (tester) async {
    await open(tester, [_ok()]);
    st.components = src;
    unawaited(showCardMenu(ctx, const Offset(100, 100), hostCardMenu(st, 'd1', detail: detail)));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-menu-retire')));
    await tester.pumpAndSettle();
    expect(find.text(hostRetireQuestion('小明')), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-retire-cancel')));
    await tester.pumpAndSettle();
    expect(st.log, isEmpty);
  });

  testWidgets('retire confirm text; cancel does nothing', (tester) async {
    await open(tester, [_ok()]);
    final f = start(tester);
    await tester.pumpAndSettle();
    expect(find.text(hostRetireQuestion('小明')), findsOneWidget);
    expect(find.textContaining('让小明下岗？它的终端会关掉，正在做的会停下。目录、档案、它开的终端都留着'), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-retire-cancel')));
    await tester.pumpAndSettle();
    await f;
    expect(st.log, isEmpty);
  });

  testWidgets('retire order: set then endTerm', (tester) async {
    await open(tester, [_ok()]);
    final f = start(tester);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-retire-ok')));
    await tester.pumpAndSettle();
    await f;
    expect(st.log, ['set false rev=3', 'hub-end d1/term:pty:7', 'end d1/term:pty:7']);
  });

  testWidgets('ends the Host terminal there is at the confirm, not the one when the menu opened', (tester) async {
    await open(tester, [_ok()]);
    final f = start(tester);
    await tester.pumpAndSettle();
    // The component opened another one meanwhile.
    st.hostTerm = 'term:pty:8';
    await tester.tap(find.byKey(const Key('host-retire-ok')));
    await tester.pump();
    // Switched off, its row is no longer marked: the one read before is still the one ended.
    st.hostTerm = null;
    await tester.pumpAndSettle();
    await f;
    expect(st.log, ['set false rev=3', 'hub-end d1/term:pty:8', 'end d1/term:pty:8']);
  });

  testWidgets('stale retries once on the new rev', (tester) async {
    await open(tester, [_stale(5), _ok()]);
    final f = start(tester);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-retire-ok')));
    await tester.pumpAndSettle();
    await f;
    expect(st.log, ['set false rev=3', 'set false rev=5', 'hub-end d1/term:pty:7', 'end d1/term:pty:7']);
  });

  testWidgets('stale twice says why and ends nothing', (tester) async {
    await open(tester, [_stale(5), _stale(6)]);
    final f = start(tester);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-retire-ok')));
    await tester.pumpAndSettle();
    await f;
    expect(st.log, ['set false rev=3', 'set false rev=5']);
    expect(st.said, ['没能下岗：组件刚被改过，请再试一次']);
  });

  testWidgets('set fails: no endTerm, says why', (tester) async {
    await open(tester, ['离线']);
    final f = start(tester);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-retire-ok')));
    await tester.pumpAndSettle();
    await f;
    expect(st.log, ['set false rev=3']);
    expect(st.said.single, contains('离线'));
  });

  testWidgets('the device refuses to end the terminal: says so, no record cleanup', (tester) async {
    await open(tester, [_ok()]);
    hubError = '忙';
    final f = start(tester);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-retire-ok')));
    await tester.pumpAndSettle();
    await f;
    expect(st.said, ['Host 已下岗，但它的终端没关掉：忙']);
    expect(st.log.where((l) => l.startsWith('end ')), isEmpty);
  });

  testWidgets('no hub: says the terminal was not closed', (tester) async {
    await open(tester, [_ok()]);
    final f = retireHost(ctx, st, 'd1', source: src);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-retire-ok')));
    await tester.pumpAndSettle();
    await f;
    expect(st.said.single, startsWith('Host 已下岗，但它的终端没关掉：'));
  });

  testWidgets('no components source: says so, no dialog', (tester) async {
    await open(tester, []);
    await retireHost(ctx, st, 'd1');
    await tester.pumpAndSettle();
    expect(st.said, ['没能下岗：连不上这台设备']);
    expect(find.byKey(const Key('host-retire-ok')), findsNothing);
  });

  testWidgets('a second request while one is in flight is one request', (tester) async {
    final gate = Completer<ComponentSet>();
    await open(tester, [gate.future, _ok()]);
    final f = start(tester);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-retire-ok')));
    await tester.pump();
    await start(tester); // set is still waiting
    gate.complete(_ok());
    await tester.pumpAndSettle();
    await f;
    expect(st.log.where((l) => l.startsWith('set')), hasLength(1));
  });

  testWidgets('重新上岗 from the menu: asks (saying what it cuts off), then says how it went', (tester) async {
    await open(tester, const []);
    st.ps = const TermPs('blocked');
    unawaited(showCardMenu(ctx, const Offset(100, 100), hostCardMenu(st, 'd1', detail: detail)));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-menu-restart')));
    await tester.pumpAndSettle();
    expect(find.text(hostRestartQuestion('小明', '等你确认')), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-restart-cancel')));
    await tester.pumpAndSettle();
    expect(st.restarts, isEmpty);

    st.ps = null;
    st.restartReplies.addAll(const [HostActResult(ok: false, error: '终端没回来'), HostActResult(ok: true, resumed: true)]);
    unawaited(showCardMenu(ctx, const Offset(100, 100), hostCardMenu(st, 'd1', detail: detail)));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-menu-restart')));
    await tester.pumpAndSettle();
    expect(find.text(hostRestartQuestion('小明', null)), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-restart-ok')));
    await tester.pumpAndSettle();
    // Not taken: why, and 重试.
    expect(find.text('没生效：终端没回来'), findsOneWidget);
    // 重试 asks again: the Host may be back, and at work.
    st.ps = const TermPs('working');
    await tester.tap(find.byKey(const Key('host-act-retry')));
    await tester.pumpAndSettle();
    expect(find.text(hostRestartQuestion('小明', '干活')), findsOneWidget);
    expect(st.restarts, ['d1']);
    await tester.tap(find.byKey(const Key('host-restart-ok')));
    await tester.pumpAndSettle();
    expect(st.restarts, ['d1', 'd1']);
    expect(st.said, ['小明重新上岗了，接着刚才的对话']);
    expect(find.byKey(const Key('host-act-problem')), findsNothing);
  });
}
